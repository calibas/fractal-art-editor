//! A flat simulation's steps, kept as the layers of a block
//! (docs/projects/simulation-3d.md, 2.8): time is the third dimension.
//!
//! The store is laid out as a 3D model's field is (`lattice::atlas`), at
//! half precision, one array layer for each of the simulation's layers, so
//! the pass that colours a 3D field colours it too. What is kept is the
//! state, not its colours: the colouring, the channel and the level change
//! without running again.
//!
//! Which step is in which layer follows from the step count alone
//! (`SimStackConfig::slot`, `filled`), so there is nothing here to go out
//! of step with the run.

use super::lattice;
use crate::config::sim::SimStackConfig;
use wgpu::*;

const KEEP: &str = r#"
struct Slot {
    grid: vec2<u32>,
    at: vec2<u32>,
}
@group(0) @binding(0) var<uniform> slot: Slot;
@group(0) @binding(1) var field_in: texture_2d_array<f32>;
@group(0) @binding(2) var kept: texture_storage_2d_array<rgba16float, write>;
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= slot.grid.x || gid.y >= slot.grid.y) {
        return;
    }
    let s = textureLoad(field_in, vec2<i32>(gid.xy), i32(gid.z), 0);
    // The picture's first row is its top, the block's its near side.
    let at = vec2<i32>(slot.at) + vec2<i32>(i32(gid.x), i32(slot.grid.y) - 1 - i32(gid.y));
    textureStore(kept, at, i32(gid.z), clamp(s, vec4<f32>(-65504.0, -65504.0, -65504.0, -65504.0), vec4<f32>(65504.0, 65504.0, 65504.0, 65504.0)));
}
"#;

pub struct History {
    grid: [u32; 3],
    layers: u32,
    store: Texture,
    layout: BindGroupLayout,
    pipeline: ComputePipeline,
    /// Where each layer of the block is stored: one uniform each.
    slots: Buffer,
    stride: u32,
    /// For each of the run's two fields.
    groups: Vec<BindGroup>,
}

impl History {
    pub fn new(device: &Device, queue: &Queue, grid: [u32; 3], layers: u32) -> Self {
        let atlas = lattice::atlas(grid);
        let (w, h) = atlas.size(grid);
        let store = device.create_texture(&TextureDescriptor {
            label: Some("Sim History"),
            size: Extent3d { width: w, height: h, depth_or_array_layers: layers },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let stride = device.limits().min_uniform_buffer_offset_alignment.max(16);
        let mut bytes = vec![0u8; (stride * grid[2]) as usize];
        for z in 0..grid[2] {
            let (x, y) = atlas.texel(grid, [0, 0, z]);
            bytes[(z * stride) as usize..][..16].copy_from_slice(bytemuck::cast_slice(&[grid[0], grid[1], x, y]));
        }
        let slots = device.create_buffer(&BufferDescriptor { label: Some("Sim History Slots"), size: bytes.len() as u64, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false });
        queue.write_buffer(&slots, 0, &bytes);
        let entry = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None };
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: Some("Sim History"),
            entries: &[
                entry(0, BindingType::Buffer { ty: BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: std::num::NonZeroU64::new(16) }),
                entry(1, BindingType::Texture { sample_type: TextureSampleType::Float { filterable: false }, view_dimension: TextureViewDimension::D2Array, multisampled: false }),
                entry(2, BindingType::StorageTexture { access: StorageTextureAccess::WriteOnly, format: TextureFormat::Rgba16Float, view_dimension: TextureViewDimension::D2Array }),
            ],
        });
        let module = device.create_shader_module(ShaderModuleDescriptor { label: Some("Sim History"), source: ShaderSource::Wgsl(KEEP.into()) });
        let pl = device.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some("Sim History"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some("Sim History"),
            layout: Some(&pl),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        History { grid, layers, store, layout, pipeline, slots, stride, groups: Vec::new() }
    }

    pub fn fits(&self, grid: [u32; 3], layers: u32) -> bool {
        self.grid == grid && self.layers == layers
    }

    /// The fields the layers are read from.
    pub fn bind(&mut self, device: &Device, fields: &[TextureView]) {
        let out = self.view();
        self.groups = fields
            .iter()
            .map(|f| {
                device.create_bind_group(&BindGroupDescriptor {
                    label: Some("Sim History"),
                    layout: &self.layout,
                    entries: &[
                        BindGroupEntry { binding: 0, resource: BindingResource::Buffer(BufferBinding { buffer: &self.slots, offset: 0, size: std::num::NonZeroU64::new(16) }) },
                        BindGroupEntry { binding: 1, resource: BindingResource::TextureView(f) },
                        BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&out) },
                    ],
                })
            })
            .collect();
    }

    pub fn view(&self) -> TextureView {
        self.store.create_view(&TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..Default::default() })
    }

    /// Keep field `current`, the state after `step` steps, if that step is
    /// one the stack has a layer for.
    pub fn keep(&self, pass: &mut ComputePass<'_>, stack: &SimStackConfig, current: usize, step: u32) {
        let Some(z) = stack.slot(self.grid[2], step) else { return };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.groups[current], &[z * self.stride]);
        pass.dispatch_workgroups(self.grid[0].div_ceil(8), self.grid[1].div_ceil(8), self.layers);
    }
}

impl Drop for History {
    // Dropping frees nothing on WebGPU.
    fn drop(&mut self) {
        self.store.destroy();
        self.slots.destroy();
    }
}
