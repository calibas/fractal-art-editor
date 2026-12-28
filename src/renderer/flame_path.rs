//! A 3D flame path traced (docs/archive/projects/flame-path-tracing.md): the flame
//! as a geometry of `escape::path_core`, beside a terrain and a solid. The
//! camera's ray meets the lit render's own surface, a pixel's each; every
//! ray after it goes through the light grid. The traced light takes the
//! place of the lit tier's in the picture the depth of field and the tone
//! map read, at the lit picture's density.

use std::sync::{Arc, Mutex};

use web_time::Instant;
use wgpu::*;

use crate::config::FractalConfig;
use crate::escape::environment::EnvSlot;
use crate::escape::path_core::{self, PathParamsGpu, PathSettings, PathSplit, PathSum};
use crate::escape::terrain::{TerrainParamsGpu, WALK_COMMON};
use crate::gpu::timer::PassTimer;
use crate::renderer::light_grid::{GridFit, GridTextures, Traced};

/// How far off a surface its rays start, in cells: its own shell is about
/// that thick in the grid, and would shade it.
const LIFT: f32 = 1.5;
/// The tangent of half the least angle a sky is seen through, whatever the
/// flame's perspective: with little or none it would be one colour.
const LEAST_SKY: f32 = 0.35;
/// How sharp the lights' shadows are, as a solid's by default
/// (`shadow_sharpness`).
const LIGHT_SHARPNESS: f32 = 12.0;
/// Samples a pixel in one dispatch, at most.
const MOST_SAMPLES: u32 = 8;
/// A live view's first dispatch, in samples: until one has been timed.
const FIRST_WORK: f64 = 131_072.0;
/// How long a live view keeps a picture before a better one.
const SHOW_EVERY: std::time::Duration = std::time::Duration::from_millis(250);

fn flame_path_wgsl() -> String {
    format!(
        "{}\n{}\n{}",
        WALK_COMMON.replace("//__IFS_RIG__", &crate::escape::assembler::ifs_rig_jittered(false)),
        path_core::PT_CORE_WGSL.replace("//__LENS_APPLY_RAY__", ""),
        include_str!("../../shaders/flame_path.wgsl"),
    )
}

/// The flame's world (y down, z toward the viewer) to the tracer's (z up),
/// and back: `flame_turn`.
fn turned(v: [f32; 3]) -> [f32; 3] {
    [v[0], -v[2], -v[1]]
}

/// The view a flame is traced in, and how the tone map shows it.
#[derive(Debug)]
pub(crate) struct FlameView {
    pub zoom: f32,
    pub rotation: f32,
    pub pan: [f32; 2],
    pub perspective: f32,
    /// `shade_pass::effective_camera_rows`, and where the camera is.
    pub rows: [[f32; 3]; 3],
    pub camera: [f32; 3],
    /// The depth fog the shade pass draws: strength, start, colour.
    pub fog: (f32, f32, [f32; 3]),
    /// The density that shows a surface's colour at its full strength.
    pub even_density: f32,
    /// The density at which a pixel's mass makes a surface, before
    /// perspective (`solid_surface.wgsl`'s amount, in the picture's).
    pub surface_mass: f32,
    /// Its tone map as a Linear one's exposure and gamma, for a colour at
    /// that density.
    pub shown: (f32, f32),
    /// Where the sky shows: the density every pixel is given, and the scale
    /// of its colour (`sky_shown`).
    pub sky: (f32, f32),
    pub fit: GridFit,
    /// Traced pixels to one of the picture's: four where it is rendered at
    /// twice its size, each then with a quarter of the samples.
    pub share: u32,
    /// The whole picture's size, and where in it the frame traced is.
    pub picture: (u32, u32),
    pub origin: (u32, u32),
}

impl FlameView {
    /// `config`'s, at `picture`'s size: whole, a pixel each. `even`: the
    /// density that shows a colour at its full strength; `sample_density`,
    /// the tone map's.
    pub fn of(config: &FractalConfig, picture: (u32, u32), even: f32, sample_density: f32, fit: GridFit) -> Self {
        FlameView {
            zoom: config.zoom,
            rotation: config.rotation,
            pan: [config.pan_x as f32, config.pan_y as f32],
            perspective: config.perspective_strength,
            rows: crate::renderer::shade_pass::effective_camera_rows(config.camera_rotation_x, config.camera_rotation_y, config.camera_bank),
            camera: [config.camera_x, config.camera_y, config.camera_z],
            fog: if config.fog_strength > 0.0 {
                (config.fog_strength, config.fog_start, path_core::shown(config, config.background_color))
            } else {
                (0.0, 0.0, [0.0; 3])
            },
            even_density: even,
            surface_mass: {
                let (w, h) = (picture.0 as f32, picture.1 as f32);
                let scale = w.min(h) * 0.25 * config.zoom.max(1.0e-6);
                (config.surface_density as f32 * sample_density * w * h / (scale * scale)).max(1.0e-6)
            },
            shown: match config.tonemap_mode {
                crate::scene::tonemap::ToneMapMode::Logarithmic => {
                    let (bright, cover) = shown_at(config, picture, even, sample_density);
                    (bright * cover, 1.0)
                }
                crate::scene::tonemap::ToneMapMode::DensityVisualization => (1.0, 1.0),
                // How far a surface hides the background is part of how
                // bright it is, as in `sky_shown`.
                crate::scene::tonemap::ToneMapMode::Linear => {
                    let (bright, cover) = shown_at(config, picture, even, sample_density);
                    (bright * cover.max(1.0e-3).powf(config.gamma), config.gamma)
                }
            },
            sky: sky_shown(config, picture, even, sample_density),
            fit,
            share: 1,
            picture,
            origin: (0, 0),
        }
    }
}

