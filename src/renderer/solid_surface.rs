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
}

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
        Self { pipeline, layout, params, epoch: 0, before: 0, found: 0 }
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
    }

    pub fn counted(&mut self, samples: u64) {
        self.epoch += samples;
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
        let samples = std::mem::take(&mut self.epoch);
        self.before += samples;
        self.found += 1;
        let pixels = at.grid.0 * at.grid.1;
        let texels = FlameBuffers::SHADOW_MAP_RES * FlameBuffers::SHADOW_MAP_RES;
        let stride = FlameBuffers::SURFACE_SLICES + 2;
        // A map's texels to a unit of the world: its side is two radii.
        let texel_scale = FlameBuffers::SHADOW_MAP_RES as f64 / (2.0 * view.shadow_radius.max(1e-6) as f64);
        let amount = |scale: f64| (view.density as f64 * samples as f64 / (scale * scale)) as f32;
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
