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
//! GPU work as it goes, but a frame's readback waits for it ([`Pacer`]).
//!
//! A simulation's steps a frame are capped, never its grid
//! (docs/archive/projects/sim-grid.md, D4): as many as the measured step cost fits
//! the frame, up to the config's, at least one -- and under a ceiling no
//! setting passes ([`super::pace::ceiling_ms`]): the run plays slower than
//! asked rather than let a frame run long. The grid is the config's.

use super::pace::Pacer;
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
    /// A simulation: the steps this frame ran (fewer than its steps a
    /// frame when they do not fit).
    pub steps_run: Option<u32>,
    /// A simulation held by [`Frames::set_paused`].
    pub paused: bool,
    /// A quick frame drawn while edits come in ([`EDIT_WINDOW_MS`]): a
    /// flame's samples of this frame alone (the editor's overwrite mode:
    /// the edited view whole), an escape picture a pixel in each 2x2
    /// block (a quarter of the walks, still in chunks). The full picture
    /// follows once the edits stop.
    pub preview: bool,
    /// A solid path traced (Path Traced or Auto): its samples so far.
    pub samples: Option<u32>,
}

/// Where an animation has a session, for its frames: the time (the effect
/// clock's moment: playback's small steps carry a temporal effect's
/// history on, a jump starts a new one, as the app's viewport), and
/// whether a track drives the simulation's step count -- a target then,
/// walked to as fast as the budget allows, run again from the seed when
/// the time goes back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimelineFrame {
    pub time: f64,
    pub steps_follow_time: bool,
}

/// The renders an escape picture averages, as `render()` does: further
/// jittered ones where its supersample grid was clamped
/// (`EscapeRenderer::affordable_supersample`), at each motion-blur moment
/// when the animation blurs -- each item a moment (by index; none for the
/// frame's own config) and an offset -- and the next to fold in.
struct Accumulation {
    items: Vec<(Option<usize>, [f32; 2])>,
    next: usize,
}

/// How long after an edit frames stay previews, as the editor's
/// overwrite window (`app/gpu_updates.rs`).
pub const EDIT_WINDOW_MS: f64 = 100.0;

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

/// A simulation's steps a frame, at most (the control's range).
const MAX_SIM_STEPS: u32 = 4096;
/// The steps a simulation frame may take before the step cost is known,
/// doubled each frame: a few, so an expensive model's first frames are
/// short, and they find the cost in a handful of frames.
const SIM_FIRST_STEPS: u32 = 4;