/// How the tone map shows a colour of 1 at `density` -- how bright, and how
/// far it hides the background -- as tonemap.wgsl does. Log's brightness is
/// proportional to the colour (at vibrancy 1; near enough below).
fn shown_at(config: &FractalConfig, picture: (u32, u32), density: f32, sample_density: f32) -> (f32, f32) {
    use crate::scene::tonemap::ToneMapMode;
    let whole = (density * config.density_scale).clamp(0.0, 1.0);
    let (bright, cover) = match config.tonemap_mode {
        ToneMapMode::Linear => (config.exposure, whole),
        ToneMapMode::DensityVisualization => (1.0, 1.0),
        ToneMapMode::Logarithmic => {
            // The picture's, in the flame's own units (`update_tonemap`).
            let (w, h) = (picture.0 as f32, picture.1 as f32);
            let area = w * h / (w.min(h) * 0.25 * config.zoom.max(1.0e-6)).powi(2);
            let gamma = if config.gamma > 0.0 { 1.0 / config.gamma } else { 1.0 };
            let k1 = crate::config::defaults::BRIGHT_ADJUST * config.brightness * 268.0 / 256.0;
            let d = k1 * (1.0 + density * 100.0 / (area * sample_density)).log10();
            // Below the threshold its curve is eased into a line.
            let (threshold, mut alpha) = (config.gamma_threshold, d.powf(gamma));
            if threshold > 0.0 && d <= threshold {
                let toward = d / threshold;
                alpha = (1.0 - toward) * d * threshold.powf(gamma - 1.0) + toward * alpha;
            }
            let own = alpha.clamp(0.0, 1.0);
            let t = ((own - config.alpha_blend_low) / (config.alpha_blend_high - config.alpha_blend_low).max(1.0e-6)).clamp(0.0, 1.0);
            let cover = own + (whole - own) * t * t * (3.0 - 2.0 * t);
            (256.0 / config.white_level.max(1.0) * alpha * config.exposure, cover)
        }
    };
    if !config.effective_levels_enabled() {
        return (bright, cover);
    }
    let of = (density / sample_density.max(1.0e-6) - config.levels_low) / (config.levels_high - config.levels_low).max(1.0e-3);
    (bright, cover.min(of.clamp(0.0, 1.0).powf(config.levels_gamma.max(1.0e-3))))
}

/// The density a picture with a sky in it is shown at -- the least that
/// hides all of the background, since the sky does -- and what a colour is
/// scaled by to look there as it does at `even`.
fn sky_shown(config: &FractalConfig, picture: (u32, u32), even: f32, sample_density: f32) -> (f32, f32) {
    let at = |d| shown_at(config, picture, d, sample_density);
    let mut d = even.max(1.0e-3);
    for _ in 0..60 {
        if at(d).1 > 0.998 {
            break;
        }
        d *= 2.0;
    }
    let ((was, some), (is, all)) = (at(even), at(d));
    let to = was * some / (is * all).max(1.0e-9);
    let linear = config.tonemap_mode == crate::scene::tonemap::ToneMapMode::Linear;
    (d, if linear { to.powf(config.gamma) } else { to })
}

/// How fast a live view's dispatches go: by the GPU's own clock, or timed to
/// each one's completion where it has none (which is noticed once a frame:
/// a short one looks slow).
#[derive(Debug, Default)]
struct Pace {
    last_done: Option<Instant>,
    in_flight: u32,
    /// Samples a millisecond.
    speed: Option<f64>,
}

impl Pace {
    /// `work` took `ms`.
    fn took(&mut self, ms: f64, work: u64) {
        let speed = work as f64 / ms.max(0.2);
        self.speed = Some(self.speed.map_or(speed, |s| speed.clamp(s * 0.25, s * 2.0)));
    }

    /// A dispatch of `work` handed over at `began` is done.
    fn done(&mut self, began: Instant, now: Instant, work: u64) {
        self.in_flight = self.in_flight.saturating_sub(1);
        // One waited for the one before it.
        let from = self.last_done.map_or(began, |l| l.max(began));
        self.last_done = Some(now);
        self.took(now.duration_since(from).as_secs_f64() * 1000.0, work);
    }

