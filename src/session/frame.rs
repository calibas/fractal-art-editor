//! A live session's frames: one frame's GPU work per call, and the picture
//! so far. The headless path (`renderer::render::render_with`) renders a
//! still to its end and starts again on every call; this keeps the engines
//! between calls and goes on from where the last frame stopped:
//!
//! - a **flame** keeps accumulating while its config is unchanged, until
//!   its sample target ([`Target`]);
//! - an **escape** picture renders a chunk at a time until it is final;
//! - a **simulation** steps on to its step count, its cap.
//!
//! What the edits since the last frame ask ([`Change`]) decides whether a
//! frame goes on, tone-maps again what it has (a tone or effect edit
//! keeps the samples), or starts a new picture. The work a frame does
//! follows a time budget, measured over whole frames: the web cannot time
//! GPU work as it goes, but a frame's readback waits for it.

use super::Change;
use crate::config::FractalConfig;
use crate::renderer::compute_kernel::FlameRenderer;
use crate::renderer::effect_chain::{EffectChainRunner, EffectClock};
use crate::renderer::tail::Picture;
use crate::scene::transforms::RenderMode;
use wgpu::{CommandEncoderDescriptor, Device, Queue};

/// When a flame has converged: automatically, at a density that scales
/// with the canvas, or at what a caller set. Never past the config's
/// `max_iterations`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Target {
    /// The gallery's density: [`AUTO_SAMPLES_PER_PIXEL`] a pixel.
    #[default]
    Auto,
    SamplesPerPixel(f64),
    Iterations(u64),
}

/// The automatic target's density: the gallery's tiles (30M at 512x512).
pub const AUTO_SAMPLES_PER_PIXEL: f64 = 115.0;

impl Target {
    /// From the JSON `set_target` takes: `{ samples_per_pixel }`,
    /// `{ iterations }`, or null for automatic.
    pub fn from_json(v: &serde_json::Value) -> Result<Target, String> {
        if v.is_null() {
            return Ok(Target::Auto);
        }
        if let Some(s) = v.get("samples_per_pixel").and_then(serde_json::Value::as_f64) {
            return if s > 0.0 && s.is_finite() { Ok(Target::SamplesPerPixel(s)) } else { Err("`samples_per_pixel` must be above 0".into()) };
        }
        if let Some(n) = v.get("iterations").and_then(serde_json::Value::as_f64) {
            return if n >= 1.0 && n.is_finite() { Ok(Target::Iterations(n as u64)) } else { Err("`iterations` must be at least 1".into()) };
        }
        Err("a target is { samples_per_pixel }, { iterations } or null (automatic)".into())
    }

    fn samples(self, width: u32, height: u32, max_iterations: u64) -> u64 {
        let pixels = f64::from(width) * f64::from(height);
        let want = match self {
            Target::Auto => (AUTO_SAMPLES_PER_PIXEL * pixels) as u64,
            Target::SamplesPerPixel(s) => (s * pixels) as u64,
            Target::Iterations(n) => n,
        };
        want.clamp(1, max_iterations.max(1))
    }
}

/// One frame's picture and where the session is.
#[derive(Debug, Clone)]
pub struct FrameOut {
    /// RGBA8, `width * height * 4` bytes.
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Nothing more to add until the next edit.
    pub converged: bool,
    /// How far along, 0..1, where it is known.
    pub progress: Option<f64>,
    /// This frame started a new picture (an edit, a new size, the first).
    pub restarted: bool,
    /// A flame's samples so far.
    pub iterations: Option<u64>,
    /// A simulation's step drawn.
    pub step: Option<u32>,
}

/// Dispatches a flame frame starts at, and the most it grows to.
const FLAME_WORK: (f64, f64) = (4.0, 256.0);
/// Escape chunks a frame starts at (on the web, where chunks are fixed),
/// and the most.
const ESCAPE_WORK: (f64, f64) = (1.0, 64.0);
/// Iterations a thread in one flame dispatch, as `RenderJob::new` picks
/// them: short dispatches (256), so a frame's work comes in fine steps --
/// orbits persist across dispatches, so this slices the samples rather
/// than changing the picture -- except where the flame's orbits restart
/// every dispatch, whose length is then the orbits'.
fn flame_ipt(config: &FractalConfig) -> u32 {
    if config.resets_orbits() {
        config.orbit_length().unwrap_or(crate::config::defaults::DEFAULT_ITERATIONS_PER_THREAD)
    } else {
        256
    }
}

