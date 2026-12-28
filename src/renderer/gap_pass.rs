//! Closing the small gaps in a solid flame's surface
//! (shaders/close_gaps.wgsl; docs/archive/projects/flame-3d-next.md, 2).
//!
//! Between the accumulation and the light: a copy of the pixels' depths
//! and the shadow maps' with the gaps closed, and of the picture, which
//! the shade pass, depth of field and the tone map read in their place.
//! The render's own depths stay as they are, since the chaos game plots by
//! them.

use crate::gpu::buffers::FlameBuffers;
use wgpu::*;

/// `GapParams` in close_gaps.wgsl.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct GapParams {
    width: u32,
    height: u32,
    source_offset: u32,
    closed_offset: u32,
    gap: f32,
    unit: f32,
    perspective: f32,
    thickness: f32,
    from_row: u32,
    rows: u32,
    in_row: u32,
    out_row: u32,
}

/// Cells the search reaches (`REACH` in the shader), and one more for the
/// colour inside an edge: the rows a strip's colours need about it.
pub const APRON: u32 = 17;

const MAP: u32 = FlameBuffers::SHADOW_MAP_RES;

/// A picture's surface, and how wide a gap in it is closed.
#[derive(Copy, Clone)]
pub struct GapView<'a> {
    /// The depths, the pixels' at `depth_offset` (words).
    pub source: &'a Buffer,
    pub depth_offset: u32,
    pub width: u32,
    pub height: u32,
    /// The shadow maps: their word offset, half a side in the world, and
    /// which of them are in use.
    pub maps: Option<(u32, f32, [bool; 4])>,
    pub zoom: f32,
    pub perspective: f32,
    pub thickness: f32,
    /// In the world's units (`SolidShadingSettings::gap_size`).
    pub gap: f32,
}

pub struct GapPass {
    cells: ComputePipeline,
    colour: ComputePipeline,
    cells_layout: BindGroupLayout,
    colour_layout: BindGroupLayout,
    /// The pixels', the maps', the colours': one a dispatch, since a
    /// queue's writes all land before its dispatches.
    params: [Buffer; 6],
    closed: Option<Buffer>,
    /// The live view's picture.
    picture: Option<(Texture, TextureView)>,
}