    /// What fits in `ms`.
    fn work(&self, ms: f64) -> u64 {
        self.speed.map_or(FIRST_WORK, |s| s * ms).clamp(4096.0, f64::from(1u32 << 26)) as u64
    }
}

/// The composite's uniform: `Out` in shaders/flame_path_out.wgsl.
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct OutParams {
    fog: [f32; 4],
    fog_start: f32,
    sky_density: f32,
    width: u32,
    height: u32,
    sky_scale: f32,
    _pad: [u32; 3],
}

/// The full-frame textures, made at the first trace.
struct Frame {
    size: (u32, u32),
    textures: Vec<Texture>,
    /// The lit render's surfaces (`surface_main`): colour, normal.
    surface: [TextureView; 2],
    traced: TextureView,
    picture: TextureView,
}

impl Frame {
    fn new(device: &Device, size: (u32, u32)) -> Self {
        let mut textures = Vec::new();
        let mut make = |label| {
            let t = device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba32Float,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = t.create_view(&Default::default());
            textures.push(t);
            view
        };
        let surface = [make("Flame Path Colour"), make("Flame Path Normal")];
        let traced = make("Flame Path Traced");
        let picture = make("Flame Path Picture");
        Frame { size, textures, surface, traced, picture }
    }
}

/// Samples under way over the frame, a slice of it a dispatch.
struct Pass {
    samples: u32,
    listed: bool,
    /// The pixels (or the list's entries) done, and in all.
    done: u32,
    of: u32,
}

pub(crate) struct FlamePath {
    layout: BindGroupLayout,
    pipeline: ComputePipeline,
    out_pipeline: ComputePipeline,
    params: Buffer,
    out_params: Buffer,
    sum: PathSum,
    env: EnvSlot,
    frame: Option<Frame>,
    settings: PathSettings,
    target: u32,
    /// The lights' shadow strength and angular radius.
    shadow: (f32, f32),
    pass: Option<Pass>,
    /// What a live view's samples are of, and how they go.
    key: String,
    levels: [f32; 4],
    pace: Arc<Mutex<Pace>>,
    /// The live view's dispatches timed; `Some(None)`, the device cannot.
    timer: Option<Option<PassTimer>>,
    /// The samples in the live picture, and when it was made.
    showed: (u32, Option<Instant>),
}

