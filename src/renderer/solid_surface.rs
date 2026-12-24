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
    _pad: u32,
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
    layout: BindGroupLayout,
    /// The pixels', then each casting light's.
    params: [Buffer; 5],
    /// Samples counted since the surface was last found, and before then.
    epoch: u64,
    before: u64,
    /// Times the surface was found since the restart.
    found: u32,
    /// This epoch counts one iteration in `2^share`, and the samples it
    /// has counted.
    share: u32,
    counted: u64,
}

/// The samples a cell is to be due, of the amount that makes a surface, in
/// an epoch that counts only a share of them: the count's error is then a
/// sixth of the amount. Counting is over half a solid's cost, and the
/// surface needs no more of it than this.
const ENOUGH: f64 = 32.0;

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
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some("Solid Surface Pipeline"),
            layout: Some(&device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("Solid Surface Pipeline Layout"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            })),
            module: &shader,
            entry_point: Some("surface_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let params = std::array::from_fn(|_| {
            device.create_buffer_init(&util::BufferInitDescriptor {
                label: Some("Solid Surface Params"),
                contents: bytemuck::bytes_of(&<SurfaceParams as bytemuck::Zeroable>::zeroed()),
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            })
        });
        Self { pipeline, layout, params, epoch: 0, before: 0, found: 0, share: 0, counted: 0 }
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
    }

    /// Samples plotted under this epoch's share.
    pub fn counted(&mut self, samples: u64) {
        self.epoch += samples;
        self.counted += samples >> self.share;
    }

    /// One iteration in 2 to this is counted this epoch.
    pub fn share(&self) -> u32 {
        self.share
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
    pub fn due(&self) -> bool {
        self.epoch > 0 && (self.found < EVERY_DISPATCH || self.epoch >= self.before / 2)
    }

    /// Find every surface from the epoch's counts, and start another.
    /// `standing` is the samples the accumulator holds.
    pub fn run(&mut self, device: &Device, queue: &Queue, encoder: &mut CommandEncoder, at: SurfaceCells, view: SurfaceView, standing: u64) {
        let samples = std::mem::take(&mut self.counted);
        self.before += std::mem::take(&mut self.epoch);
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
                _pad: 0,
            };
            queue.write_buffer(&self.params[i], 0, bytemuck::bytes_of(&params));
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: Some("Solid Surface Bind Group"),
                layout: &self.layout,
                entries: &[
                    BindGroupEntry { binding: 0, resource: at.buffer.as_entire_binding() },
                    BindGroupEntry { binding: 1, resource: self.params[i].as_entire_binding() },
                    BindGroupEntry { binding: 2, resource: at.standing.as_entire_binding() },
                ],
            });
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Solid Surface Pass"), timestamp_writes: None });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups((cells.min(ROW)).div_ceil(256), cells.div_ceil(ROW), 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All are counted until an epoch has evidence to spare, and an eighth
    /// at the least.
    #[test]
    fn only_spare_evidence_goes_uncounted() {
        let share = |due| SurfacePass::share_for(due);
        assert_eq!([share(0.0), share(63.0), share(64.0), share(130.0), share(1e6)], [0, 0, 1, 2, 3]);
    }
    /// A lit ball in a thin cloud of strays, 1 sample in 100.
    fn ball_in_dust() -> crate::config::FractalConfig {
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
}
