//! The light grid: a 3D flame's samples counted in cells of the world, for
//! the path tracer (docs/archive/projects/flame-path-tracing.md). The flame's own
//! compute pass fills it (LIGHT_GRID, `light_grid_add`), samples outside
//! the picture included; [`LightGrid::pack`] makes textures of it, which
//! every ray but the camera's goes through.

use wgpu::*;

/// Cells a side, best first: what the device can hold decides.
const SIDES: [u32; 4] = [384, 256, 192, 128];

/// The samples a grid takes, some thousand a surface's cell: past them the
/// flame goes on without it, and no cell's colour outgrows its 32 bits.
const ENOUGH: u64 = 2_000_000_000;

/// Bytes of `side`'s counts: a count a cell, and a colour's sum with how
/// many made it at half the cells a side.
pub(crate) fn counts_bytes(side: u32) -> u64 {
    u64::from(side).pow(3) * 4 + u64::from(side / 2).pow(3) * 16
}

/// Cells a side on this device: 0 where it holds not even the least.
pub(crate) fn side_for(limits: &Limits) -> u32 {
    let most = limits.max_buffer_size.min(limits.max_storage_buffer_binding_size as u64);
    let fits = |n: &u32| counts_bytes(*n) <= most && *n <= limits.max_texture_dimension_3d;
    SIDES.into_iter().find(fits).unwrap_or(0)
}

/// The cells a side whose counts are `bytes`.
pub(crate) fn side_of(bytes: u64) -> u32 {
    SIDES.into_iter().find(|n| counts_bytes(*n) == bytes).unwrap_or(0)
}

/// What a live view's frame did of the path tracing.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub(crate) struct Traced {
    /// There is more to trace.
    pub working: bool,
    /// There is a new picture to show.
    pub drew: bool,
    /// The lit picture is to be drawn first, this frame.
    pub relight: bool,
}

/// Where the grid lies in the world: a cube.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(crate) struct GridFit {
    pub corner: [f32; 3],
    pub cell: f32,
    pub side: u32,
}

impl GridFit {
    /// About what is in view: `view` its centre and the picture's long
    /// side in the world, `bounds` the flame's, where they are known. A
    /// little is kept about both, since what is outside casts nothing.
    pub fn new(side: u32, view: ([f32; 3], f32), bounds: Option<([f32; 3], [f32; 3])>) -> Self {
        let (centre, long) = view;
        let half = long * 0.55;
        let mut lo = centre.map(|c| c - half);
        let mut hi = centre.map(|c| c + half);
        if let Some((from, to)) = bounds {
            for i in 0..3 {
                let spare = (to[i] - from[i]) * 0.05 + long * 0.005;
                let (a, b) = (lo[i].max(from[i] - spare), hi[i].min(to[i] + spare));
                if a < b {
                    (lo[i], hi[i]) = (a, b);
                }
            }
        }
        let width = (0..3).map(|i| hi[i] - lo[i]).fold(1.0e-6f32, f32::max);
        GridFit {
            corner: std::array::from_fn(|i| (lo[i] + hi[i] - width) * 0.5),
            cell: width / side as f32,
            side,
        }
    }

    /// `GpuParams::light_grid_at` and `light_grid_size`.
    pub fn params(fit: Option<&Self>) -> ([f32; 4], [u32; 4]) {
        fit.map_or(([0.0; 4], [0; 4]), |f| ([f.corner[0], f.corner[1], f.corner[2], 1.0 / f.cell], [f.side, 0, 0, 0]))
    }
}

/// What a ray reads of the grid.
pub(crate) struct GridTextures {
    pub cells: TextureView,
    pub blocks: TextureView,
    pub colours: TextureView,
    textures: [Texture; 3],
    side: u32,
}

impl GridTextures {
    fn new(device: &Device, side: u32) -> Self {
        let texture = |label, side: u32, format| {
            device.create_texture(&TextureDescriptor {
                label: Some(label),
                size: Extent3d { width: side, height: side, depth_or_array_layers: side },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D3,
                format,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            })
        };
        let textures = [
            texture("Light Grid Cells", side, TextureFormat::R32Float),
            texture("Light Grid Blocks", side / 8, TextureFormat::R32Float),
            texture("Light Grid Colours", side / 2, TextureFormat::Rgba8Unorm),
        ];
        let [cells, blocks, colours] = std::array::from_fn(|i| textures[i].create_view(&Default::default()));
        GridTextures { cells, blocks, colours, textures, side }
    }