/// Burn-in iterations, as `RenderJob::new`.
const BURN_IN: u32 = 20;
const FLAME_WORKGROUPS: u32 = 128;
/// Dispatches folded into the accumulator at once, as `render_with`.
const BATCH: u32 = 4;

/// The GPU side of a session: its renderers and where each engine is.
pub struct Frames {
    /// The tail's renderer (a flame's full one, or for an escape or
    /// simulation config the tail alone), the size it was built for, and
    /// whether it is a flame's.
    renderer: Option<(FlameRenderer, u32, u32, bool)>,
    escape: Option<crate::escape::EscapeRenderer>,
    sim: Option<crate::sim::SimRenderer>,
    effects: Option<EffectChainRunner>,
    target: Target,
    /// The work a frame does (dispatches, chunks, steps), grown and shrunk
    /// toward the budget; `None` until the engine's first frame.
    work: Option<f64>,
    /// Flame: samples accumulated since the restart; dispatches in a row
    /// that plotted nothing.
    samples: u64,
    empty: u32,
    /// Escape: the picture is final.
    settled: bool,
    /// The last frame's picture, for a frame with nothing to add.
    last: Option<FrameOut>,
    /// Restarts so far (the effects' epoch) and frames since the last.
    epoch: u64,
    frame: u64,
    started: web_time::Instant,
    reseed: bool,
}

impl Default for Frames {
    fn default() -> Self {
        Self::new()
    }
}

impl Frames {
    pub fn new() -> Self {
        Frames {
            renderer: None,
            escape: None,
            sim: None,
            effects: None,
            target: Target::Auto,
            work: None,
            samples: 0,
            empty: 0,
            settled: false,
            last: None,
            epoch: 0,
            frame: 0,
            started: web_time::Instant::now(),
            reseed: false,
        }
    }

    /// When a flame is to count as converged; the next frame goes on if
    /// the new target is further.
    pub fn set_target(&mut self, target: Target) {
        self.target = target;
        if let Some(last) = self.last.as_mut() {
            last.converged = false;
        }
    }

    pub fn target(&self) -> Target {
        self.target
    }

    /// A simulation starts over from its seed at the next frame.
    pub fn reseed(&mut self) {
        self.reseed = true;
        if let Some(last) = self.last.as_mut() {
            last.converged = false;
        }
    }

    /// Release every GPU resource now (on WebGPU dropping frees nothing).
    pub fn destroy(&mut self) {
        if let Some((r, ..)) = self.renderer.take() {
            r.destroy();
        }
        if let Some(e) = self.escape.take() {
            e.destroy();
        }
        if let Some(s) = self.sim.take() {
            s.destroy();
        }
        if let Some(c) = self.effects.take() {
            c.destroy();
        }
        self.last = None;
    }

    /// The next work size from the last frame's time against the budget.
    fn adapt(&mut self, elapsed_ms: f64, budget_ms: f64, (_, max): (f64, f64)) {
        if let Some(w) = self.work.as_mut() {
            if elapsed_ms < budget_ms * 0.7 {
                *w = (*w * 1.4).ceil().min(max);
            } else if elapsed_ms > budget_ms * 1.3 {
                *w = (*w * 0.6).floor().max(1.0);
            }
        }
    }