impl GapPass {
    pub fn new(device: &Device) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Close Gaps Shader"),
            source: ShaderSource::Wgsl(include_str!("../../shaders/close_gaps.wgsl").into()),
        });
        let entry = |binding, ty| BindGroupLayoutEntry { binding, visibility: ShaderStages::COMPUTE, ty, count: None };
        let buffer = |ty| BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None };
        let shared = [
            entry(0, buffer(BufferBindingType::Storage { read_only: true })),
            entry(1, buffer(BufferBindingType::Uniform)),
            entry(2, buffer(BufferBindingType::Storage { read_only: false })),
        ];
        let layout = |label, entries: &[BindGroupLayoutEntry]| device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: Some(label), entries });
        let cells_layout = layout("Close Gaps Layout", &shared);
        let colour_layout = layout(
            "Close Gaps Colour Layout",
            &[
                shared[0],
                shared[1],
                shared[2],
                entry(3, BindingType::Texture { sample_type: TextureSampleType::Float { filterable: false }, view_dimension: TextureViewDimension::D2, multisampled: false }),
                entry(4, BindingType::StorageTexture { access: StorageTextureAccess::WriteOnly, format: TextureFormat::Rgba32Float, view_dimension: TextureViewDimension::D2 }),
            ],
        );
        let pipeline = |entry_point, layout: &BindGroupLayout| {
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&device.create_pipeline_layout(&PipelineLayoutDescriptor { label: Some(entry_point), bind_group_layouts: &[Some(layout)], immediate_size: 0 })),
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            cells: pipeline("close_cells", &cells_layout),
            colour: pipeline("close_colour", &colour_layout),
            cells_layout,
            colour_layout,
            params: std::array::from_fn(|_| {
                device.create_buffer(&BufferDescriptor {
                    label: Some("Close Gaps Params"),
                    size: std::mem::size_of::<GapParams>() as u64,
                    usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            }),
            closed: None,
            picture: None,
        }
    }

    /// Free the GPU resources now (dropping frees nothing on WebGPU).
    pub fn destroy(&self) {
        for b in self.params.iter().chain(&self.closed) {
            b.destroy();
        }
        if let Some((t, _)) = &self.picture {
            t.destroy();
        }
    }

    /// The closed depths: the pixels' from word 0, then, where there are
    /// any, the four shadow maps'.
    pub fn depths(&self) -> &Buffer {
        self.closed.as_ref().expect("the gaps are closed before their depths are read")
    }

    /// The live view's closed picture.
    pub fn picture(&self) -> &TextureView {
        &self.picture.as_ref().expect("the gaps are closed before their picture is read").1
    }

    fn params(view: &GapView) -> GapParams {
        GapParams {
            width: view.width,
            height: view.height,
            source_offset: view.depth_offset,
            closed_offset: 0,
            gap: view.gap,
            // `project_3d_full`'s.
            unit: 4.0 / (view.width.min(view.height) as f32 * view.zoom.max(1e-6)),
            perspective: view.perspective,
            thickness: view.thickness,
            from_row: 0,
            rows: view.height,
            in_row: 0,
            out_row: 0,
        }
    }

    /// Room for the closed depths of `view`, made again where its size
    /// changed.
    fn fit(&mut self, device: &Device, view: &GapView) {
        let words = view.width as u64 * view.height as u64 + if view.maps.is_some() { 4 * (MAP as u64).pow(2) } else { 0 };
        if self.closed.as_ref().is_some_and(|b| b.size() == words * 4) {
            return;
        }
        if let Some(old) = self.closed.replace(device.create_buffer(&BufferDescriptor { label: Some("Closed Depths"), size: words * 4, usage: BufferUsages::STORAGE, mapped_at_creation: false })) {
            old.destroy();
        }
    }

    fn cells(&self, device: &Device, queue: &Queue, encoder: &mut CommandEncoder, view: &GapView, slot: usize, p: GapParams) {
        queue.write_buffer(&self.params[slot], 0, bytemuck::bytes_of(&p));
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Close Gaps"),
            layout: &self.cells_layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: view.source.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: self.params[slot].as_entire_binding() },
                BindGroupEntry { binding: 2, resource: self.depths().as_entire_binding() },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Close Gaps"), timestamp_writes: None });
        pass.set_pipeline(&self.cells);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(p.width.div_ceil(8), p.rows.div_ceil(8), 1);
    }

    /// The pixels' depths, `rows` of them from `from`, and with the first
    /// of them the shadow maps'.
    pub fn close_depths(&mut self, device: &Device, queue: &Queue, encoder: &mut CommandEncoder, view: &GapView, from: u32, rows: u32) {
        self.fit(device, view);
        let pixels = Self::params(view);
        self.cells(device, queue, encoder, view, 0, GapParams { from_row: from, rows: rows.min(view.height - from), ..pixels });
        let Some((offset, radius, used)) = view.maps.filter(|_| from == 0) else { return };
        for light in (0..4).filter(|&l| used[l as usize]) {
            let p = GapParams {
                width: MAP,
                height: MAP,
                source_offset: offset + light * MAP * MAP,
                closed_offset: view.width * view.height + light * MAP * MAP,
                unit: 2.0 * radius / MAP as f32,
                perspective: 0.0,
                rows: MAP,
                ..pixels
            };
            self.cells(device, queue, encoder, view, 1 + light as usize, p);
        }
    }

    /// The picture's `rows` rows from `from`, once the depths about them
    /// are closed: `colour` holds its rows from `in_row`, `out` from
    /// `out_row`.
    #[allow(clippy::too_many_arguments)]
    pub fn close_colour(&self, device: &Device, queue: &Queue, encoder: &mut CommandEncoder, view: &GapView, (from, rows): (u32, u32), (colour, in_row): (&TextureView, u32), (out, out_row): (&TextureView, u32)) {
        let p = GapParams { from_row: from, rows, in_row, out_row, ..Self::params(view) };
        queue.write_buffer(&self.params[5], 0, bytemuck::bytes_of(&p));
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Close Gaps Colour"),
            layout: &self.colour_layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: view.source.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: self.params[5].as_entire_binding() },
                BindGroupEntry { binding: 2, resource: self.depths().as_entire_binding() },
                BindGroupEntry { binding: 3, resource: BindingResource::TextureView(colour) },
                BindGroupEntry { binding: 4, resource: BindingResource::TextureView(out) },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Close Gaps Colour"), timestamp_writes: None });
        pass.set_pipeline(&self.colour);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(p.width.div_ceil(8), rows.div_ceil(8), 1);
    }

    /// A texture for a closed picture's rows.
    pub fn picture_texture(width: u32, rows: u32) -> TextureDescriptor<'static> {
        TextureDescriptor {
            label: Some("Closed Picture"),
            size: Extent3d { width, height: rows, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba32Float,
            usage: TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }
    }

    /// The live view's: all of it, into a picture of its own.
    pub fn run(&mut self, device: &Device, queue: &Queue, encoder: &mut CommandEncoder, view: &GapView, colour: &TextureView) {
        if !self.picture.as_ref().is_some_and(|(t, _)| (t.width(), t.height()) == (view.width, view.height)) {
            let texture = device.create_texture(&Self::picture_texture(view.width, view.height));
            let of = texture.create_view(&TextureViewDescriptor::default());
            self.picture = Some((texture, of));
        }
        self.close_depths(device, queue, encoder, view, 0, view.height);
        self.close_colour(device, queue, encoder, view, (0, view.height), (colour, 0), (self.picture(), 0));
    }
}