/// Burn-in iterations, as `RenderJob::new`.
const BURN_IN: u32 = 20;
/// The range `set_iterations_per_thread` takes.
pub const ITERATIONS_PER_THREAD: (u32, u32) = (64, 16384);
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
    /// The 3D terrains of an escape picture and of a simulation.
    #[cfg(feature = "terrain")]
    terrain: Option<crate::escape::footprint::EscapeTerrain>,
    #[cfg(feature = "terrain")]
    sim_terrain: Option<crate::sim::terrain::SimTerrain>,
    effects: Option<EffectChainRunner>,
    target: Target,
    /// Iterations a thread in a flame frame's dispatches
    /// (`set_iterations_per_thread`).
    ipt: u32,
    /// The work a flame or escape frame does (dispatches, chunks), paced
    /// toward the budget; `None` until the engine's first frame.
    work: Option<f64>,
    /// Recent frames' work and time, and the engine they were of.
    pace: Pacer,
    engine: Option<(RenderMode, bool)>,
    /// Simulation: held (no steps); the step cap a resumed run went past
    /// (the app's Run stops at the cap once, and goes on when asked);
    /// the governed grid's scale and what it was picked for (the step
    /// cost's identity, the steps a frame, the config's scale); the step
    /// cost's identity now; the steps a frame may take before the step
    /// cost is known, doubled each frame from a few.
    paused: bool,
    resumed: bool,
    run_past: Option<u32>,
    sim_identity: u64,
    sim_ramp: u32,
    /// The last edit that moved the picture (a view or a restart), and
    /// whether the last frame was a preview.
    last_edit: Option<web_time::Instant>,
    previewing: bool,
    /// The animation's frame, if any, and the effect clock it moves.
    timeline: Option<TimelineFrame>,
    effect_timeline: crate::renderer::effect_timeline::EffectTimeline,
    /// Motion blur's moments at the animation's time (`Doc::moments`), drawn
    /// into the resting picture; and the flame's dispatches into them since
    /// its samples started, which round-robin the moments.
    moments: Vec<FractalConfig>,
    moment_dispatch: usize,
    /// Flame: samples accumulated since the restart; dispatches in a row
    /// that plotted nothing.
    samples: u64,
    empty: u32,
    /// Escape: the picture is final; the accumulation past a clamped grid.
    settled: bool,
    accum: Option<Accumulation>,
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
            #[cfg(feature = "terrain")]
            terrain: None,
            #[cfg(feature = "terrain")]
            sim_terrain: None,
            effects: None,
            target: Target::Auto,
            ipt: 256,
            work: None,
            pace: Pacer::default(),
            engine: None,
            paused: false,
            resumed: false,
            run_past: None,
            sim_identity: 0,
            sim_ramp: SIM_FIRST_STEPS,
            last_edit: None,
            previewing: false,
            timeline: None,
            effect_timeline: Default::default(),
            moments: Vec::new(),
            moment_dispatch: 0,
            samples: 0,
            empty: 0,
            settled: false,
            accum: None,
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

    /// Iterations a thread in a flame's dispatches, every frame's,
    /// previews too: 64-16384 (256 to begin with). Orbits persist across
    /// dispatches, so this slices the work rather than changing the
    /// picture: a frame's work still follows the budget, counted in
    /// iterations, in fewer, longer dispatches -- at least one, so a
    /// preview or a new picture's first frame does the least work, four
    /// dispatches of 256, or one of the setting where that is more. A
    /// flame whose orbits restart every dispatch keeps its orbits' length.
    pub fn set_iterations_per_thread(&mut self, n: u32) {
        self.ipt = n.clamp(ITERATIONS_PER_THREAD.0, ITERATIONS_PER_THREAD.1);
    }

    pub fn iterations_per_thread(&self) -> u32 {
        self.ipt
    }

    /// A simulation starts over from its seed at the next frame.
    pub fn reseed(&mut self) {
        self.reseed = true;
        if let Some(last) = self.last.as_mut() {
            last.converged = false;
        }
    }

    /// Hold a simulation (frames still colour, tone and follow the view,
    /// but take no steps), or let it go on. A run held at its step cap
    /// goes on past it when let go, as the app's Run does; a new cap
    /// stops it again.
    pub fn set_paused(&mut self, paused: bool) {
        if self.paused != paused {
            if let Some(last) = self.last.as_mut() {
                last.converged = false;
            }
            // Let go: the next frame decides whether that is past the cap.
            self.resumed = !paused;
        }
        self.paused = paused;
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The escape renderer's antialiasing factor now, if it has one.
    #[cfg(test)]
    pub(crate) fn escape_supersample(&self) -> Option<u32> {
        self.escape.as_ref().map(|e| e.effective_supersample())
    }

    /// The motion-blur moments for the frames to come (`Doc::moments`):
    /// the resting picture is their mean; previews ignore them.
    pub fn set_moments(&mut self, moments: Vec<FractalConfig>) {
        self.moments = moments;
    }

    /// The animation's frame for the frames to come (`Doc::timeline_frame`),
    /// or none.
    pub fn set_timeline(&mut self, timeline: Option<TimelineFrame>) {
        if timeline.is_none() && self.timeline.is_some() {
            self.effect_timeline.reset();
        }
        self.timeline = timeline;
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
        #[cfg(feature = "terrain")]
        if let Some(t) = self.terrain.take() {
            t.destroy();
        }
        #[cfg(feature = "terrain")]
        if let Some(t) = self.sim_terrain.take() {
            t.destroy();
        }
        if let Some(c) = self.effects.take() {
            c.destroy();
        }
        self.last = None;
    }

    /// One frame of `config` at `width x height`: `change` is what the
    /// edits since the last frame ask ([`super::Doc::take_change`]),
    /// `budget_ms` the time it should take.
    pub async fn frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, change: Change, width: u32, height: u32, budget_ms: f64) -> Result<FrameOut, String> {
        if width == 0 || height == 0 {
            return Err("width and height must be nonzero".into());
        }
        let budget_ms = if budget_ms.is_finite() && budget_ms > 0.0 { budget_ms } else { 25.0 };
        // Firefox answers the frame's readbacks on its 100 ms timer unless
        // kicked, and the pacer would read that wait as the frame's cost
        // (`gpu::kick`).
        let _kick = crate::gpu::kick::hold(queue);
        let flame = !config.render_mode.is_non_flame();
        let resized = !matches!(&self.renderer, Some((_, w, h, f)) if *w == width && *h == height && *f == flame);
        // Lighting that takes a new picture: shadow maps for a light turned,
        // the path tracer's grid.
        let relit = flame
            && change == Change::Retone
            && self.renderer.as_mut().is_some_and(|(r, ..)| {
                r.want_light_grid(config.flame_traced());
                r.shading_needs_restart(device, config)
            });
        let restart = resized || relit || change == Change::Restart || self.last.is_none();
        // While edits come in, frames are previews; the frame after the
        // last of them starts the full picture.
        // (The first picture and a new size are not edits.)
        let now = web_time::Instant::now();
        if change >= Change::View && self.last.is_some() && !resized {
            self.last_edit = Some(now);
        }
        let editing = self.last_edit.is_some_and(|t| now.duration_since(t).as_secs_f64() * 1000.0 < EDIT_WINDOW_MS);
        let preview = editing && config.render_mode != RenderMode::Simulation;
        let settle = std::mem::replace(&mut self.previewing, preview) && !preview;
        // Nothing to add and nothing asked: the last picture stands.
        if !restart && change == Change::None && !self.reseed && !settle {
            if let Some(last) = self.last.as_ref().filter(|l| l.converged) {
                return Ok(FrameOut { restarted: false, ..last.clone() });
            }
        }
        let t0 = web_time::Instant::now();
        // The work's unit changed: what the frames taught no longer holds.
        let engine = (config.render_mode, terrain_on(config));
        if resized || self.engine != Some(engine) {
            self.engine = Some(engine);
            self.pace.reset();
            self.work = None;
            self.sim_ramp = SIM_FIRST_STEPS;
        }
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
            renderer.want_light_grid(config.flame_traced());
            renderer.load_config(device, &mut encoder, queue, config, &config.palette, flame_ipt(config), BURN_IN);
            queue.submit(std::iter::once(encoder.finish()));
        } else if matches!(change, Change::Retone | Change::View) {
            // A view edit too: the tone map's `area` is the view's (pixels
            // per world unit, from the zoom), as the app uploads it each
            // frame. Left at the load's, a zoom kept the old view's
            // brightness until the next reload changed it at once.
            let (renderer, ..) = self.renderer.as_mut().expect("built");
            renderer.apply_tone(queue, config, flame_ipt(config));
            // A flame's lights are its shade pass's.
            if flame && *renderer.solid_shading() != config.solid_shading {
                renderer.set_solid_shading(config.solid_shading.clone());
            }
        }
        let (out, work) = match config.render_mode {
            #[cfg(feature = "terrain")]
            RenderMode::Escape if config.escape.terrain_active() => self.escape_terrain_frame(device, queue, config, restart, preview, width, height, budget_ms).await?,
            RenderMode::Escape => self.escape_frame(device, queue, config, restart, preview, width, height, budget_ms).await?,
            RenderMode::Simulation => self.sim_frame(device, queue, config, restart, width, height, budget_ms).await?,
            RenderMode::TwoD | RenderMode::ThreeD => {
                // The samples start over: a new config, a new view, or
                // the edits just stopped (the previews' samples were each
                // frame's alone).
                let fresh = restart || change == Change::View || settle;
                self.flame_frame(device, queue, config, restart, fresh, preview, change != Change::None, width, height, budget_ms).await?
            }
        };
        let elapsed = t0.elapsed().as_secs_f64() * 1000.0;
        // A restart's frame pays loads and compiles no budget can split:
        // only a frame that went on teaches the pacer.
        if let (false, Some(work)) = (restart, work) {
            self.pace.observe(work, elapsed);
            let range = match config.render_mode {
                RenderMode::Escape => Some(ESCAPE_WORK),
                RenderMode::Simulation => None,
                _ => Some(FLAME_WORK),
            };
            if let (Some(range), Some(current)) = (range, self.work) {
                self.work = Some(self.pace.next(current, budget_ms, range));
            }
        }
        self.frame += 1;
        self.last = Some(out.clone());
        Ok(out)
    }

    /// The effect clock: under an animation, its moment's (the viewport's
    /// rule: small steps play on, a jump starts over); else this session's
    /// pictures, a new history each.
    pub(super) fn clock(&mut self) -> EffectClock {
        match self.timeline {
            Some(t) => self.effect_timeline.tick(true, t.time),
            None => EffectClock::frame(self.epoch, self.frame, self.started.elapsed().as_secs_f32(), 0.0),
        }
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
        let (_, _, pixels) = crate::renderer::render::finish(renderer, device, queue, config, (width, height, false), encoder, picture, density_mean, false, None, (Some(effects), clock), None)
            .await
            .map_err(|e| e.to_string())?;
        Ok(pixels)
    }

    /// One flame frame. `restart`: the config was loaded this frame;
    /// `fresh`: the samples start over; `preview`: the editor's overwrite
    /// mode, each frame's samples replacing the last's at the least work;
    /// `edited`: something in it changed, if only how it is shown.
    #[allow(clippy::too_many_arguments)]
    async fn flame_frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, restart: bool, fresh: bool, preview: bool, edited: bool, width: u32, height: u32, budget_ms: f64) -> Result<(FrameOut, Option<f64>), String> {
        let target = self.target.samples(width, height, config.max_iterations);
        let clock = self.clock();
        let Frames { renderer, effects, work, samples, empty, moments, moment_dispatch, ipt, last, .. } = self;
        let (renderer, ..) = renderer.as_mut().expect("built");
        renderer.set_overwrite_mode(preview);
        // A solid's surface is found before its picture is gathered, as
        // `render()` does; a drag shows what it has.
        renderer.set_surface_primes(if preview { 1 } else { crate::renderer::render::SURFACE_PRIMES });
        // Motion blur at rest, as `render()` draws it: the dispatches go
        // round the moments, each uploaded over the last, into one
        // accumulation. Previews draw the frame's own flame.
        let moments: &[FractalConfig] = if preview || config.cylinder_targeting { &[] } else { moments };
        if fresh || preview {
            *moment_dispatch = 0;
        }
        if moments.is_empty() && renderer.holds_moment() {
            renderer.restore_frame(device, queue, config, flame_ipt(config), BURN_IN);
        }
        if fresh || preview {
            *samples = 0;
            *empty = 0;
        }
        if fresh && !preview {
            // The shadow maps' fit and the light grid's place need the
            // flame's real bounds, which only the chaos game shows: a few dispatches, the bounds read back,
            // the fit frozen, the accumulation started again. Not for a
            // preview: a drag would wait on a readback every frame.
            if renderer.needs_bounds() {
                for _ in 0..6 {
                    let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Shadow Warmup") });
                    dispatch(renderer, &mut enc, queue, device, config, FLAME_WORKGROUPS, flame_ipt(config), true, false);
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
            } else if !restart {
                // A new view, or the previews over: the accumulation from
                // nothing (a load clears it itself).
                let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Flame Reset") });
                reset(renderer, &mut enc, queue, config);
                queue.submit(std::iter::once(enc.finish()));
            }
        }
        // Stalled: restarted orbits whose burn-in outlasts a dispatch plot
        // nothing, ever (as `render_with` stops on them).
        let stalled = *empty >= 8;
        let mut ran = 0u32;
        // The dispatches' length: the setting's. The pacer's work stays in
        // dispatches of the short length, so it means iterations whatever
        // the setting.
        let short = flame_ipt(config);
        let long = if config.resets_orbits() { short } else { *ipt };
        let scale = f64::from(long) / f64::from(short);
        if *samples < target && !stalled {
            // A restart's frame (an edit, a drag) is a quick first picture
            // at the least work; the frames after it go back to the paced.
            let paced = (work.get_or_insert(FLAME_WORK.0).round().max(1.0) / scale).round().max(1.0) as u32;
            let least = (FLAME_WORK.0 / scale).round().max(1.0) as u32;
            let n = if restart || preview { least } else { paced };
            // A whole number of rounds of the moments.
            let n = if moments.is_empty() { n } else { n.div_ceil(moments.len() as u32) * moments.len() as u32 };
            let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Flame Frame") });
            let (mut batch, mut batch_samples, mut primed) = (0u32, 0u64, 0u64);
            let mut plots = 0;
            while plots < n {
                // A solid's first dispatches look for its surface and plot
                // nothing: they are none of the picture's.
                let priming = renderer.primes_next();
                plots += u32::from(!priming);
                let clear_histogram = batch == 0;
                let clear_paths = *samples == 0 && batch_samples == 0 && clear_histogram;
                let view = if moments.is_empty() {
                    config
                } else {
                    let moment = &moments[*moment_dispatch % moments.len()];
                    renderer.set_moment(device, queue, moment, flame_ipt(config), BURN_IN);
                    renderer.set_continuing_frame(*moment_dispatch > 0);
                    *moment_dispatch += 1;
                    moment
                };
                let groups = if priming && !preview { FLAME_WORKGROUPS / 8 } else { FLAME_WORKGROUPS };
                let plotted = dispatch(renderer, &mut enc, queue, device, view, groups, long, clear_histogram, clear_paths);
                ran += 1;
                batch += 1;
                batch_samples += plotted;
                primed += if priming { plotted } else { 0 };
                *empty = if plotted == 0 { *empty + 1 } else { 0 };
                if batch >= BATCH {
                    renderer.accumulate_pass(&mut enc, queue, device, batch_samples);
                    *samples += batch_samples - primed;
                    (batch, batch_samples, primed) = (0, 0, 0);
                }
                let round_done = moments.is_empty() || *moment_dispatch % moments.len() == 0;
                if *samples + batch_samples - primed >= target && round_done {
                    break;
                }
            }
            // No dispatch is left out of the picture.
            if batch > 0 {
                renderer.accumulate_pass(&mut enc, queue, device, batch_samples);
                *samples += batch_samples - primed;
            }
            queue.submit(std::iter::once(enc.finish()));
        }
        // Its samples in, a 3D flame's path tracer: a dispatch a frame, the
        // last picture standing until there is a better one.
        let done = *samples >= target || *empty >= 8;
        let traced = if done && !preview && ran == 0 && config.flame_traced() {
            let traced = renderer.trace_live(device, queue, config, 1, budget_ms * 0.7);
            crate::gpu::settled(device, queue).await;
            traced
        } else {
            Default::default()
        };
        let to_trace = done && config.flame_traced() && (traced.working || ran > 0);
        let path = renderer.path_progress().filter(|_| done);
        if let Some(last) = last.as_ref().filter(|_| path.is_some() && !traced.drew && !fresh && !edited) {
            let out = FrameOut { converged: !to_trace, progress: path.map(|(_, _, share)| f64::from(share)), restarted: false, samples: path.map(|p| p.0), ..last.clone() };
            return Ok((out, None));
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
        let converged = !preview && done && !to_trace;
        let out = FrameOut {
            pixels,
            width,
            height,
            converged,
            progress: (!preview).then(|| path.map_or((*samples as f64 / target as f64).min(1.0), |(_, _, share)| f64::from(share))),
            restarted: fresh,
            iterations: Some(*samples),
            step: None,
            steps_run: None,
            paused: false,
            preview,
            samples: path.map(|p| p.0),
        };
        Ok((out, (ran > 0).then(|| f64::from(ran) * scale)))
    }

    /// One escape frame: the walk's chunks until the picture settles; then
    /// for a solid in Path Traced or Auto, the path tracer, a call a
    /// frame; or, where the supersample grid was clamped, the further
    /// jittered renders `render()` averages, one at a time. The work it
    /// reports for the pacer is the walk's chunks, `None` on a frame the
    /// tracer drew (its own model sizes its calls).
    #[allow(clippy::too_many_arguments)]
    async fn escape_frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, restart: bool, preview: bool, width: u32, height: u32, budget_ms: f64) -> Result<(FrameOut, Option<f64>), String> {
        let clock = self.clock();
        // One engine at a time: a terrain's footprint is a whole escape
        // renderer of its own.
        #[cfg(feature = "terrain")]
        if let Some(t) = self.terrain.take() {
            t.destroy();
        }
        let Frames { renderer, escape, effects, work, settled, accum, moments, .. } = self;
        let (renderer, ..) = renderer.as_mut().expect("built");
        let esc = escape.get_or_insert_with(|| crate::escape::EscapeRenderer::new(device, width, height));
        // A solid path traced renders display pixels: the tracer's jitter
        // is its antialiasing (as `render()`).
        let solid_path = crate::escape::ifs::formula_is_solid(&config.escape.formula) && config.escape.solid_tier != crate::config::escape::RenderTier::Lit;
        // Motion blur at rest; not a path-traced solid's (not yet).
        let moments: &[FractalConfig] = if preview || solid_path { &[] } else { moments };
        // While edits come in, no antialiasing, as the app's governor drops
        // it first while the picture moves: a deep, antialiased view's
        // preview then fits a frame rather than leaving most of it the old
        // view's. At rest the config's comes back, walked afresh.
        let asked = if solid_path || preview { 1 } else { config.escape.supersample.max(1) };
        let mut start_over = restart;
        if restart {
            esc.resize(device, width, height, asked);
            esc.set_pixel_scale(1.0);
            // A browser has no blocking wait, so the adaptive chunk sizer,
            // which times the gap between calls, would read every chunk as
            // free (`EscapeRenderer::set_fixed_chunk`).
            #[cfg(target_arch = "wasm32")]
            esc.set_fixed_chunk(true);
            crate::renderer::render::prepare_escape(esc, device, queue, config).await;
            esc.reset_solid_path();
        }
        // While edits come in, the renderer's preview too -- a pixel in each
        // 2x2 block, for a mode-D formula only (`EscapeRenderer::stride`);
        // off again, the full picture is walked afresh at the config's
        // antialiasing.
        if esc.set_preview(preview) {
            start_over = true;
            esc.resize(device, width, height, asked);
        }
        // The measure colouring's coarse pass, started by the restart: in
        // a browser it lands between frames, so each frame asks, as the
        // app does, and the picture is walked again with it. Never asked,
        // it stayed pending -- the picture black and never converged.
        if esc.coarse_pending() && esc.ensure_coarse(device, queue, &config.escape, &config.flame) {
            start_over = true;
        }
        if start_over {
            *settled = false;
            // A walk of the moments left the last moment's flame or texture
            // in the renderer: the frame's own again, as `render()` begins.
            if !restart && accum.as_ref().is_some_and(|a| a.items.iter().any(|(m, _)| m.is_some_and(|m| m > 0))) {
                crate::renderer::render::prepare_escape(esc, device, queue, config).await;
            }
            // What the clamped grid could not give, made up by
            // accumulation as `render()` does: `extra` per axis; and every
            // offset again at each moment.
            let extra = asked.div_ceil(esc.effective_supersample().max(1)).max(1);
            let offsets = if extra > 1 { crate::escape::EscapeRenderer::sample_grid(extra) } else { vec![[0.0, 0.0]] };
            let items: Vec<(Option<usize>, [f32; 2])> = if moments.is_empty() {
                offsets.iter().map(|o| (None, *o)).collect()
            } else {
                (0..moments.len()).flat_map(|m| offsets.iter().map(move |o| (Some(m), *o))).collect()
            };
            *accum = (items.len() > 1 && !preview).then_some(Accumulation { items, next: 0 });
            esc.set_sample_offset(accum.as_ref().map_or([0.0, 0.0], |a| a.items[0].1));
        }
        // The config the walk renders: the current item's moment, or the
        // frame's own.
        let current = accum.as_ref().and_then(|a| a.items.get(a.next)).and_then(|(m, _)| *m).map_or(config, |m| &moments[m]);
        let palette = renderer.escape_palette_view(config.escape.palette_map.stepped);
        let mut ran = 0u32;
        if !*settled {
            esc.set_chunk_time_target(budget_ms as f32);
            // Natively a chunk sizes itself to the budget; on the web the
            // chunks are fixed and a frame takes as many as fit.
            let chunks = if cfg!(target_arch = "wasm32") { work.get_or_insert(ESCAPE_WORK.0).round().max(1.0) as u32 } else { 1 };
            for _ in 0..chunks {
                let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Escape Chunk") });
                *settled = esc.render(device, queue, &mut enc, &current.escape, palette, renderer.palette_generation());
                queue.submit(std::iter::once(enc.finish()));
                ran += 1;
                if *settled {
                    break;
                }
            }
        }
        let walked = *settled && !esc.coarse_pending() && !preview;
        // The accumulation: each settled render folded in, the next offset
        // walked after it. The first settled render is what shows until
        // the last is in -- a part-done average is the mean at part
        // coverage, which would draw faded over the background.
        if let (true, Some(a)) = (walked, accum.as_mut()) {
            if a.next < a.items.len() {
                let mut enc = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Session Escape Accumulate") });
                if a.next == 0 {
                    esc.begin_accumulation_of(device, queue, a.items.len() as u32);
                    esc.present_output(device, &mut enc);
                }
                esc.accumulate_sample(device, queue, &mut enc);
                queue.submit(std::iter::once(enc.finish()));
                let was = a.items[a.next].0;
                a.next += 1;
                if let Some(&(moment, offset)) = a.items.get(a.next) {
                    // A new moment's flame or texture first, as `render()`.
                    if let Some(m) = moment.filter(|m| Some(*m) != was) {
                        crate::renderer::render::prepare_escape(esc, device, queue, &moments[m]).await;
                    }
                    esc.set_sample_offset(offset);
                    *settled = false;
                }
            }
        }
        let accumulated = accum.as_ref().is_none_or(|a| a.next >= a.items.len());
        // The path tracer once the walk has settled; the walk's picture
        // while it renders and while edits come in.
        let mut tracing = false;
        if solid_path {
            if walked {
                tracing = esc.trace_solid_viewport(device, queue, config, palette, budget_ms as f32);
            } else {
                esc.show_solid_path(false);
            }
        }
        let converged = walked && *settled && accumulated && !tracing;
        let walk_progress = || crate::escape::renderer::render_progress().map(|(d, w)| f64::from(d) / f64::from(w.max(1)));
        let progress = if converged {
            Some(1.0)
        } else if solid_path && walked {
            Some((f64::from(esc.solid_path_progress()) / f64::from(config.escape.path.samples.max(1))).min(1.0))
        } else if let Some(a) = accum.as_ref() {
            Some(((a.next as f64 + if *settled { 0.0 } else { walk_progress().unwrap_or(0.0) }) / a.items.len() as f64).min(1.0))
        } else {
            walk_progress()
        };
        let picture = match accum.as_ref() {
            Some(a) if a.next >= a.items.len() => esc.accumulated_view().unwrap_or(esc.output_view()),
            Some(a) if a.next > 0 => esc.presented_view().unwrap_or(esc.output_view()),
            _ => esc.output_view(),
        };
        let pixels = Self::finish(renderer, effects, device, queue, config, (width, height), None, Picture::Image(picture), 1.0, clock).await?;
        let samples = solid_path.then(|| esc.solid_path_samples());
        let out = FrameOut { pixels, width, height, converged, progress, restarted: restart, iterations: None, step: None, steps_run: None, paused: false, preview, samples };
        Ok((out, (!tracing).then_some(f64::from(ran))))
    }

    /// One frame of an escape picture's terrain, as the app's viewport
    /// draws it: the sections the view wants, as many as fit the budget at
    /// their measured cost, then a frame of its tier (lit passes folded
    /// in; Path Traced to its samples; Auto lit while the view moves).
    /// Converged when neither has more. Its work paces itself.
    #[cfg(feature = "terrain")]
    #[allow(clippy::too_many_arguments)]
    async fn escape_terrain_frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, restart: bool, preview: bool, width: u32, height: u32, budget_ms: f64) -> Result<(FrameOut, Option<f64>), String> {
        let clock = self.clock();
        // One engine at a time: the footprint is a whole escape renderer.
        if let Some(e) = self.escape.take() {
            e.destroy();
        }
        let Frames { renderer, terrain, effects, .. } = self;
        let (renderer, ..) = renderer.as_mut().expect("built");
        let t = terrain.get_or_insert_with(|| crate::escape::footprint::EscapeTerrain::new(device, width, height));
        t.resize(device, width, height);
        if restart {
            // No blocking wait in a browser (`EscapeRenderer::set_fixed_chunk`).
            #[cfg(target_arch = "wasm32")]
            t.footprint_renderer().set_fixed_chunk(true);
            crate::renderer::render::prepare_escape(t.footprint_renderer(), device, queue, config).await;
        }
        // The measure colouring's coarse pass lands between frames: ask,
        // and draw the sections again when it has.
        let fp = t.footprint_renderer();
        if fp.coarse_pending() && fp.ensure_coarse(device, queue, &config.escape, &config.flame) {
            t.invalidate_footprint();
        }
        let coarse = t.footprint_renderer().coarse_pending();
        let palette = renderer.escape_palette_view(config.escape.palette_map.stepped);
        let steps = t.section_ms().map_or(1, |ms| (budget_ms as f32 / ms.max(0.5)).floor().clamp(1.0, 4.0) as u32);
        let filling = t.update(device, queue, config, width, height, palette, renderer.palette_generation(), steps);
        // Motion blur at rest: the tier's passes round the moments' views,
        // over the frame's ground (the app viewport's way).
        let blur: &[FractalConfig] = if preview { &[] } else { &self.moments };
        let drawing = t.render_viewport_moments(device, queue, config, blur);
        let path = config.escape.terrain.tier != crate::config::escape::RenderTier::Lit;
        let samples = path.then(|| t.path_progress().0);
        let missing = t.sections_missing();
        let converged = !filling && !drawing && missing == 0 && !coarse && !preview;
        let progress = if converged {
            Some(1.0)
        } else if let (Some(n), 0) = (samples, missing) {
            Some((f64::from(n) / f64::from(config.escape.path.samples.max(1))).min(1.0))
        } else {
            None
        };
        let pixels = Self::finish(renderer, effects, device, queue, config, (width, height), None, Picture::Image(t.output_view()), 1.0, clock).await?;
        let out = FrameOut { pixels, width, height, converged, progress, restarted: restart, iterations: None, step: None, steps_run: None, paused: false, preview, samples };
        Ok((out, None))
    }

    /// One simulation frame: its steps a frame through the grid governor
    /// and the ceiling, unless held or at its step cap; then the colouring.
    #[allow(clippy::too_many_arguments)]
    async fn sim_frame(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, restart: bool, width: u32, height: u32, budget_ms: f64) -> Result<(FrameOut, Option<f64>), String> {
        let clock = self.clock();
        let reseed = std::mem::take(&mut self.reseed);
        let resumed = std::mem::take(&mut self.resumed);
        let follow = self.timeline.is_some_and(|t| t.steps_follow_time);
        // A step's cost is the model's, its layers' and parameters', on
        // its grid: what the frames taught of another model or another
        // grid does not hold.
        if restart {
            let identity = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                (crate::sim::governor::sim_cost_identity(&config.sim), config.sim.grid.cells()).hash(&mut h);
                h.finish()
            };
            if identity != self.sim_identity {
                self.sim_identity = identity;
                self.pace.reset();
                self.sim_ramp = SIM_FIRST_STEPS;
            }
        }
        let asked = config.sim.steps_per_frame.clamp(1, MAX_SIM_STEPS);
        let Frames {
            renderer,
            sim,
            effects,
            pace,
            sim_ramp,
            paused,
            run_past,
            #[cfg(feature = "terrain")]
            sim_terrain,
            #[cfg(feature = "terrain")]
            moments,
            ..
        } = self;
        let (renderer, ..) = renderer.as_mut().expect("built");
        let s = sim.get_or_insert_with(|| crate::sim::SimRenderer::new(device, &config.sim, width, height));
        if restart {
            s.resize(device, &config.sim, width, height);
            if config.sim.use_transforms {
                s.set_layer_transforms(device, queue, &config.flame);
            }
        }
        // Where the run is, and its cap: the config's step count, 0 for
        // none. The app's Run stops at the cap once; let go there, the run
        // goes on past it until the cap changes or the run starts over.
        let from = if reseed || s.will_reseed(&config.sim) { 0 } else { s.step_index() };
        let cap = config.sim.steps;
        // Under an animation's step track the count is a target: back past
        // it, the run starts again from the seed (it cannot run backward).
        let back = follow && from > cap;
        if back {
            s.request_seed();
        }
        let from = if back { 0 } else { from };
        if from == 0 {
            *run_past = None;
        }
        if resumed && cap > 0 && from >= cap {
            *run_past = Some(cap);
        }
        let capped = follow || (cap > 0 && *run_past != Some(cap));
        let running = if follow { from < cap } else { !*paused && !(capped && from >= cap) };
        // The steps a frame, under the ceiling once the step cost is
        // known, and a few doubling each frame until it is.
        let mut n = 0;
        if running {
            // A target: as many as fit the frame, not the panel's speed.
            n = if follow { cap - from } else { asked };
            // The governor (D4): capped at the steps that fit the frame,
            // at least one, so a frame shows a new step without waiting on
            // more than it can do. A page wanting more passes more budget.
            if let Some(fits) = pace.allowed(budget_ms) {
                n = n.min((fits.floor() as u32).max(1));
            }
            if pace.fit().is_none() {
                n = n.min(*sim_ramp);
                *sim_ramp = sim_ramp.saturating_mul(2).min(MAX_SIM_STEPS);
                // Lost the step cost with the steps held: half of them
                // once, for a line through the two.
                if pace.wants_spread() {
                    n = n.div_ceil(2);
                }
            }
        }
        let target = if capped { from.saturating_add(n).min(cap) } else { from.saturating_add(n) };
        if reseed {
            s.request_seed();
        }
        // `advance_steps` seeds first when the seed identity changed.
        if reseed || back || n > 0 || s.will_reseed(&config.sim) {
            s.advance_steps(device, queue, &config.sim, target, None);
        }
        s.color(device, queue, &config.sim, renderer.palette_view());
        let step = s.step_index();
        let ran = step.saturating_sub(from);
        // A terrain: its ground made from the field as this frame left it,
        // then a frame of its tier -- lit while the run steps, traced once
        // it rests (Auto), as the app's viewport.
        let mut terrain_busy = false;
        let mut samples = None;
        #[cfg(feature = "terrain")]
        let view = if config.sim.terrain_active() {
            let t = sim_terrain.get_or_insert_with(|| crate::sim::terrain::SimTerrain::new(device, config, width, height));
            t.resize(device, width, height);
            t.update(device, queue, s, config, renderer.palette_view());
            terrain_busy = t.render_viewport_moments(device, queue, config, moments);
            if crate::sim::terrain::SimTerrain::path_traces(config) {
                samples = Some(t.path_progress().0);
            }
            t.output_view()
        } else {
            if let Some(t) = sim_terrain.take() {
                t.destroy();
            }
            s.output_view()
        };
        #[cfg(not(feature = "terrain"))]
        let view = s.output_view();
        let pixels = Self::finish(renderer, effects, device, queue, config, (width, height), None, Picture::Image(view), 1.0, clock).await?;
        let out = FrameOut {
            pixels,
            width,
            height,
            converged: ((*paused && !follow) || (capped && step >= cap)) && !terrain_busy,
            progress: capped.then(|| (f64::from(step) / f64::from(cap)).min(1.0)),
            restarted: restart,
            iterations: None,
            step: Some(step),
            steps_run: Some(ran),
            paused: *paused && !follow,
            preview: false,
            samples,
        };
        Ok((out, Some(f64::from(ran))))
    }
}