    /// One frame of `config` at `width x height`: `change` is what the
    /// edits since the last frame ask ([`super::Doc::take_change`]),
    /// `budget_ms` the time it should take.
    pub async fn frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, change: Change, width: u32, height: u32, budget_ms: f64) -> Result<FrameOut, String> {
        if width == 0 || height == 0 {
            return Err("width and height must be nonzero".into());
        }
        let budget_ms = if budget_ms.is_finite() && budget_ms > 0.0 { budget_ms } else { 25.0 };
        let flame = !config.render_mode.is_non_flame();
        let resized = !matches!(&self.renderer, Some((_, w, h, f)) if *w == width && *h == height && *f == flame);
        let restart = resized || change == Change::Restart || self.last.is_none();
        // Nothing to add and nothing asked: the last picture stands.
        if !restart && change == Change::None && !self.reseed {
            if let Some(last) = self.last.as_ref().filter(|l| l.converged) {
                return Ok(FrameOut { restarted: false, ..last.clone() });
            }
        }
        let t0 = web_time::Instant::now();
        if resized {
            if let Some((old, ..)) = self.renderer.take() {
                old.destroy();
            }
            let r = FlameRenderer::for_job(device, queue, wgpu::TextureFormat::Rgba8Unorm, width, height, config);
            self.renderer = Some((r, width, height, flame));
        }
        config.ensure_sources();
        if restart {
            self.epoch += 1;
            self.frame = 0;
            self.started = web_time::Instant::now();
            let (renderer, ..) = self.renderer.as_mut().expect("built above");
            let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Config") });
            renderer.load_config(device, &mut encoder, queue, config, &config.palette, flame_ipt(config), BURN_IN);
            queue.submit(std::iter::once(encoder.finish()));
        } else if change == Change::Retone {
            let (renderer, ..) = self.renderer.as_mut().expect("built");
            renderer.apply_tone(queue, config, flame_ipt(config));
        }
        let out = match config.render_mode {
            RenderMode::Escape => self.escape_frame(device, queue, config, restart, width, height, budget_ms).await?,
            RenderMode::Simulation => self.sim_frame(device, queue, config, restart, width, height).await?,
            RenderMode::TwoD | RenderMode::ThreeD => self.flame_frame(device, queue, config, restart, width, height).await?,
        };
        let elapsed = t0.elapsed().as_secs_f64() * 1000.0;
        // A restart's frame pays loads and compiles no budget can split:
        // only a frame that went on teaches the work size.
        if !restart {
            let range = match config.render_mode {
                RenderMode::Escape => ESCAPE_WORK,
                RenderMode::Simulation => (1.0, 4096.0),
                _ => FLAME_WORK,
            };
            self.adapt(elapsed, budget_ms, range);
        }
        self.frame += 1;
        self.last = Some(out.clone());
        Ok(out)
    }

    fn clock(&self) -> EffectClock {
        EffectClock::frame(self.epoch, self.frame, self.started.elapsed().as_secs_f32(), 0.0)
    }

    /// The tail on `picture` and the readback.
    #[allow(clippy::too_many_arguments)]
    async fn finish(
        renderer: &mut FlameRenderer,
        effects: &mut Option<EffectChainRunner>,
        device: &Device,
        queue: &Queue,
        config: &FractalConfig,
        (width, height): (u32, u32),
        encoder: Option<wgpu::CommandEncoder>,
        picture: Picture<'_>,
        density_mean: f32,
        clock: EffectClock,
    ) -> Result<Vec<u8>, String> {
        let (_, _, pixels) = crate::renderer::render::finish(renderer, device, queue, config, (width, height, false), encoder, picture, density_mean, false, None, (Some(effects), clock))
            .await
            .map_err(|e| e.to_string())?;
        Ok(pixels)
    }

    async fn flame_frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, restart: bool, width: u32, height: u32) -> Result<FrameOut, String> {
        let target = self.target.samples(width, height, config.max_iterations);
        let clock = self.clock();
        let Frames { renderer, effects, work, samples, empty, .. } = self;
        let (renderer, ..) = renderer.as_mut().expect("built");
        if restart {
            *samples = 0;
            *empty = 0;
            // The shadow map's fit needs the flame's real bounds, which only
            // the chaos game shows: a few dispatches, the bounds read back,
            // the fit frozen, the accumulation started again.
            if renderer.shadow_capture_wanted() {
                for _ in 0..6 {
                    let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Shadow Warmup") });
                    dispatch(renderer, &mut enc, queue, device, config, true, false);
                    queue.submit(std::iter::once(enc.finish()));
                }
                renderer
                    .refresh_shadow_placement(
                        device,
                        queue,
                        config.zoom,
                        config.pan_x as f32,
                        config.pan_y as f32,
                        config.camera_rotation_x,
                        config.camera_rotation_y,
                        config.camera_bank,
                        [config.camera_x, config.camera_y, config.camera_z],
                    )
                    .await;
                let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Shadow Reset") });
                renderer.reset(
                    &mut enc,
                    queue,
                    flame_ipt(config),
                    config.zoom,
                    config.pan_x as f32,
                    config.pan_y as f32,
                    config.rotation,
                    config.camera_rotation_x,
                    config.camera_rotation_y,
                    config.camera_bank,
                    config.camera_x,
                    config.camera_y,
                    config.camera_z,
                    config.speed_factor,
                );
                queue.submit(std::iter::once(enc.finish()));
            }
        }
        // Stalled: restarted orbits whose burn-in outlasts a dispatch plot
        // nothing, ever (as `render_with` stops on them).
        let stalled = *empty >= 8;
        if *samples < target && !stalled {
            let n = work.get_or_insert(FLAME_WORK.0).round().max(1.0) as u32;
            let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Flame Frame") });
            let (mut batch, mut batch_samples) = (0u32, 0u64);
            for _ in 0..n {
                let clear_histogram = batch == 0;
                let clear_paths = *samples == 0 && batch_samples == 0 && clear_histogram;
                let plotted = dispatch(renderer, &mut enc, queue, device, config, clear_histogram, clear_paths);
                batch += 1;
                batch_samples += plotted;
                *empty = if plotted == 0 { *empty + 1 } else { 0 };
                if batch >= BATCH {
                    renderer.accumulate_pass(&mut enc, queue, device, batch_samples);
                    *samples += batch_samples;
                    batch = 0;
                    batch_samples = 0;
                }
                if *samples + batch_samples >= target {
                    break;
                }
            }
            // No dispatch is left out of the picture.
            if batch > 0 {
                renderer.accumulate_pass(&mut enc, queue, device, batch_samples);
                *samples += batch_samples;
            }
            queue.submit(std::iter::once(enc.finish()));
        }
        let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Flame Tail") });
        renderer.update_density_stats(device, queue, &mut enc);
        let shade_ran = renderer.run_shade_pass(
            device,
            queue,
            &mut enc,
            config.zoom,
            config.rotation,
            config.pan_x as f32,
            config.pan_y as f32,
            config.camera_rotation_x,
            config.camera_rotation_y,
            config.camera_bank,
            config.camera_x,
            config.camera_y,
            config.camera_z,
        );
        let dof_ran = renderer.run_dof_pass(device, queue, &mut enc, shade_ran, config.zoom);
        let density_mean = renderer.mean_density();
        let pixels = Self::finish(renderer, effects, device, queue, config, (width, height), Some(enc), Picture::flame(shade_ran, dof_ran), density_mean, clock).await?;
        let converged = *samples >= target || *empty >= 8;
        Ok(FrameOut {
            pixels,
            width,
            height,
            converged,
            progress: Some((*samples as f64 / target as f64).min(1.0)),
            restarted: restart,
            iterations: Some(*samples),
            step: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn escape_frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, restart: bool, width: u32, height: u32, budget_ms: f64) -> Result<FrameOut, String> {
        let clock = self.clock();
        let Frames { renderer, escape, effects, work, settled, .. } = self;
        let (renderer, ..) = renderer.as_mut().expect("built");
        let esc = escape.get_or_insert_with(|| crate::escape::EscapeRenderer::new(device, width, height));
        if restart {
            // The affordable supersample: the escape renderer's extra
            // antialiasing by accumulation beyond it is a later step.
            esc.resize(device, width, height, config.escape.supersample.max(1));
            esc.set_pixel_scale(1.0);
            // A browser has no blocking wait, so the adaptive chunk sizer,
            // which times the gap between calls, would read every chunk as
            // free (`EscapeRenderer::set_fixed_chunk`).
            #[cfg(target_arch = "wasm32")]
            esc.set_fixed_chunk(true);
            crate::renderer::render::prepare_escape(esc, device, queue, config).await;
            *settled = false;
        }
        if !*settled {
            esc.set_chunk_time_target(budget_ms as f32);
            // Natively a chunk sizes itself to the budget; on the web the
            // chunks are fixed and a frame takes as many as fit.
            let chunks = if cfg!(target_arch = "wasm32") { work.get_or_insert(ESCAPE_WORK.0).round().max(1.0) as u32 } else { 1 };
            for _ in 0..chunks {
                let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Escape Chunk") });
                *settled = esc.render(device, queue, &mut enc, &config.escape, renderer.escape_palette_view(config.escape.palette_map.stepped), renderer.palette_generation());
                queue.submit(std::iter::once(enc.finish()));
                if *settled {
                    break;
                }
            }
        }
        let converged = *settled && !esc.coarse_pending();
        let progress = if converged { Some(1.0) } else { crate::escape::renderer::render_progress().map(|(d, w)| f64::from(d) / f64::from(w.max(1))) };
        let pixels = Self::finish(renderer, effects, device, queue, config, (width, height), None, Picture::Image(esc.output_view()), 1.0, clock).await?;
        Ok(FrameOut { pixels, width, height, converged, progress, restarted: restart, iterations: None, step: None })
    }

    async fn sim_frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, restart: bool, width: u32, height: u32) -> Result<FrameOut, String> {
        let clock = self.clock();
        let reseed = std::mem::take(&mut self.reseed);
        let Frames { renderer, sim, effects, work, .. } = self;
        let (renderer, ..) = renderer.as_mut().expect("built");
        let s = sim.get_or_insert_with(|| crate::sim::SimRenderer::new(device, &config.sim, width, height));
        if restart {
            s.resize(device, &config.sim, width, height);
            if config.sim.use_transforms {
                s.set_layer_transforms(device, queue, &config.flame);
            }
        }
        if reseed {
            s.request_seed();
        }
        let cap = config.sim.steps;
        // Stepping on to the cap, the config's step count, as the app's
        // Run stops there. `advance_steps` seeds when the seed identity
        // changed or the field is past the target.
        let n = work.get_or_insert(f64::from(config.sim.steps_per_frame.max(1))).round().max(1.0) as u32;
        // From the seed after a reseed, else from where the field is.
        let from = if reseed { 0 } else { s.step_index() };
        let target = from.saturating_add(n).min(cap);
        if reseed || s.step_index() < cap || s.will_reseed(&config.sim) {
            s.advance_steps(device, queue, &config.sim, target, None);
        }
        s.color(device, queue, &config.sim, renderer.palette_view());
        let step = s.step_index();
        let pixels = Self::finish(renderer, effects, device, queue, config, (width, height), None, Picture::Image(s.output_view()), 1.0, clock).await?;
        Ok(FrameOut {
            pixels,
            width,
            height,
            converged: step >= cap,
            progress: Some(if cap == 0 { 1.0 } else { (f64::from(step) / f64::from(cap)).min(1.0) }),
            restarted: restart,
            iterations: None,
            step: Some(step),
        })
    }
}

/// One flame dispatch at the config's view: the samples it plotted.
fn dispatch(renderer: &mut FlameRenderer, enc: &mut wgpu::CommandEncoder, queue: &Queue, device: &Device, c: &FractalConfig, clear_histogram: bool, clear_paths: bool) -> u64 {
    renderer.compute_pass(
        enc,
        queue,
        device,
        FLAME_WORKGROUPS,
        flame_ipt(c),
        BURN_IN,
        c.zoom,
        c.pan_x as f32,
        c.pan_y as f32,
        c.rotation,
        c.camera_rotation_x,
        c.camera_rotation_y,
        c.camera_bank,
        c.camera_x,
        c.camera_y,
        c.camera_z,
        c.speed_factor,
        clear_histogram,
        clear_paths,
    )
}