    pub fn destroy(&self) {
        for t in &self.textures {
            t.destroy();
        }
    }
}

/// A renderer's grid: whether one is wanted, where it lies, what is in it.
#[derive(Default)]
pub(crate) struct LightGrid {
    pub wanted: bool,
    /// None until the next dispatch chooses it, and clears the counts.
    pub fit: Option<GridFit>,
    /// The samples dispatched into it.
    pub samples: u64,
    /// The samples the textures were made of.
    packed: u64,
    textures: Option<GridTextures>,
    pipeline: Option<ComputePipeline>,
}

impl LightGrid {
    /// Whether the next dispatch counts into it.
    pub fn counting(&self) -> bool {
        self.fit.is_some() && self.samples < ENOUGH
    }

    /// Start again: the next dispatch chooses its place, and clears it.
    pub fn restart(&mut self) {
        (self.fit, self.samples, self.packed) = (None, 0, 0);
    }

    /// Free the textures now (dropping frees nothing on WebGPU).
    pub fn destroy(&self) {
        if let Some(t) = &self.textures {
            t.destroy();
        }
    }

    /// Free the textures, to make them again when they are wanted.
    pub fn release(&mut self) {
        self.destroy();
        self.textures = None;
        self.restart();
    }

    /// The textures and their place, out of here.
    pub fn take(&mut self) -> Option<(GridTextures, GridFit)> {
        let taken = Some((self.textures.take()?, self.fit?));
        self.packed = 0;
        taken
    }

    /// The textures, once packed.
    #[cfg_attr(not(feature = "terrain"), allow(dead_code))]
    pub fn textures(&self) -> Option<&GridTextures> {
        self.textures.as_ref()
    }

