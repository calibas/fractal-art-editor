//! Finding a solid flame's surface by mass (shaders/solid_surface.wgsl;
//! docs/projects/flame-solids.md): the pass that turns an epoch's counts
//! into each pixel's, and each shadow map texel's, surface for the next.

use wgpu::util::DeviceExt;
use wgpu::*;

use crate::gpu::buffers::FlameBuffers;

/// `SurfaceParams` in solid_surface.wgsl.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct SurfaceParams {
    cells: u32,
    depth_offset: u32,
    aux_offset: u32,
    slices: u32,
    amount: f32,
    perspective: f32,
    min_width: f32,
    history: f32,
    strength: f32,
    thickness: f32,
    row: u32,
    tile_offset: u32,
    tile_shift: u32,
    next_offset: u32,
    next_shift: u32,
    width: u32,
    height: u32,
    tile_amount: f32,
    pixel: f32,
    seen_offset: u32,
}

/// Cells a dispatch row holds: 256 to a workgroup, and a texture's worth
/// of rows is far under the 65,535 workgroups a dimension may have.
const ROW: u32 = 256 * 1024;

/// Where a set of cells lives: the pixels', then each casting light's map's.
#[derive(Copy, Clone)]
pub struct SurfaceCells<'a> {
    pub buffer: &'a Buffer,
    /// How much of each pixel's history stands (`accum_depth`); anything,
    /// where there is none.
    pub standing: &'a Buffer,
    /// The grid of pixel cells, and its cells to a unit of the world.
    pub grid: (u32, u32),
    pub scale: f64,
    /// Word offsets: the pixels' surfaces, the maps', and the ranges and
    /// counts of both, the pixels' first. The maps' surfaces are listed by
    /// `maps`, one to a casting light.
    pub depth_offset: u32,
    pub aux_offset: u32,
    /// Where the pixels' tiles are, if they have any.
    pub tile_offset: Option<u32>,
    pub maps: [Option<u32>; 4],
}

/// What the surface is found from, of the view and the look.
#[derive(Copy, Clone, Debug)]
pub struct SurfaceView {
    pub perspective: f32,
    pub strength: f32,
    pub thickness: f32,
    /// The mass that makes a surface: the share of the flame's samples on
    /// a unit square of the world (`FractalConfig::surface_density`).
    pub density: f32,
    /// The shadow maps' half side, in the world.
    pub shadow_radius: f32,
}

pub struct SurfacePass {
    pipeline: ComputePipeline,
    /// The tiles' surfaces, their slopes, the next, smaller ones, what each
    /// pixel has seen of them, and the mending of tiles that lost theirs.
    tiles: [ComputePipeline; 5],
    /// A pixel that lost its surface takes that of one beside it.
    heal: ComputePipeline,
    layout: BindGroupLayout,
    /// The pixels', then each casting light's, then two for making tiles
    /// smaller.
    params: [Buffer; 7],
    /// Samples counted since the surface was last found, and before then.
    epoch: u64,
    before: u64,
    /// Times the surface was found since the restart.
    found: u32,
    /// This epoch counts one iteration in `2^share`, and the samples it
    /// has counted.
    share: u32,
    counted: u64,
    /// The tiles this epoch counts in, 2^shift pixels a side (0: none),
    /// their share, and the samples counted by it.
    tile_shift: u32,
    tile_share: u32,
    tile_counted: u64,
    /// Whether they were made smaller for this epoch.
    split: bool,
}

/// The samples a cell is to be due, of the amount that makes a surface, in
/// an epoch that counts only a share of them: the count's error is then a
/// sixth of the amount. Counting is over half a solid's cost, and the
/// surface needs no more of it than this.
const ENOUGH: f64 = 32.0;

/// The samples of the amount a tile is due to be worth asking, and those a
/// pixel is due to need none.
const TILE_ENOUGH: f64 = 12.0;
const PIXEL_ENOUGH: f64 = 20.0;

/// The largest tiles, which an accumulation begins with: log2 of 16 pixels.
const LARGEST: u32 = 4;

/// Times a range is closed at every dispatch before epochs double: each
/// close is to a third or so, and a scene's depth to a shell is a factor of
/// a few hundred.
const EVERY_DISPATCH: u32 = 8;