/// Whether `config` draws a terrain, a 3D height field of its picture
/// (escape-time or simulation), which this build draws.
fn terrain_on(config: &FractalConfig) -> bool {
    #[cfg(feature = "terrain")]
    {
        match config.render_mode {
            RenderMode::Escape => config.escape.terrain_active(),
            RenderMode::Simulation => config.sim.terrain_active(),
            _ => false,
        }
    }
    #[cfg(not(feature = "terrain"))]
    {
        let _ = config;
        false
    }
}

/// The accumulation cleared for the config's view, its counters zeroed.
fn reset(renderer: &mut FlameRenderer, enc: &mut wgpu::CommandEncoder, queue: &Queue, c: &FractalConfig) {
    renderer.reset(
        enc,
        queue,
        flame_ipt(c),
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
    );
}

/// One flame dispatch at the config's view, `ipt` iterations a thread:
/// the samples it plotted.
#[allow(clippy::too_many_arguments)]
fn dispatch(renderer: &mut FlameRenderer, enc: &mut wgpu::CommandEncoder, queue: &Queue, device: &Device, c: &FractalConfig, groups: u32, ipt: u32, clear_histogram: bool, clear_paths: bool) -> u64 {
    renderer.compute_pass(
        enc,
        queue,
        device,
        groups,
        ipt,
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