impl FlamePath {
    pub fn new(device: &Device) -> Self {
        let entry = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None };
        let uniform = |b| entry(b, BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None });
        let storage = |b| entry(b, BindingType::Buffer { ty: BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None });
        let texture = |b, view_dimension, filterable| entry(b, BindingType::Texture { sample_type: TextureSampleType::Float { filterable }, view_dimension, multisampled: false });
        let (flat, deep) = (TextureViewDimension::D2, TextureViewDimension::D3);
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Flame Path"),
            entries: &[
                uniform(0),
                texture(1, deep, false),
                texture(2, deep, false),
                texture(3, deep, false),
                texture(4, flat, false),
                texture(5, flat, false),
                texture(6, flat, false),
                storage(8),
                uniform(9),
                storage(10),
                texture(14, flat, true),
                entry(15, BindingType::Sampler(SamplerBindingType::Filtering)),
            ],
        });
        let compute = |label, source: String, entry_point, layout: Option<&BindGroupLayout>| {
            let module = device.create_shader_module(ShaderModuleDescriptor { label: Some(label), source: ShaderSource::Wgsl(source.into()) });
            let layout = layout.map(|l| device.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some(label), bind_group_layouts: &[Some(l)], immediate_size: 0 }));
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(label),
                layout: layout.as_ref(),
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let buffer = |label, size| {
            device.create_buffer(&BufferDescriptor { label: Some(label), size, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false })
        };
        FlamePath {
            pipeline: compute("Flame Path", flame_path_wgsl(), "main", Some(&layout)),
            out_pipeline: compute("Flame Path Picture", include_str!("../../shaders/flame_path_out.wgsl").into(), "out_main", None),
            layout,
            params: buffer("Flame Path Params", std::mem::size_of::<TerrainParamsGpu>() as u64),
            out_params: buffer("Flame Path Picture Params", std::mem::size_of::<OutParams>() as u64),
            sum: PathSum::new(device, 1),
            env: EnvSlot::default(),
            frame: None,
            settings: PathSettings::default(),
            target: 0,
            shadow: (1.0, 0.0),
            pass: None,
            key: String::new(),
            levels: [0.0; 4],
            pace: Default::default(),
            timer: None,
            showed: (0, None),
        }
    }

    /// Make the textures for a frame this size, and hand over the two the
    /// lit render's surfaces are written to.
    pub fn surfaces(&mut self, device: &Device, size: (u32, u32)) -> &[TextureView; 2] {
        if self.frame.as_ref().is_some_and(|f| f.size != size) {
            // Not destroyed: the frame's encoder may still name them.
            self.frame = None;
        }
        &self.frame.get_or_insert_with(|| Frame::new(device, size)).surface
    }

    /// Start over: `config` seen from `view`. The surfaces are written and
    /// the grid is packed by the caller.
    pub fn begin(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, view: &FlameView) {
        let (w, h) = self.frame.as_ref().expect("surfaces() first").size;
        let trace = &config.flame_path;
        // The sky's light and the background, as the Linear tone map that
        // shows this flame's surfaces alike would have them.
        let mut shown = config.clone();
        (shown.exposure, shown.gamma) = view.shown;
        self.env.set(device, queue, path_core::environment_settings(trace, &shown));

        self.pass = None;
        self.sum.ensure(device, w * h);
        let mut settings = path_core::path_settings_from(trace, &shown, 1.0, 0.05);
        // The picture's depth of field is the lens.
        settings.aperture = 0.0;
        self.sum.set_guided(device, settings.denoise);
        self.sum.set_adaptive(device, settings.noise_threshold > 0.0);
        settings.denoise = self.sum.guided();
        if !self.sum.adaptive() {
            settings.noise_threshold = 0.0;
        }
        if self.env.in_use().is_none() {
            settings.env = [0.0; 4];
        }
        let rig = &config.solid_shading;
        if let Some((sun, set)) = self.env.sun() {
            let lights: f32 = rig.lights.iter().filter(|l| l.enabled).map(|l| l.intensity.max(0.0)).sum();
            let brightest = lights + sun.power(set.scale).iter().cloned().fold(0.0f32, f32::max);
            settings.clamp = settings.clamp.max(10.0 * brightest);
            settings.clamp_indirect = settings.clamp_indirect.max(brightest);
        }
        self.sum.set_material(&settings);
        self.sum.reset();
        self.settings = settings;
        self.target = trace.samples.div_ceil(view.share.max(1)).max(1);
        self.showed = (0, None);
        self.shadow = (rig.shadow_strength.clamp(0.0, 1.0), path_core::light_radius(LIGHT_SHARPNESS));

        let row = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        let minus = |v: [f32; 3]| v.map(|c| -c);
        let n = view.fit.side as f32;
        let (pw, ph) = view.picture;
        let long = 4.0 * pw.max(ph) as f32 / pw.min(ph).max(1) as f32 / view.zoom.max(1.0e-6);
        let sky_tan = (view.perspective.abs() * 2.0 / view.zoom.max(1.0e-6)).max(LEAST_SKY);
        let sky = path_core::sky_seen(trace, &shown);
        let seen = self.env.in_use().map_or(sky.is_some(), |e| e.backdrop);
        let [gloss, rough, glow, metallic, reflectance] = path_core::lit_material(config);

        let mut f = [[0.0f32; 4]; 48];
        f[0] = row(view.fit.corner, 1.0 / view.fit.cell);
        f[1] = [n, LIFT, view.even_density, rig.shading_strength.clamp(0.0, 1.0)];
        f[2] = [view.pan[0], view.pan[1], sky_tan, 2.0 * sky_tan.atan()];
        // Right, up and forward: the camera's y is down, and it looks
        // along its -z.
        let axes = [turned(view.rows[0]), turned(minus(view.rows[1])), turned(minus(view.rows[2]))];
        f[3] = row(axes[2], gloss);
        f[4] = row(axes[0], rough);
        f[5] = row(axes[1], glow);
        f[6] = [view.zoom.max(1.0e-6), view.rotation, view.perspective, 2.0 * long];
        f[8] = [rig.shading_strength, rig.ambient, rig.diffuse, rig.specular];
        f[9] = [rig.shininess, 0.0, 0.0, 0.0];
        f[10][3] = metallic;
        let mut lights = 0;
        for l in rig.lights.iter().take(4).filter(|l| l.directional_on() && l.intensity > 0.0) {
            let c = crate::renderer::shade_pass::splat_light_dir(l);
            let world = std::array::from_fn(|k| c[0] * view.rows[0][k] + c[1] * view.rows[1][k] + c[2] * view.rows[2][k]);
            f[11 + lights * 2] = row(turned(world), l.intensity);
            f[12 + lights * 2] = row(l.color, 0.0);
            lights += 1;
        }
        f[7][2] = lights as f32;
        if let Some(z) = sky {
            f[20] = row(z, 1.0);
        }
        for k in 0..3 {
            f[21 + k] = row(view.rows[k], view.camera[k]);
        }
        f[24] = row(path_core::shown(&shown, config.background_color), if seen { view.surface_mass } else { 0.0 });
        // The studio turns with the camera, as the lights do.
        f[32] = [path_core::studio_level(trace, &shown), 2.0, 1.0 - reflectance, 0.0];
        for k in 0..3 {
            f[33 + k] = row(axes[k], 0.0);
        }
        self.env.pack(&mut f, rig.rig_untouched());
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&TerrainParamsGpu::for_flame(view.picture, [view.origin.0, view.origin.1, w, h], self.shadow.0, f)));
        // A surface fogged through is the background: what shows behind it,
        // or the sky's own where the sky does.
        let fogged = if seen { path_core::shown(&shown, config.background_color) } else { view.fog.2 };
        let out = OutParams {
            fog: row(fogged, view.fog.0),
            fog_start: view.fog.1,
            sky_density: if seen { view.sky.0 } else { 0.0 },
            width: w,
            height: h,
            sky_scale: view.sky.1,
            _pad: [0; 3],
        };
        queue.write_buffer(&self.out_params, 0, bytemuck::bytes_of(&out));
    }

    /// The samples a pixel has.
    pub fn samples(&self) -> u32 {
        self.sum.count()
    }

    /// The samples a pixel is to have, and the share of them it has, with
    /// a part-done pass counted.
    pub fn progress(&self) -> (u32, f32) {
        if self.pass.is_none() && self.sum.done(self.target) {
            return (self.target, 1.0);
        }
        let part = self.pass.as_ref().map_or(0.0, |p| p.samples as f32 * p.done as f32 / p.of.max(1) as f32);
        (self.target, ((self.sum.count() as f32 + part) / self.target as f32).min(1.0))
    }

    /// Whether the samples are of `config` seen from `view`; if not, the
    /// caller begins again. How bright the flame shows is measured, and goes
    /// on settling a little after the picture is finished: a hundredth's
    /// difference is none.
    pub fn is_of(&mut self, config: &FractalConfig, view: &FlameView) -> bool {
        let v = view;
        let seen = (v.zoom, v.rotation, v.pan, v.perspective, v.rows, v.camera, v.fog, v.shown.1, &v.fit, v.share, v.picture, v.origin);
        let key = format!("{seen:?}|{:?}|{:?}|{:?}", config.flame_path, config.solid_shading, config.background_color);
        let levels = [v.even_density, v.shown.0, v.sky.0, v.sky.1];
        let same = key == self.key && levels.iter().zip(self.levels).all(|(a, b)| (a - b).abs() <= 0.01 * b.abs());
        if !same {
            (self.key, self.levels) = (key, levels);
        }
        same
    }

    /// Whether the samples are a live view's.
    pub fn tracing(&self) -> bool {
        !self.key.is_empty()
    }

    /// The samples are of nothing any more.
    pub fn forget(&mut self) {
        self.key.clear();
    }

    /// One frame of a live view, `ms` of the GPU's time: whether there is
    /// more to do, and whether [`Self::show`] is due -- its first picture
    /// at `show_from` samples.
    pub fn live(&mut self, device: &Device, queue: &Queue, grid: &GridTextures, lit: &TextureView, ms: f64, show_from: u32) -> Traced {
        let timer = self.timer.get_or_insert_with(|| PassTimer::new(device, queue));
        let (clocked, timed) = (timer.is_some(), timer.as_mut().and_then(PassTimer::collect));
        let work = {
            let mut pace = self.pace.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(t) = timed {
                pace.took(t.ms, t.iterations);
            }
            // The queue stays short whatever a dispatch turned out to cost.
            if pace.in_flight >= 2 {
                return Traced { working: true, ..Default::default() };
            }
            pace.in_flight += 1;
            pace.work(ms)
        };
        let began = Instant::now();
        let done = self.step(device, queue, grid, lit, work);
        if done == 0 {
            self.pace.lock().unwrap_or_else(|e| e.into_inner()).in_flight -= 1;
        } else {
            let pace = Arc::clone(&self.pace);
            queue.on_submitted_work_done(move || {
                let mut pace = pace.lock().unwrap_or_else(|e| e.into_inner());
                if clocked {
                    pace.in_flight = pace.in_flight.saturating_sub(1);
                } else {
                    pace.done(began, Instant::now(), done);
                }
            });
        }
        let have = self.sum.count();
        let finished = self.pass.is_none() && self.sum.done(self.target);
        let due = match self.showed {
            (_, None) => have >= show_from.min(self.target),
            // The first few each halve the noise.
            (n, Some(at)) => have > n && (have >= n * 2 || at.elapsed() >= SHOW_EVERY),
        };
        let drew = self.pass.is_none() && have > 0 && (due || (finished && self.showed.0 != u32::MAX));
        if drew {
            self.showed = (if finished { u32::MAX } else { have }, Some(Instant::now()));
        }
        Traced { working: !finished, drew, relight: false }
    }

    /// Whether the live picture is the last.
    pub fn shown_last(&self) -> bool {
        self.showed.0 == u32::MAX
    }

    /// Trace about `work` samples in one dispatch, or none once finished;
    /// how many it was. Where a sample of every pixel is more, a slice of
    /// the frame at a time.
    fn step(&mut self, device: &Device, queue: &Queue, grid: &GridTextures, lit: &TextureView, work: u64) -> u64 {
        let frame = self.frame.as_ref().expect("begin() first");
        let (w, h) = frame.size;
        self.sum.poll(device);
        if self.pass.is_none() {
            if self.sum.done(self.target) {
                return 0;
            }
            let count = self.sum.count();
            let listed = self.sum.listed();
            let of = if listed { self.sum.active().unwrap_or(w * h).clamp(1, w * h) } else { w * h };
            let samples = (work / u64::from(of)).clamp(1, u64::from(MOST_SAMPLES)) as u32;
            let samples = samples.min(self.target - count).min(self.sum.next_check().map_or(u32::MAX, |c| c - count)).max(1);
            self.pass = Some(Pass { samples, listed, done: 0, of });
        }
        let pass = self.pass.as_mut().expect("just made");
        let fits = (work / u64::from(pass.samples)).clamp(64, u64::from(u32::MAX)) as u32;
        let left = pass.of - pass.done;
        let (first, count) = (self.sum.count(), pass.samples);
        let params = |band| PathParamsGpu::new(&self.settings, first, count, 0.0, self.shadow.0, self.shadow.1, band);
        let (params, groups, pixels) = if pass.listed {
            let entries = (fits / 64 * 64).min(left);
            (params((0, h)).from_list(pass.done, entries), path_core::list_groups(entries), entries)
        } else {
            let rows = (fits / w / 8 * 8).max(8).min(left / w);
            (params((pass.done / w, rows)), (w.div_ceil(8), rows.div_ceil(8)), rows * w)
        };
        let params = params.buffer(device, queue);
        let (env, sampler) = self.env.bindings(device);
        let view = |t| BindingResource::TextureView(t);
        let entries = [
            (0, self.params.as_entire_binding()),
            (1, view(&grid.cells)),
            (2, view(&grid.blocks)),
            (3, view(&grid.colours)),
            (4, view(&frame.surface[0])),
            (5, view(&frame.surface[1])),
            (6, view(lit)),
            (8, self.sum.buffer().as_entire_binding()),
            (9, params.as_entire_binding()),
            (10, self.sum.guide_buffer().as_entire_binding()),
            (14, view(&env)),
            (15, BindingResource::Sampler(&sampler)),
        ];
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Flame Path"),
            layout: &self.layout,
            entries: &entries.map(|(binding, resource)| BindGroupEntry { binding, resource }),
        });
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Flame Path") });
        let timer = self.timer.as_mut().and_then(Option::as_mut);
        let writes = timer.as_ref().and_then(|t| t.writes());
        let timing = writes.is_some();
        {
            let mut p = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Flame Path"), timestamp_writes: writes });
            p.set_pipeline(&self.pipeline);
            p.set_bind_group(0, &group, &[]);
            p.dispatch_workgroups(groups.0, groups.1, 1);
        }
        if let Some(t) = timer.filter(|_| timing) {
            t.after_pass(&mut encoder, u64::from(pixels) * u64::from(count), 0);
        }
        queue.submit(Some(encoder.finish()));
        pass.done += pixels;
        if pass.done >= pass.of {
            self.pass = None;
            self.sum.add(count);
            let _ = self.sum.check_if_due(device, queue, w, h, &self.settings);
        }
        u64::from(pixels) * u64::from(count)
    }

    /// The samples so far as the picture, in the lit one's place; `now`,
    /// denoised whatever its schedule. Between whole samples only.
    pub fn show(&mut self, device: &Device, queue: &Queue, lit: &TextureView, now: bool) {
        let frame = self.frame.as_ref().expect("begin() first");
        let (w, h) = frame.size;
        if now {
            self.sum.resolve_now(device, queue, &frame.traced, w, h, PathSplit::rows(0));
        } else {
            self.sum.resolve(device, queue, &frame.traced, w, h, PathSplit::rows(0));
        }
        let entries = [
            self.out_params.as_entire_binding(),
            BindingResource::TextureView(&frame.traced),
            BindingResource::TextureView(lit),
            BindingResource::TextureView(&frame.surface[1]),
            BindingResource::TextureView(&frame.picture),
        ];
        let entries: Vec<_> = entries.into_iter().enumerate().map(|(i, resource)| BindGroupEntry { binding: i as u32, resource }).collect();
        let group = device.create_bind_group(&BindGroupDescriptor { label: Some("Flame Path Picture"), layout: &self.out_pipeline.get_bind_group_layout(0), entries: &entries });
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Flame Path Picture") });
        {
            let mut p = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Flame Path Picture"), timestamp_writes: None });
            p.set_pipeline(&self.out_pipeline);
            p.set_bind_group(0, &group, &[]);
            p.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
        }
        queue.submit(Some(encoder.finish()));
    }

    /// Trace the rest of the samples, in dispatches of about `aim` seconds,
    /// each waited for, `go_on` asked between them.
    pub async fn finish(&mut self, device: &Device, queue: &Queue, grid: &GridTextures, lit: &TextureView, aim: f64, mut go_on: impl FnMut(f32) -> bool) -> bool {
        let mut work = FIRST_WORK as u64;
        loop {
            if !go_on(self.progress().1) {
                return false;
            }
            let began = Instant::now();
            let done = self.step(device, queue, grid, lit, work);
            if done == 0 {
                return true;
            }
            crate::gpu::settled(device, queue).await;
            let pace = aim / began.elapsed().as_secs_f64().max(1.0e-4);
            work = ((done as f64 * pace.clamp(0.25, 2.0)) as u64).clamp(1 << 14, 1 << 26);
        }
    }

    /// The picture's texture, to copy from.
    pub fn picture_texture(&self) -> &Texture {
        &self.frame.as_ref().expect("begin() first").textures[3]
    }

    /// The picture [`Self::show`] made.
    pub fn picture(&self) -> &TextureView {
        &self.frame.as_ref().expect("begin() first").picture
    }

    /// Free the GPU resources now (dropping frees nothing on WebGPU).
    pub fn destroy(&self) {
        self.params.destroy();
        self.out_params.destroy();
        self.sum.destroy();
        for t in self.frame.iter().flat_map(|f| &f.textures) {
            t.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Pace;
    use web_time::{Duration, Instant};

    /// A dispatch that waited behind another is timed from that one's end,
    /// and one odd time moves the speed by a bounded step.
    #[test]
    fn a_live_views_pace() {
        let (t, ms) = (Instant::now(), Duration::from_millis);
        let mut p = Pace { in_flight: 2, ..Default::default() };
        p.done(t, t + ms(10), 1_000_000);
        assert_eq!(p.work(12.0), 1_200_000);
        p.done(t + ms(1), t + ms(20), 1_000_000);
        assert_eq!((p.work(12.0), p.in_flight), (1_200_000, 0));
        p.done(t + ms(30), t + ms(1030), 1_000_000);
        assert_eq!(p.work(12.0), 300_000);
    }

    use crate::config::escape::RenderTier;
    use crate::config::FractalConfig;
    use crate::renderer::raw::RawImage;

    const SIZE: (u32, u32) = (320, 240);

    /// A white ball in a little dust, no light but what a test gives it.
    fn white_ball() -> FractalConfig {
        let mut c = crate::renderer::solid_surface::tests::ball_in_dust();
        c.palette.stops.iter_mut().for_each(|s| s.color = [1.0; 3]);
        c.solid_shading.lights.iter_mut().for_each(|l| l.enabled = false);
        (c.solid_shading.ambient, c.solid_shading.diffuse, c.solid_shading.specular, c.solid_shading.ssao_strength) = (0.0, 1.0, 0.0, 0.0);
        c.flame_path.samples = 64;
        c
    }

    /// The picture before its tone map, and the ball's pixels in it.
    fn render(gpu: &(wgpu::Device, wgpu::Queue), c: &FractalConfig, tier: RenderTier) -> RawImage {
        let c = FractalConfig { flame_tier: tier, ..c.clone() };
        let job = crate::renderer::RenderJob::new(&c, SIZE.0, SIZE.1).with_iterations(60_000_000).with_raw(true);
        let out = pollster::block_on(crate::renderer::render(&gpu.0, &gpu.1, job, &mut crate::renderer::NoProgress)).expect("a render");
        if let Ok(dir) = std::env::var("FLAME_PATH_OUT") {
            let name = format!("{dir}/{}-{tier:?}.png", c.flame_path.bounces);
            image::RgbaImage::from_raw(SIZE.0, SIZE.1, out.rgba_data).unwrap().save(name).unwrap();
        }
        out.raw.expect("the floats")
    }

    /// The mean brightness of the ball's pixels `keep` takes, by how far
    /// right and down they are in radii (to 0.9 of one).
    fn mean(raw: &RawImage, zoom: f32, keep: impl Fn(f32, f32) -> bool) -> f32 {
        let radius = SIZE.1 as f32 * 0.25 * zoom;
        let (mut sum, mut n) = (0.0, 0.0);
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                let (u, v) = ((x as f32 + 0.5 - SIZE.0 as f32 * 0.5) / radius, (y as f32 + 0.5 - SIZE.1 as f32 * 0.5) / radius);
                if u.hypot(v) < 0.9 && keep(u, v) {
                    sum += raw.pixel(x, y)[..3].iter().sum::<f32>() / 3.0;
                    n += 1.0;
                }
            }
        }
        sum / n
    }

    /// **A white ball under an even white sky is the sky's colour**: no
    /// light is lost or made between the surface, the grid and its bounces.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_white_ball_under_a_white_sky_is_the_sky() {
        let gpu = pollster::block_on(crate::probe::run::open_device("flame path")).expect("a GPU");
        let mut c = white_ball();
        c.solid_shading.ambient = 1.0;
        c.flame_path.bounces = 16;
        let got = mean(&render(&gpu, &c, RenderTier::PathTraced), c.zoom, |_, _| true);
        println!("  {got:.4} of the sky's 1");
        assert!((got - 1.0).abs() < 0.04, "{got}");
    }

    /// **A sky shows as the colours it was picked as**, over a background of
    /// another, whichever tone map shows the flame.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_sky_is_its_colour() {
        use crate::scene::tonemap::ToneMapMode;
        let gpu = pollster::block_on(crate::probe::run::open_device("flame path")).expect("a GPU");
        let mut c = white_ball();
        (c.flame_tier, c.flame_path.samples) = (RenderTier::PathTraced, 8);
        (c.flame_path.sky_gradient, c.flame_path.zenith, c.background_color) = (true, [0.3, 0.4, 0.5], [0.0, 0.0, 0.0]);
        let mut first = None;
        for (mode, exposure, gamma, brightness) in [(ToneMapMode::Linear, 2.0, 1.0, 1.0), (ToneMapMode::Logarithmic, 0.6, 2.2, 4.0), (ToneMapMode::Logarithmic, 0.25, 0.5, 0.5)] {
            (c.tonemap_mode, c.exposure, c.gamma, c.brightness) = (mode, exposure, gamma, brightness);
            let job = crate::renderer::RenderJob::new(&c, SIZE.0, SIZE.1).with_iterations(60_000_000);
            let out = pollster::block_on(crate::renderer::render(&gpu.0, &gpu.1, job, &mut crate::renderer::NoProgress)).expect("a render");
            // A corner, clear of the ball's thick dust.
            let mut mean = [0.0f32; 3];
            for (y, x) in (0..24).flat_map(|y| (0..24).map(move |x| (y, x))) {
                let at = ((y * SIZE.0 + x) * 4) as usize;
                (0..3).for_each(|k| mean[k] += f32::from(out.rgba_data[at + k]) / 255.0 / 576.0);
            }
            println!("  {mode:?} at {exposure}, {gamma}, {brightness}: {mean:.3?}");
            let first = *first.get_or_insert(mean);
            assert!(mean[2] > 0.2 && mean.iter().zip(first).all(|(a, b)| (a - b).abs() < 0.03), "{mode:?}: {mean:?}, {first:?}");
        }
    }

    /// **A solid hides the sky, however few of the samples are its own**: a
    /// white ball beside a small one with ten times the samples, under red.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_thin_solid_hides_the_sky() {
        let gpu = pollster::block_on(crate::probe::run::open_device("flame path")).expect("a GPU");
        let mut c = white_ball();
        let mut small = c.flame.transforms[0].clone();
        small.weight = 10.0 * c.flame.transforms[0].weight;
        small.set_variation("solid_sphere", 0.1);
        c.flame.transforms.push(small);
        (c.flame_path.sky_gradient, c.flame_path.zenith, c.background_color) = (true, [0.8, 0.0, 0.0], [0.8, 0.0, 0.0]);
        // Its own colour, in next to no light.
        c.solid_shading.shading_strength = 0.02;
        (c.flame_tier, c.flame_path.samples) = (RenderTier::PathTraced, 8);
        let job = crate::renderer::RenderJob::new(&c, SIZE.0, SIZE.1).with_iterations(60_000_000);
        let out = pollster::block_on(crate::renderer::render(&gpu.0, &gpu.1, job, &mut crate::renderer::NoProgress)).expect("a render");
        // Half way out on the big ball, left of the small one.
        let across = (0.5 * SIZE.0.min(SIZE.1) as f32 * 0.25 * c.zoom) as u32;
        let mut mean = [0.0f32; 3];
        for (y, x) in (0..9).flat_map(|y| (0..9).map(move |x| (y, x))) {
            let at = (((SIZE.1 / 2 + y - 4) * SIZE.0 + SIZE.0 / 2 - across + x - 4) * 4) as usize;
            (0..3).for_each(|k| mean[k] += f32::from(out.rgba_data[at + k]) / 255.0 / 81.0);
        }
        println!("  {mean:.3?}");
        assert!(mean[0] > 0.2 && mean[1] > 0.9 * mean[0], "the sky shows through: {mean:?}");
    }

    /// **The tracer and the lit tier agree on a sunlit ball**, lit from its
    /// left, and none of the light passes through it to the right.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_sunlit_ball_is_the_lit_tiers() {
        let gpu = pollster::block_on(crate::probe::run::open_device("flame path")).expect("a GPU");
        let mut c = white_ball();
        let sun = &mut c.solid_shading.lights[0];
        (sun.enabled, sun.azimuth, sun.elevation, sun.intensity) = (true, -90.0, 0.0, 1.0);
        c.flame_path.bounces = 0;
        let (lit, traced) = (render(&gpu, &c, RenderTier::Lit), render(&gpu, &c, RenderTier::PathTraced));
        for (name, from, to) in [("left", -0.9, -0.5), ("middle", -0.5, -0.2)] {
            let [a, b] = [&lit, &traced].map(|r| mean(r, c.zoom, |u, _| u > from && u < to));
            println!("  {name}: lit {a:.4}, traced {b:.4}");
            assert!((a - b).abs() < 0.04, "{name}: lit {a}, traced {b}");
        }
        let dark = mean(&traced, c.zoom, |u, _| u > 0.15);
        println!("  behind: {dark:.4}");
        assert!(dark < 0.02, "{dark} of the light came through");
    }
}