impl SurfacePass {
    pub fn new(device: &Device) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Solid Surface Shader"),
            source: ShaderSource::Wgsl(include_str!("../../shaders/solid_surface.wgsl").into()),
        });
        let storage = |binding| BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::COMPUTE,
            ty: BindingType::Buffer { ty: BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Solid Surface Layout"),
            entries: &[
                storage(0),
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::COMPUTE,
                    ty: BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                storage(2),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("Solid Surface Pipeline Layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry| {
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some("Solid Surface Pipeline"),
                layout: Some(&pipeline_layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let tiles = ["tile_main", "slope_main", "split_main", "seen_main", "mend_main"].map(pipeline);
        let heal = pipeline("heal_main");
        let pipeline = pipeline("surface_main");
        let params = std::array::from_fn(|_| {
            device.create_buffer_init(&util::BufferInitDescriptor {
                label: Some("Solid Surface Params"),
                contents: bytemuck::bytes_of(&<SurfaceParams as bytemuck::Zeroable>::zeroed()),
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            })
        });
        Self { pipeline, tiles, heal, layout, params, epoch: 0, before: 0, found: 0, share: 0, counted: 0, tile_shift: LARGEST, tile_share: 0, tile_counted: 0, split: false }
    }

    /// Free the GPU resources now (dropping frees nothing on WebGPU).
    pub fn destroy(&self) {
        for b in &self.params {
            b.destroy();
        }
    }

    /// The counts were cleared: the next sample is the first.
    pub fn restart(&mut self) {
        self.epoch = 0;
        self.before = 0;
        self.found = 0;
        self.share = 0;
        self.counted = 0;
        self.tile_shift = LARGEST;
        self.tile_share = 0;
        self.tile_counted = 0;
        self.split = false;
    }

    /// Samples plotted under this epoch's share.
    pub fn counted(&mut self, samples: u64) {
        self.epoch += samples;
        self.counted += samples >> self.share;
        self.tile_counted += samples >> self.tile_share;
    }

    /// One iteration in 2 to this is counted this epoch.
    pub fn share(&self) -> u32 {
        self.share
    }

    /// The tiles this epoch counts in, for the flame's shader: 2^this many
    /// pixels a side in its low three bits (0: none), and their share.
    pub fn tiles(&self) -> u32 {
        self.tile_shift | self.tile_share << 3
    }

    /// Whether this epoch's tiles are smaller than the last one's.
    pub fn tiles_are_new(&self) -> bool {
        self.split
    }

    /// Whether a cell due `due` in an epoch needs tiles.
    pub fn wants_tiles(due: f64) -> bool {
        due < PIXEL_ENOUGH
    }

    /// Pixels to the side of a cell whose largest tiles are due enough, a
    /// pixel being due `due`.
    pub fn cell_for_tiles(due: f64) -> u32 {
        (TILE_ENOUGH / (due.max(1e-12) * (1u64 << (2 * LARGEST)) as f64)).sqrt().ceil() as u32
    }

    /// The tiles for an epoch in which a pixel is due `due`, none larger
    /// than `now`: the smallest whose surface is found from enough, or none
    /// where a pixel's own is.
    fn tiles_for(due: f64, now: u32) -> u32 {
        if !Self::wants_tiles(due) {
            return 0;
        }
        (2..=now).find(|&s| due * (1u64 << (2 * s)) as f64 >= TILE_ENOUGH).unwrap_or(now)
    }

    /// The share of an epoch in which all the samples would make a cell
    /// due `due` of its surface's amount.
    fn share_for(due: f64) -> u32 {
        (1..=3).rev().find(|&s| due >= ENOUGH * (1u32 << s) as f64).unwrap_or(0)
    }

    /// Whether the epoch is over: at once for the first few, which close
    /// the ranges, then half as long as all before it, so the error of
    /// a surface falls as the picture's does, and finding it costs less and
    /// less of the render.
    ///
    /// `rate`: the amounts a pixel is due a sample. Where tiles find the
    /// surface, no epoch but the first (which only finds each its first
    /// range) is too short for theirs; and one in which they are new ends
    /// once it is long enough, as those at an edge look in the wrong place.
    pub fn due(&self, rate: f64) -> bool {
        let tile = self.tile_counted as f64 * rate * (1u64 << (2 * self.tile_shift)) as f64;
        let enough = self.found == 0 || self.tile_shift == 0 || tile >= TILE_ENOUGH * 0.5;
        self.epoch > 0 && ((self.found < EVERY_DISPATCH && enough) || (self.split && tile >= TILE_ENOUGH) || self.epoch >= (self.before / 2).max(1) && enough || self.epoch >= self.before.max(1) * 4)
    }

    /// Find every surface from the epoch's counts, and start another.
    /// `standing` is the samples the accumulator holds.
    pub fn run(&mut self, device: &Device, queue: &Queue, encoder: &mut CommandEncoder, at: SurfaceCells, view: SurfaceView, standing: u64) {
        let samples = std::mem::take(&mut self.counted);
        let tile_samples = std::mem::take(&mut self.tile_counted);
        let last = std::mem::take(&mut self.epoch);
        self.before += last;
        self.found += 1;
        let pixels = at.grid.0 * at.grid.1;
        let texels = FlameBuffers::SHADOW_MAP_RES * FlameBuffers::SHADOW_MAP_RES;
        let stride = FlameBuffers::SURFACE_SLICES + 2;
        // A map's texels to a unit of the world: its side is two radii.
        let texel_scale = FlameBuffers::SHADOW_MAP_RES as f64 / (2.0 * view.shadow_radius.max(1e-6) as f64);
        let amount = |scale: f64| (view.density as f64 * samples as f64 / (scale * scale)) as f32;
        // The next epoch is half as long as all before it (`due`).
        let finest = if at.maps.iter().any(|m| m.is_some()) { at.scale.max(texel_scale) } else { at.scale };
        self.share = Self::share_for(view.density as f64 * (self.before / 2) as f64 / (finest * finest));
        let shift = if at.tile_offset.is_some() { self.tile_shift } else { 0 };
        let next = last.max(self.before / 2);
        let due = view.density as f64 * next as f64 / (at.scale * at.scale);
        self.tile_shift = if shift == 0 { 0 } else { Self::tiles_for(due, shift) };
        self.split = self.tile_shift != 0 && self.tile_shift != shift;
        self.tile_share = Self::share_for(due * (1u64 << (2 * self.tile_shift)) as f64);
        // Those of 4 and of 16 pixels have one place, those of 8 another.
        let tiles_at = |shift: u32| {
            let of_four = FlameBuffers::tile_grid(at.grid.0, at.grid.1, 2);
            at.tile_offset.unwrap_or(0) + if shift == 3 { of_four.0 * of_four.1 * FlameBuffers::TILE_WORDS } else { 0 }
        };
        let maps = at.maps.iter().flatten().map(|&o| Some(o));
        for (i, map) in std::iter::once(None).chain(maps).enumerate() {
            let pixel = map.is_none();
            let cells = if pixel { pixels } else { texels };
            let params = SurfaceParams {
                cells,
                depth_offset: map.unwrap_or(at.depth_offset),
                aux_offset: at.aux_offset + if pixel { 0 } else { (pixels + (i as u32 - 1) * texels) * stride },
                slices: FlameBuffers::SURFACE_SLICES,
                amount: amount(if pixel { at.scale } else { texel_scale }),
                perspective: if pixel { view.perspective } else { 0.0 },
                min_width: if pixel { view.thickness * 0.1 } else { (0.5 / texel_scale) as f32 },
                history: if pixel { standing as f32 } else { 0.0 },
                strength: view.strength,
                thickness: view.thickness,
                row: ROW,
                tile_offset: tiles_at(shift),
                tile_shift: if pixel { shift } else { 0 },
                next_offset: tiles_at(3),
                next_shift: 3,
                width: at.grid.0,
                height: at.grid.1,
                tile_amount: (view.density as f64 * tile_samples as f64 * (1u64 << (2 * shift)) as f64 / (at.scale * at.scale)) as f32,
                pixel: (1.0 / at.scale) as f32,
                seen_offset: if pixel && at.tile_offset.is_some() { at.aux_offset - 2 * pixels } else { 0 },
            };
            let group = |params: &SurfaceParams, i: usize| {
                queue.write_buffer(&self.params[i], 0, bytemuck::bytes_of(params));
                device.create_bind_group(&BindGroupDescriptor {
                    label: Some("Solid Surface Bind Group"),
                    layout: &self.layout,
                    entries: &[
                        BindGroupEntry { binding: 0, resource: at.buffer.as_entire_binding() },
                        BindGroupEntry { binding: 1, resource: self.params[i].as_entire_binding() },
                        BindGroupEntry { binding: 2, resource: at.standing.as_entire_binding() },
                    ],
                })
            };
            let over_tiles = |encoder: &mut CommandEncoder, pipeline: &ComputePipeline, group: &BindGroup, shift: u32| {
                let (w, h) = FlameBuffers::tile_grid(at.grid.0, at.grid.1, shift);
                let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Solid Tiles Pass"), timestamp_writes: None });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
            };
            // Smaller tiles for the next epoch, by way of those of 8 pixels
            // from 16 to 4 (which begin where these end).
            let splits = |encoder: &mut CommandEncoder| {
                let mut from = shift;
                while pixel && self.tile_shift != 0 && from > self.tile_shift {
                    let to = SurfaceParams { tile_offset: tiles_at(from), tile_shift: from, next_offset: tiles_at(from - 1), next_shift: from - 1, ..params };
                    over_tiles(encoder, &self.tiles[2], &group(&to, 5 + (LARGEST - from) as usize), from - 1);
                    from -= 1;
                }
            };
            let bound = group(&params, i);
            if pixel && shift != 0 {
                over_tiles(encoder, &self.tiles[0], &bound, shift);
                over_tiles(encoder, &self.tiles[1], &bound, shift);
                over_tiles(encoder, &self.tiles[4], &bound, shift);
            }
            {
                let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Solid Surface Pass"), timestamp_writes: None });
                pass.set_bind_group(0, &bound, &[]);
                let mut over_cells = |pipeline: &ComputePipeline| {
                    pass.set_pipeline(pipeline);
                    pass.dispatch_workgroups((cells.min(ROW)).div_ceil(256), cells.div_ceil(ROW), 1);
                };
                // Apart: each pixel reads what those about it have seen.
                if pixel && shift != 0 {
                    over_cells(&self.tiles[3]);
                }
                over_cells(&self.pipeline);
                if params.seen_offset != 0 {
                    over_cells(&self.heal);
                }
            }
            splits(encoder);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// All are counted until an epoch has evidence to spare, and an eighth
    /// at the least.
    #[test]
    fn only_spare_evidence_goes_uncounted() {
        let share = |due| SurfacePass::share_for(due);
        assert_eq!([share(0.0), share(63.0), share(64.0), share(130.0), share(1e6)], [0, 0, 1, 2, 3]);
    }

    /// The tiles are the smallest with enough samples, never grow, and end
    /// once a pixel has its own.
    #[test]
    fn tiles_shrink_as_samples_gather() {
        let tiles = |due, now| SurfacePass::tiles_for(due, now);
        assert_eq!([tiles(0.001, 4), tiles(0.05, 4), tiles(0.2, 4), tiles(1.0, 4), tiles(50.0, 4)], [4, 4, 3, 2, 0]);
        assert_eq!(tiles(0.05, 3), 3);
    }

    /// A lit ball in a thin cloud of strays, 1 sample in 100.
    pub(crate) fn ball_in_dust() -> crate::config::FractalConfig {
        use crate::scene::transforms::{RenderMode, Transform};
        let mut cfg = crate::config::FractalConfig::default();
        cfg.render_mode = RenderMode::ThreeD;
        cfg.zoom = 1.2;
        cfg.solid_strength = 1.0;
        cfg.solid_shading.shading_strength = 1.0;
        cfg.solid_shading.shadow_strength = 1.0;
        cfg.flame.transforms = [(1.0f32, 0.1f32, 1.0f32), (3.0, 1.0, 0.01)]
            .into_iter()
            .map(|(amount, thickness, weight)| {
                let mut t = Transform::default();
                t.weight = weight;
                t.variations.clear();
                t.variation_order.clear();
                t.set_variation("solid_sphere", amount);
                t.variation_params.insert("solid_sphere.thickness".into(), thickness);
                t
            })
            .collect();
        cfg
    }

    /// **A drag let go settles.** A drag's frames are each cleared, and their
    /// surface the nearest sample, there being too few for another; once it
    /// ends, the surface by mass takes over, and the picture must come to
    /// a render's that was never dragged. `DRAG_CONFIG` and `DRAG_OUT` replay
    /// a file, and write its frames.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_solid_settles_after_a_drag() {
        let written = std::env::var("DRAG_OUT").ok();
        let cfg = match std::env::var("DRAG_CONFIG") {
            Ok(path) => crate::config::FractalConfig::from_json(&std::fs::read_to_string(path).expect("the file")).expect("a config"),
            Err(_) => ball_in_dust(),
        };
        let (w, h) = if written.is_some() { (960, 540) } else { (240, 180) };
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("solid drag")).expect("a GPU");
        let start = || {
            let mut r = crate::renderer::FlameRenderer::with_palette_size(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, w, h, &cfg.flame, cfg.palette_size);
            let mut enc = device.create_command_encoder(&Default::default());
            r.load_config(&device, &mut enc, &queue, &cfg, &cfg.palette, 256, 20);
            queue.submit(Some(enc.finish()));
            r
        };
        // The app's frame: a dispatch of about a sample a pixel, folded.
        let frame = |r: &mut crate::renderer::FlameRenderer, yaw: f32| {
            let mut enc = device.create_command_encoder(&Default::default());
            let c = &cfg;
            let n = r.compute_pass(&mut enc, &queue, &device, 32, 256, 20, c.zoom, c.pan_x as f32, c.pan_y as f32, c.rotation, c.camera_rotation_x, yaw, c.camera_bank, c.camera_x, c.camera_y, c.camera_z, c.speed_factor, true, false);
            r.accumulate_pass(&mut enc, &queue, &device, n);
            r.update_density_stats(&device, &queue, &mut enc);
            // Every frame: the light is blended over the frames.
            r.run_shade_pass(&device, &queue, &mut enc, c.zoom, c.rotation, c.pan_x as f32, c.pan_y as f32, c.camera_rotation_x, yaw, c.camera_bank, c.camera_x, c.camera_y, c.camera_z);
            queue.submit(Some(enc.finish()));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        };
        let shot = |r: &mut crate::renderer::FlameRenderer, name: &str| -> Vec<u8> {
            let c = &cfg;
            let kept = r.read_density_blocking(&device, &queue);
            println!("  {name}: {:.4} of the samples kept, {:.4} tone mapped", kept.iter().sum::<f64>(), r.kept_fraction());
            let mut enc = device.create_command_encoder(&Default::default());
            r.update_tonemap(&queue, c.tonemap_mode, c.highlight_mode, c.use_curve, c.exposure, c.gamma, c.gamma_threshold, c.brightness, c.vibrancy, c.white_level, c.saturation, c.hue_shift, c.alpha_blend_low, c.alpha_blend_high, w, h, r.total_iterations(), c.max_iterations, c.zoom, 256, 1, false, c.effective_levels_enabled(), c.levels_low, c.levels_high, c.levels_gamma);
            let shaded = r.run_shade_pass(&device, &queue, &mut enc, c.zoom, c.rotation, c.pan_x as f32, c.pan_y as f32, c.camera_rotation_x, c.camera_rotation_y, c.camera_bank, c.camera_x, c.camera_y, c.camera_z);
            assert!(shaded, "{name} was not lit");
            crate::renderer::tail::Tail::new(c, 0.0).tone_map(r, &device, &queue, &mut enc, None, crate::renderer::tail::Picture::flame(shaded, false));
            queue.submit(Some(enc.finish()));
            let (_, _, rgba) = pollster::block_on(r.read_fractal_pixels(&device, &queue, false, c.background_color)).expect("the pixels");
            if let Some(dir) = &written {
                image::RgbaImage::from_raw(w, h, rgba.clone()).unwrap().save(format!("{dir}/{name}.png")).unwrap();
            }
            rgba
        };
        let yaw = cfg.camera_rotation_y;
        let mut r = start();
        for _ in 0..40 {
            frame(&mut r, yaw - 0.4);
        }
        shot(&mut r, "0-before");
        r.set_overwrite_mode(true);
        for k in 0..=20 {
            frame(&mut r, yaw - 0.4 + 0.02 * k as f32);
        }
        shot(&mut r, "1-last-dragged");
        r.set_overwrite_mode(false);
        r.reset_iteration_counter_keep_buffer();
        let mut settled = Vec::new();
        let mut early = 0.0f64;
        let mut done = 0;
        for after in [1, 4, 16, 64, 600] {
            while done < after {
                frame(&mut r, yaw);
                done += 1;
            }
            settled = shot(&mut r, &format!("2-after-{after:03}"));
            if after == 64 {
                early = r.kept_fraction() as f64;
            }
        }
        let mut fresh = start();
        for _ in 0..600 {
            frame(&mut fresh, yaw);
        }
        let fresh = shot(&mut fresh, "3-never-dragged");
        // The brightness was hundreds of frames behind once. (A replay's
        // larger picture is still finding its surface 64 frames on.)
        let late = r.kept_fraction() as f64;
        assert!(written.is_some() || (early / late - 1.0).abs() < 0.2, "64 frames on, tone mapped by {early:.4} for {late:.4}");
        // In blocks: the dust's own noise aside.
        let blocks = |rgba: &[u8]| -> Vec<f64> {
            let (cols, rows) = (w as usize / 8, h as usize / 8);
            let mut sums = vec![0.0; cols * rows];
            for (i, p) in rgba.chunks_exact(4).enumerate() {
                let (x, y) = (i % w as usize / 8, i / w as usize / 8);
                if x < cols && y < rows {
                    sums[y * cols + x] += p[..3].iter().map(|&v| v as f64).sum::<f64>() / 192.0;
                }
            }
            sums
        };
        let (settled, fresh) = (blocks(&settled), blocks(&fresh));
        let mean = settled.iter().zip(&fresh).map(|(a, b)| (a - b).abs()).sum::<f64>() / fresh.len() as f64;
        println!("  dragged and not: {mean:.2} apart on average");
        assert!(mean < 1.5);
    }

    /// **A ball has no outline.** Under even light it is one brightness, to
    /// its edge: a pixel whose surface slopes steeply hid part of itself (a
    /// dark rim), then kept all of it (a light one). And a pixel at the edge,
    /// part ball and part floor, is no darker than either, and is
    /// ball for the share the ball covers, as four times the size shows it:
    /// it was nearly all floor however much was ball, a hard step.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_ball_has_no_outline() {
        use crate::scene::transforms::Transform;
        const W: u32 = 480;
        const H: u32 = 270;
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("solid outline")).expect("a GPU");
        let mut cfg = ball_in_dust();
        cfg.zoom = 0.7;
        cfg.camera_rotation_x = 0.9;
        cfg.perspective_strength = 0.1;
        cfg.solid_shading.ambient = 0.4;
        cfg.solid_shading.lights.iter_mut().for_each(|l| l.enabled = false);
        cfg.flame.transforms[1] = Transform::default();
        for (t, vars) in cfg.flame.transforms.iter_mut().zip([&[("solid_sphere", 1.0f32)][..], &[("square", 6.0), ("flatten", 1.0)][..]]) {
            t.variations.clear();
            t.variation_order.clear();
            t.color_speed = 0.0;
            for &(name, amount) in vars {
                t.set_variation(name, amount);
            }
        }
        let ball = &mut cfg.flame.transforms[0];
        ball.variation_params.insert("solid_sphere.cz".into(), 1.0);
        // A thin ball on a floor as bright, then a full one, which is dimmer.
        let mut render = |thickness: f32, floor: f32, scale: u32| {
            cfg.flame.transforms[0].variation_params.insert("solid_sphere.thickness".into(), thickness);
            cfg.flame.transforms[1].weight = floor;
            let job = crate::renderer::RenderJob::new(&cfg, W * scale, H * scale).with_iterations(150_000_000 * scale as u64);
            pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("a render").rgba_data
        };
        let (rgba, dim) = (render(0.02, 2.0, 1), render(1.0, 2.0, 1));
        let large = render(1.0, 2.0, 4);
        if let Ok(path) = std::env::var("OUTLINE_OUT") {
            image::RgbaImage::from_raw(W, H, rgba.clone()).unwrap().save(path).unwrap();
        }
        // The pixels so far inside the ball's edge, over the floor.
        let (cx, cy, radius) = (239.5f64, 94.5f64, 51.0f64);
        let ring = |rgba: &[u8], from: f64, to: f64| -> Vec<f64> {
            rgba.chunks_exact(4)
                .enumerate()
                .filter(|(i, _)| {
                    let (x, y) = ((i % W as usize) as f64 - cx, (i / W as usize) as f64 - cy);
                    let inside = radius - x.hypot(y);
                    y > 0.0 && inside >= from && inside < to
                })
                .map(|(_, p)| p[..3].iter().map(|&v| v as f64).sum::<f64>() / 3.0)
                .collect()
        };
        let mean = |v: Vec<f64>| v.iter().sum::<f64>() / v.len() as f64;
        let (within, rim, floor) = (mean(ring(&rgba, 15.0, 25.0)), mean(ring(&rgba, 1.5, 4.0)), mean(ring(&rgba, -6.0, -3.0)));
        let edge = ring(&rgba, -1.0, 1.0);
        let dark = edge.iter().filter(|&&v| v < 0.85 * within.min(floor)).count();
        println!("  the ball {within:.1}, its rim {rim:.1}, the floor {floor:.1}; {dark} dark of {} at the edge", edge.len());
        // The light of sixteen pixels to one, as a screen adds it.
        let small: Vec<u8> = (0..4 * W * H)
            .map(|i| {
                let (x, y, c) = (i / 4 % W, i / 4 / W, i % 4);
                let light = |k: u32| (large[(4 * ((y * 4 + k / 4) * W * 4 + x * 4 + k % 4) + c) as usize] as f64 / 255.0).powf(2.2);
                (((0..16).map(light).sum::<f64>() / 16.0).powf(1.0 / 2.2) * 255.0).round() as u8
            })
            .collect();
        let (ball, floor) = (mean(ring(&small, 1.5, 4.0)), mean(ring(&small, -6.0, -3.0)));
        let (here, there) = (ring(&dim, -1.5, 1.5), ring(&small, -1.5, 1.5));
        let off = here.iter().zip(&there).map(|(a, b)| ((a - b) / (ball - floor)).powi(2)).sum::<f64>() / here.len() as f64;
        println!("  against a floor of {floor:.1}, the ball {ball:.1}: its share of an edge pixel is {:.3} off", off.sqrt());
        assert!(within > 20.0 && within < 235.0, "nothing to judge by: {within}");
        assert!((rim / within - 1.0).abs() < 0.08);
        assert!(dark * 50 <= edge.len());
        assert!(off.sqrt() < 0.18);
    }

    /// **A thin sheet hides what is behind it.** This ball is due a fifth of
    /// a sample a pixel of the amount that makes a surface, over a brighter
    /// floor. Each pixel by its own samples, it was glass: the floor showed
    /// through wherever a sample of the floor's came before one of the
    /// ball's. And its outline is no wider for what the tiles say.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_thin_sheet_hides_what_is_behind() {
        use crate::scene::transforms::Transform;
        const W: u32 = 960;
        const H: u32 = 960;
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("thin solid")).expect("a GPU");
        let mut cfg = ball_in_dust();
        cfg.zoom = 1.5;
        cfg.camera_rotation_x = 0.0;
        cfg.camera_rotation_y = 0.0;
        cfg.perspective_strength = 0.0;
        cfg.solid_shading.ambient = 1.0;
        cfg.solid_shading.lights.iter_mut().for_each(|l| l.enabled = false);
        cfg.flame.transforms[1] = Transform::default();
        for (t, (vars, colour, weight)) in cfg.flame.transforms.iter_mut().zip([(&[("solid_sphere", 1.0f32)][..], 0.0, 0.15), (&[("square", 6.0), ("flatten", 1.0)][..], 1.0, 0.85)]) {
            t.variations.clear();
            t.variation_order.clear();
            t.weight = weight;
            t.color = colour;
            t.color_speed = -1.0;
            for &(name, amount) in vars {
                t.set_variation(name, amount);
            }
        }
        for (name, v) in [("cz", 2.0), ("thickness", 0.01)] {
            cfg.flame.transforms[0].variation_params.insert(format!("solid_sphere.{name}"), v);
        }
        let red = crate::scene::palette::ColorStop { position: 0.0, color: [1.0, 0.0, 0.0] };
        cfg.palette.stops = vec![red, crate::scene::palette::ColorStop { position: 1.0, color: [0.0, 0.0, 1.0] }];
        let job = crate::renderer::RenderJob::new(&cfg, W, H).with_iterations(10_000_000);
        let rgba = pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("a render").rgba_data;
        if let Ok(path) = std::env::var("THIN_OUT") {
            image::RgbaImage::from_raw(W, H, rgba.clone()).unwrap().save(path).unwrap();
        }
        // The ball is red, the floor blue; a pixel with neither says nothing.
        let radius = 0.25 * H as f64 * 1.5;
        let blue = |from: f64, to: f64| -> f64 {
            let (mut floor, mut all) = (0.0, 0.0);
            for (i, p) in rgba.chunks_exact(4).enumerate() {
                let (x, y) = ((i % W as usize) as f64 + 0.5 - W as f64 / 2.0, (i / W as usize) as f64 + 0.5 - H as f64 / 2.0);
                let r = x.hypot(y);
                if r >= from && r < to && p[0].max(p[2]) > 0 {
                    all += 1.0;
                    floor += (p[2] > p[0]) as u32 as f64;
                }
            }
            floor / f64::max(all, 1.0)
        };
        let (within, inside, outside) = (blue(0.0, radius - 24.0), blue(radius - 24.0, radius - 4.0), blue(radius + 4.0, radius + 24.0));
        println!("  the floor shows in {:.2}% of the ball, {:.2}% of its rim and {:.2}% of what is about it", within * 100.0, inside * 100.0, outside * 100.0);
        assert!(within < 0.01);
        assert!(outside > 0.9);
    }

    /// **A dense surface has no holes at a preview's length.** This one is
    /// blocks at many heights, each pixel with samples to spare. Tiles only
    /// know the highest block in them, and pixels that took it for theirs
    /// kept none of the samples of their own: a quarter of them were black at
    /// 12M iterations, an eighth at 25M.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_dense_surface_has_no_holes() {
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("dense solid")).expect("a GPU");
        let cfg = crate::config::FractalConfig::from_json(include_str!("../../tests/visual/configs/solid/solid-hard.fae")).expect("a config");
        let render = |millions: u64| -> Vec<u32> {
            let job = crate::renderer::RenderJob::new(&cfg, 800, 600).with_iterations(millions * 1_000_000);
            let rgba = pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("a render").rgba_data;
            rgba.chunks_exact(4).map(|p| p[..3].iter().map(|&v| v as u32).sum::<u32>() / 3).collect()
        };
        let (short, long) = (render(25), render(800));
        let solid = long.iter().filter(|&&v| v > 40).count();
        let holes = short.iter().zip(&long).filter(|(&s, &l)| l > 40 && s < 15).count();
        println!("  {holes} holes in {solid} pixels of it");
        assert!(solid > 100_000);
        assert!(holes * 50 < solid);
    }

    /// **A side the eye sees is lit.** Under strong perspective a ball off
    /// the middle shows some of the side that leans away from the picture's
    /// plane. Its normals were turned to face the plane, away from the eye,
    /// and it was drawn black.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_side_the_eye_sees_is_lit() {
        const W: u32 = 480;
        const H: u32 = 270;
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("solid off the middle")).expect("a GPU");
        let mut cfg = ball_in_dust();
        cfg.zoom = 1.0;
        cfg.camera_rotation_x = 0.0;
        cfg.camera_rotation_y = 0.0;
        cfg.perspective_strength = 0.5;
        cfg.solid_shading.ambient = 0.6;
        cfg.solid_shading.lights.iter_mut().for_each(|l| l.enabled = false);
        cfg.flame.transforms.truncate(1);
        let ball = &mut cfg.flame.transforms[0];
        ball.variations.clear();
        ball.variation_order.clear();
        ball.color_speed = 0.0;
        ball.set_variation("solid_sphere", 1.0);
        for (name, v) in [("cx", 2.0), ("cz", 0.0), ("thickness", 0.02)] {
            ball.variation_params.insert(format!("solid_sphere.{name}"), v);
        }
        let mut render = |lit: f32| -> Vec<u8> {
            cfg.solid_shading.shading_strength = lit;
            let job = crate::renderer::RenderJob::new(&cfg, W, H).with_iterations(100_000_000);
            let rgba = pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("a render").rgba_data;
            rgba.chunks_exact(4).map(|p| p[..3].iter().copied().max().unwrap()).collect()
        };
        let (plain, lit) = (render(0.0), render(1.0));
        let on: Vec<u8> = plain.iter().zip(&lit).filter(|(p, _)| **p > 40).map(|(_, l)| *l).collect();
        let mut sorted = on.clone();
        sorted.sort_unstable();
        let middle = sorted[on.len() / 2];
        let dark = on.iter().filter(|&&l| (l as f64) < 0.3 * middle as f64).count();
        println!("  {} pixels of ball, {middle} bright, {dark} dark", on.len());
        assert!(on.len() > 3000 && middle > 40, "nothing to judge by");
        // 34 of 23,769, and 444 with the normals turned to the plane.
        assert!(dark * 200 < on.len());
    }

    /// **A solid settles.** The nearest sample was its surface, and in time
    /// a stray claimed every pixel: this ball lost its light to its dust as
    /// the iterations went up. It is found by mass now, and twenty times the
    /// iterations give the same picture; and the exporter, which finds it
    /// apart, gives the renderer's.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_solid_settles_and_exports_alike() {
        const W: u32 = 240;
        const H: u32 = 180;
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("solid settles")).expect("a GPU");
        let cfg = ball_in_dust();
        let render = |iterations: u64| {
            let job = crate::renderer::RenderJob::new(&cfg, W, H).with_iterations(iterations);
            pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("a render").rgba_data
        };
        // The ball's middle, in blocks of 8 pixels: noise aside.
        let blocks = |rgba: &[u8]| -> Vec<f64> {
            let mut out = Vec::new();
            for by in 8..14 {
                for bx in 11..19 {
                    let mut sum = 0.0;
                    for i in 0..64 {
                        let at = 4 * ((by * 8 + i / 8) * W as usize + bx * 8 + i % 8);
                        sum += rgba[at..at + 3].iter().map(|&v| v as f64).sum::<f64>();
                    }
                    out.push(sum / 192.0);
                }
            }
            out
        };
        let far = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        let (short, long) = (blocks(&render(20_000_000)), blocks(&render(400_000_000)));
        let brightest = long.iter().fold(0.0f64, |m, v| m.max(*v));
        println!("  brightest block {brightest:.1}; 20M to 400M moves a block {:.1} at most", far(&short, &long));
        assert!(brightest > 60.0, "the ball is dark: {brightest}");
        assert!(far(&short, &long) < 5.0);

        struct Quiet;
        impl crate::export::ExportReporter for Quiet {
            fn progress(&mut self, _: f32, _: &str) {}
        }
        let mut exporter = pollster::block_on(crate::export::HighResExporter::new(&cfg, W, H, Some(1024))).expect("an exporter");
        let exported = blocks(&pollster::block_on(exporter.export(&cfg, 400_000_000, false, false, &mut Quiet)).expect("an export"));
        println!("  the export's blocks are {:.1} off the render's at most", far(&exported, &long));
        assert!(far(&exported, &long) < 3.0);
    }

    /// **A gap closes by its size, and its shadow with it.** A carpet with
    /// holes a third, a ninth and so on of its side, hung over a floor: at
    /// 0.1, those of 0.074 and less close, those of 0.22 stay, and no light
    /// falls through the closed ones. The exporter's the same.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_gap_closes_by_its_size() {
        use crate::scene::transforms::Transform;
        const N: u32 = 540;
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("solid gaps")).expect("a GPU");
        let mut cfg = ball_in_dust();
        cfg.zoom = 1.0;
        cfg.perspective_strength = 0.0;
        cfg.solid_shading.ssao_strength = 0.0;
        cfg.solid_shading.lights.iter_mut().enumerate().for_each(|(i, l)| l.enabled = i == 0);
        (cfg.solid_shading.lights[0].azimuth, cfg.solid_shading.lights[0].elevation) = (50.0, 0.0);
        let part = |weight: f32, vars: &[(&str, f32)]| {
            let mut t = Transform::default();
            t.variations.clear();
            t.variation_order.clear();
            t.color_speed = 0.0;
            t.weight = weight;
            for &(name, amount) in vars {
                t.set_variation(name, amount);
            }
            t
        };
        cfg.flame.transforms = (0..9)
            .filter(|i| *i != 4)
            .map(|i| {
                let mut t = part(0.25, &[("linear3D", 1.0 / 3.0)]);
                (t.e, t.f, t.g) = (2.0 * (i % 3) as f32 - 2.0, 2.0 * (i / 3) as f32 - 2.0, 2.0);
                t
            })
            .chain([part(2.0, &[("square", 6.0), ("flatten", 1.0)])])
            .collect();
        // The carpet and the floor each keep to themselves.
        cfg.flame.xaos = Some((0..9).map(|src| (0..9).map(|dst| f32::from((src == 8) == (dst == 8))).collect()).collect());
        let mut render = |gap: f32, exported: bool| -> Vec<f64> {
            struct Quiet;
            impl crate::export::ExportReporter for Quiet {
                fn progress(&mut self, _: f32, _: &str) {}
            }
            cfg.solid_shading.gap_size = gap;
            let rgba = if exported {
                let mut exporter = pollster::block_on(crate::export::HighResExporter::new(&cfg, N, N, Some(1024))).expect("an exporter");
                pollster::block_on(exporter.export(&cfg, 200_000_000, false, false, &mut Quiet)).expect("an export")
            } else {
                let job = crate::renderer::RenderJob::new(&cfg, N, N).with_iterations(200_000_000);
                pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("a render").rgba_data
            };
            if let Ok(dir) = std::env::var("GAPS_OUT") {
                image::RgbaImage::from_raw(N, N, rgba.clone()).unwrap().save(format!("{dir}/gap-{gap}-{exported}.png")).unwrap();
            }
            rgba.chunks_exact(4).map(|p| p[..3].iter().map(|&v| v as f64).sum::<f64>() / 3.0).collect()
        };
        // Where a hole's middle is, for holes a `1 / 3^level` of the carpet.
        let at = |level: u32, i: u32, j: u32| {
            let place = |i: u32| ((2.0 * (i as f64 + 0.5) / 3f64.powi(level as i32) - 1.0) * 135.0 + 270.0) as usize;
            place(j) * N as usize + place(i)
        };
        for exported in [false, true] {
            let (open, closed) = (render(0.0, exported), render(0.1, exported));
            // The carpet is half as bright again as the floor and more.
            let beside = open[(270 * N + 530) as usize];
            let shut = |level: u32| {
                let n = 3u32.pow(level);
                let whole = |i: u32, j: u32| (1..level).all(|l| i / 3u32.pow(l) % 3 != 1 || j / 3u32.pow(l) % 3 != 1);
                let holes: Vec<usize> = (0..n * n).map(|k| (k % n, k / n)).filter(|&(i, j)| i % 3 == 1 && j % 3 == 1 && whole(i, j)).map(|(i, j)| at(level, i, j)).collect();
                (holes.iter().filter(|&&p| open[p] < 1.4 * beside && closed[p] > 1.4 * beside).count(), holes.len())
            };
            // The floor beside the carpet: lit through a hole, and not.
            let floor = |i: usize| (i % N as usize).abs_diff(270) > 140;
            let lit = |v: &[f64], w: &[f64]| (0..v.len()).filter(|&i| floor(i) && v[i] > 1.4 * w[i]).count();
            println!("  exported {exported}: closed {:?} of the large holes, {:?} of the small; the floor lost the light of {} pixels, gained {}", shut(2), shut(3), lit(&open, &closed), lit(&closed, &open));
            assert_eq!(shut(2).0, 0, "a hole wider than the setting closed");
            assert_eq!(shut(3).0, shut(3).1, "a hole narrower than the setting stayed open");
            assert!(lit(&open, &closed) > 200 && lit(&closed, &open) < 5);
        }
    }
}