    /// Make the textures of the counts so far, unless they are already.
    /// `density`: the share of the flame's samples on a unit square of the
    /// world that makes a surface (`FractalConfig::surface_density`); a
    /// sheet that holds it stops two rays in three.
    pub fn pack(&mut self, device: &Device, queue: &Queue, encoder: &mut CommandEncoder, counts: &Buffer, density: f32) -> Option<(&GridTextures, GridFit)> {
        let fit = self.fit?;
        if self.samples == 0 {
            return None;
        }
        if self.textures.as_ref().is_some_and(|t| t.side != fit.side) {
            self.textures.take().unwrap().destroy();
            self.packed = 0;
        }
        let textures = self.textures.get_or_insert_with(|| GridTextures::new(device, fit.side));
        if self.packed != self.samples {
            self.packed = self.samples;
            let pipeline = self.pipeline.get_or_insert_with(|| {
                let module = device.create_shader_module(ShaderModuleDescriptor {
                    label: Some("Light Grid Shader"),
                    source: ShaderSource::Wgsl(include_str!("../../shaders/light_grid.wgsl").into()),
                });
                device.create_compute_pipeline(&ComputePipelineDescriptor {
                    label: Some("Light Grid Pipeline"),
                    layout: None,
                    module: &module,
                    entry_point: Some("pack_main"),
                    compilation_options: Default::default(),
                    cache: None,
                })
            });
            let tau = 1.0 / (self.samples as f64 * f64::from(density.max(1.0e-6)) * f64::from(fit.cell).powi(2));
            let words = [fit.side, (tau as f32).to_bits(), 0, 0];
            let params = device.create_buffer(&BufferDescriptor {
                label: Some("Light Grid Pack"),
                size: 16,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&params, 0, bytemuck::cast_slice(&words));
            let view = |t| BindingResource::TextureView(t);
            let entries = [counts.as_entire_binding(), params.as_entire_binding(), view(&textures.cells), view(&textures.blocks), view(&textures.colours)];
            let entries: Vec<_> = entries.into_iter().enumerate().map(|(i, resource)| BindGroupEntry { binding: i as u32, resource }).collect();
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: Some("Light Grid Bind Group"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Light Grid Pack"), timestamp_writes: None });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            let groups = fit.side / 32;
            pass.dispatch_workgroups(groups, groups, groups);
        }
        Some((textures, fit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flame smaller than the view has the grid to itself; a larger one's
    /// is the view's; and a cell of a cube is a cube.
    #[test]
    fn the_grid_holds_what_is_in_view() {
        let small = GridFit::new(100, ([0.0; 3], 10.0), Some(([-1.0, -0.5, 0.0], [1.0, 0.5, 0.2])));
        assert!((small.cell - 0.023).abs() < 1.0e-6, "{small:?}");
        assert!((small.corner[1] + 1.15).abs() < 1.0e-5, "{small:?}");
        let large = GridFit::new(100, ([3.0, 0.0, 0.0], 10.0), Some(([-99.0; 3], [99.0; 3])));
        assert!((large.cell - 0.11).abs() < 1.0e-6 && (large.corner[0] + 2.5).abs() < 1.0e-5, "{large:?}");
        assert_eq!(GridFit::new(100, ([3.0, 0.0, 0.0], 10.0), None), large);
    }

    /// **The flame's own samples, where they are**: a ball of radius 1 in a
    /// thin cloud of radius 3, turned and panned, holds its 99 samples in
    /// 100 within its radius of its centre, and none are lost.
    #[test]
    #[ignore = "needs a GPU"]
    fn the_grid_counts_the_flames_samples() {
        let mut c = crate::renderer::solid_surface::tests::ball_in_dust();
        (c.zoom, c.pan_x, c.camera_rotation_x, c.camera_rotation_y) = (0.6, 0.4, 0.7, -0.5);
        let (w, h) = (160, 120);
        let (device, queue) = pollster::block_on(crate::probe::run::open_device("light grid")).expect("a GPU");
        let mut r = crate::renderer::FlameRenderer::with_palette_size(&device, &queue, TextureFormat::Rgba8Unorm, w, h, &c.flame, c.palette_size);
        r.want_light_grid(true);
        let mut enc = device.create_command_encoder(&Default::default());
        r.load_config(&device, &mut enc, &queue, &c, &c.palette, 256, 20);
        for _ in 0..12 {
            r.compute_pass(&mut enc, &queue, &device, 32, 256, 20, c.zoom, c.pan_x as f32, c.pan_y as f32, c.rotation, c.camera_rotation_x, c.camera_rotation_y, c.camera_bank, c.camera_x, c.camera_y, c.camera_z, c.speed_factor, true, false);
        }
        queue.submit(Some(enc.finish()));
        let (counts, grid) = r.light_grid_for_test();
        let (counts, fit, samples) = (counts.clone(), grid.fit.expect("a place"), grid.samples);
        let words = crate::escape::terrain::gpu_tests::read_buffer(&device, &queue, &counts, counts.size());
        let words: &[u32] = bytemuck::cast_slice(&words);
        let n = fit.side as usize;
        let (mut all, mut in_ball) = (0u64, 0u64);
        for (i, v) in words[..n * n * n].iter().enumerate() {
            let at = |k: usize, d: usize| fit.corner[d] + (k as f32 + 0.5) * fit.cell;
            let far = (at(i % n, 0).powi(2) + at(i / n % n, 1).powi(2) + at(i / n / n, 2).powi(2)).sqrt();
            all += u64::from(*v);
            in_ball += if far < 1.0 + 2.0 * fit.cell { u64::from(*v) } else { 0 };
        }
        println!("  {samples} samples, {all} in the grid, {in_ball} in the ball; {fit:?}");
        assert!(all as f64 > samples as f64 * 0.995 && all <= samples);
        let share = in_ball as f64 / samples as f64;
        assert!((share - 1.0 / 1.01).abs() < 0.004, "{share}");
        let coloured: u64 = words[n * n * n..].chunks(4).map(|c| u64::from(c[3])).sum();
        assert!((coloured as f64 / all as f64 - 0.25).abs() < 0.01, "{coloured}");
        r.destroy();
    }

    /// The browser's least limits, and a desktop's.
    #[test]
    fn the_grid_fits_the_device() {
        assert_eq!(side_for(&Limits::default()), 256);
        let roomy = Limits { max_buffer_size: 1 << 32, max_storage_buffer_binding_size: (1u32 << 31).into(), ..Default::default() };
        assert_eq!(side_for(&roomy), 384);
    }
}
