//! **The picture before the tone map, as numbers** (engine-work-plan.md,
//! D1): every engine leaves an `Rgba32Float` image in the accumulator's
//! layout for the tail, and this reads it back exactly -- for checking a
//! formula against a reference implementation without decoding a PNG.
//!
//! What the four channels hold is the engine's:
//! - a flame: the density-weighted mean colour (rgb) and the raw
//!   cumulative hit count (a), as `accumulate.wgsl` leaves them;
//! - an escape picture: the colouring's colour in linear light (rgb) and
//!   its coverage (a) -- with a direct-colour colouring (`fn color`), the
//!   three values the colouring computed, unrounded;
//! - a simulation: its colouring's output, as the tail receives it.
//!
//! It is read before the density effects, so it is the generator's own
//! image. The copy is a compute pass that loads any texture view into a
//! buffer, rather than a texture copy, because not every engine's
//! picture is made copyable (the solid shade pass's is not).
//!
//! Written as `.npy` ([`npy`]): a short header and the bytes, which numpy
//! reads with `np.load`, so no image library is involved.

use wgpu::{CommandEncoder, Device, TextureView};

/// One picture's floats: `height` rows of `width` pixels of four channels,
/// row-major, the first row the top of the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct RawImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl RawImage {
    /// The four channels of pixel `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> [f32; 4] {
        let i = 4 * (y as usize * self.width as usize + x as usize);
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }
}

const SHADER: &str = r#"
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var<storage, read_write> dst: array<vec4<f32>>;
@group(0) @binding(2) var<uniform> dims: vec4<u32>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= dims.x || id.y >= dims.y) {
        return;
    }
    dst[id.y * dims.x + id.x] = textureLoad(src, vec2<i32>(id.xy), 0);
}
"#;

/// A readback recorded into an encoder, read once that encoder's work is
/// submitted ([`RawCapture::read`]).
pub struct RawCapture {
    staging: wgpu::Buffer,
    width: u32,
    height: u32,
}

impl RawCapture {
    /// Record the copy of `view` -- an `Rgba32Float` (or any float) 2D
    /// texture's view -- into `encoder`, after whatever it holds already,
    /// so a generator's last passes are in the picture read. Its size is
    /// the texture's. Fails where the image is larger than one storage
    /// buffer binding on this device.
    pub fn record(device: &Device, encoder: &mut CommandEncoder, view: &TextureView) -> Result<RawCapture, String> {
        let size = view.texture().size();
        let (width, height) = (size.width, size.height);
        let bytes = width as u64 * height as u64 * 16;
        let limit = device.limits().max_storage_buffer_binding_size as u64;
        if bytes > limit {
            return Err(format!(
                "the raw image is {} MB, past this device's {} MB storage binding: export it smaller",
                bytes >> 20,
                limit >> 20
            ));
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Raw Image"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Raw Image"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Raw Image"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Raw Image"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let out = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Raw Image"),
            size: bytes.max(16),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Raw Image Readback"),
            size: bytes.max(16),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let dims = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Raw Image Size"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM,
            mapped_at_creation: true,
        });
        dims.slice(..).get_mapped_range_mut().copy_from_slice(bytemuck::cast_slice(&[width, height, 0u32, 0u32]));
        dims.unmap();
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Raw Image"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: dims.as_entire_binding() },
            ],
        });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("Raw Image"), timestamp_writes: None });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        encoder.copy_buffer_to_buffer(&out, 0, &staging, 0, bytes.max(16));
        Ok(RawCapture { staging, width, height })
    }

    /// The floats, once the encoder [`record`](Self::record) wrote into
    /// has been submitted.
    pub async fn read(self, device: &Device) -> Result<RawImage, String> {
        let slice = self.staging.slice(..);
        let (tx, rx) = futures::channel::oneshot::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        rx.await.map_err(|_| "the raw image's buffer was dropped".to_string())?.map_err(|e| format!("mapping the raw image: {e:?}"))?;
        let n = 4 * self.width as usize * self.height as usize;
        let data = bytemuck::cast_slice::<u8, f32>(&slice.get_mapped_range())[..n].to_vec();
        self.staging.unmap();
        self.staging.destroy();
        Ok(RawImage { width: self.width, height: self.height, data })
    }
}

/// `image` as a `.npy` file: numpy's format 1.0, little-endian `f32`,
/// shape `(height, width, 4)`, C order.
pub fn npy(image: &RawImage) -> Vec<u8> {
    let mut out = npy_header("'<f4'", &format!("({}, {}, 4)", image.height, image.width), 4 * image.data.len());
    for v in &image.data {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// A `.npy` file's start: the magic (6), the version (2) and the header's
/// length (2), then the header -- the dtype, C order, the shape -- padded
/// with spaces and ended by a newline so the data starts on a multiple of
/// 64 bytes. Room for `data` more bytes is reserved.
fn npy_header(descr: &str, shape: &str, data: usize) -> Vec<u8> {
    let mut header = format!("{{'descr': {descr}, 'fortran_order': False, 'shape': {shape}, }}");
    let unpadded = 10 + header.len() + 1;
    header.push_str(&" ".repeat(unpadded.next_multiple_of(64) - unpadded));
    header.push('\n');
    let mut out = Vec::with_capacity(10 + header.len() + data);
    out.extend_from_slice(b"\x93NUMPY\x01\x00");
    out.extend_from_slice(&(header.len() as u16).to_le_bytes());
    out.extend_from_slice(header.as_bytes());
    out
}

/// An escape-time render's terminal records (engine-work-plan.md, D1:
/// `export --records`): per pixel, what the orbit ended as, without the
/// colouring. `height` rows of `width`, the first the top of the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Records {
    pub width: u32,
    pub height: u32,
    pub data: Vec<crate::escape::renderer::IterRecord>,
}

/// The records' numpy dtype, field by field, packed: the final `z` and
/// its derivative per render pixel `dz` (each re, im), the pass count
/// `n`, whether the orbit `escaped` or (a convergent formula's)
/// `converged`, the `period` it was found to repeat at (0: none, or not
/// looked for -- a colouring reading `ctx.period` turns the check on),
/// and the formula's four `aux` words (B2; zero for a formula without
/// them).
pub const RECORD_DTYPE: &str = "[('z', '<f4', (2,)), ('dz', '<f4', (2,)), ('n', '<u4'), ('escaped', '|b1'), ('converged', '|b1'), ('period', '<u4'), ('aux', '<u4', (4,))]";

/// Bytes of one record in [`RECORD_DTYPE`].
pub const RECORD_NPY_BYTES: usize = 8 + 8 + 4 + 1 + 1 + 4 + 16;

/// `records` as a `.npy` file of shape `(height, width)` in
/// [`RECORD_DTYPE`]: `np.load(f)['n']` is the count image.
pub fn records_npy(records: &Records) -> Vec<u8> {
    let mut out = npy_header(RECORD_DTYPE, &format!("({}, {})", records.height, records.width), RECORD_NPY_BYTES * records.data.len());
    for r in &records.data {
        for v in r.z.iter().chain(&r.dz) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&r.n.to_le_bytes());
        out.push(u8::from(r.tags & 1 != 0));
        out.push(u8::from(r.tags & 2 != 0));
        out.extend_from_slice(&(r.tags >> 2).to_le_bytes());
        for w in &r.aux {
            out.extend_from_slice(&w.to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The header is numpy's: the magic and version, a length that puts
    /// the data on a 64-byte boundary, the dict numpy writes, and the
    /// floats after it little-endian.
    #[test]
    fn npy_is_numpys_format() {
        let image = RawImage { width: 3, height: 2, data: (0..24).map(|i| i as f32 * 0.5).collect() };
        let bytes = npy(&image);
        assert_eq!(&bytes[..8], b"\x93NUMPY\x01\x00");
        let len = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        assert_eq!((10 + len) % 64, 0);
        let header = std::str::from_utf8(&bytes[10..10 + len]).expect("ascii");
        assert!(header.starts_with("{'descr': '<f4', 'fortran_order': False, 'shape': (2, 3, 4), }"), "{header}");
        assert!(header.ends_with('\n'));
        let data: Vec<f32> = bytes[10 + len..].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        assert_eq!(data, image.data);
    }

    /// A texture's floats come back bit for bit, every channel, at a size
    /// that is not a multiple of the workgroup, non-finite values included.
    fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await.ok()?;
            adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("raw image tests"),
                    required_features: adapter.features() & wgpu::Features::CLEAR_TEXTURE,
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::Performance,
                    experimental_features: Default::default(),
                    trace: Default::default(),
                })
                .await
                .ok()
        })
    }

    #[test]
    fn a_texture_reads_back_exactly() {
        let Some((device, queue)) = device() else {
            eprintln!("skipped: no GPU");
            return;
        };
        let (w, h) = (13u32, 7u32);
        let mut texels: Vec<f32> = (0..w * h * 4).map(|i| (i as f32 * 0.37).sin() * 1.0e6).collect();
        texels[5] = f32::INFINITY;
        texels[6] = -0.0;
        texels[7] = f32::from_bits(0x7fc0_0001);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("raw test"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 16), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        let capture = RawCapture::record(&device, &mut encoder, &view).expect("recorded");
        queue.submit(Some(encoder.finish()));
        let image = pollster::block_on(capture.read(&device)).expect("read");
        assert_eq!((image.width, image.height), (w, h));
        let got: Vec<u32> = image.data.iter().map(|v| v.to_bits()).collect();
        let want: Vec<u32> = texels.iter().map(|v| v.to_bits()).collect();
        assert_eq!(got, want);
    }

    fn rhai(source: &str) -> crate::config::escape::CustomSource {
        crate::config::escape::CustomSource {
            dialect: crate::config::escape::CustomDialect::Rhai,
            entry: String::new(),
            source: source.to_string(),
            variations: Vec::new(),
        }
    }

    /// **Through `render`, an escape picture's raw image is what its
    /// colouring computed**: a formula that keeps the pixel as `z`, and a
    /// direct-colour colouring that writes `(z.re, z.im, 0.25)` in linear
    /// light. Each pixel's red is its column's coordinate and its green its
    /// row's, unrounded -- what a PNG could not give -- and the tone-mapped
    /// picture is the same as a render that did not ask for the raw image.
    #[test]
    fn an_escape_raw_image_is_its_colourings_values() {
        let Some((device, queue)) = device() else {
            eprintln!("skipped: no GPU");
            return;
        };
        let formula = rhai(
            "fn start(pixel, p) { #{ z: pixel } }\n\
             fn step(s, p) { s }\n",
        );
        let coloring = rhai(
            "fn finish(s, z, p) { 0.0 }\n\
             fn color(s, z, p) { vec3(z.re, z.im, 0.25) }\n",
        );
        let mut config = crate::config::FractalConfig::default();
        config.render_mode = crate::scene::transforms::RenderMode::Escape;
        config.escape.formula = crate::escape::custom::name_of(crate::lang::EntryKind::Formula, &formula);
        config.escape.custom_formula = Some(formula);
        config.escape.coloring = crate::escape::custom::name_of(crate::lang::EntryKind::Coloring, &coloring);
        config.escape.custom_coloring = Some(coloring);
        config.escape.max_iter = 1;
        config.escape.supersample = 1;
        let (w, h) = (48u32, 32u32);
        let render = |raw: bool| {
            let job = crate::renderer::RenderJob::new(&config, w, h).with_raw(raw);
            pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("render")
        };
        let with = render(true);
        let without = render(false);
        assert!(without.raw.is_none());
        assert_eq!(with.rgba_data, without.rgba_data, "asking for the raw image changed the picture");
        let image = with.raw.expect("a raw image");
        assert_eq!((image.width, image.height), (w, h));
        for y in 0..h {
            for x in 0..w {
                let [r, g, b, a] = image.pixel(x, y);
                assert_eq!(b, 0.25, "({x}, {y})");
                assert_eq!(a, 1.0, "({x}, {y})");
                // The coordinate of a column, the same down it; of a row,
                // the same along it.
                assert_eq!(r.to_bits(), image.pixel(x, 0)[0].to_bits(), "({x}, {y})");
                assert_eq!(g.to_bits(), image.pixel(0, y)[1].to_bits(), "({x}, {y})");
            }
        }
        // Steps of one pixel's size: x to the right, y (the plane's
        // imaginary axis) up the picture.
        let dx = image.pixel(1, 0)[0] - image.pixel(0, 0)[0];
        let dy = image.pixel(0, 0)[1] - image.pixel(0, 1)[1];
        assert!(dx > 0.0 && dy > 0.0, "dx {dx}, dy {dy}");
        assert!((dx - dy).abs() < 1e-3 * dx, "square pixels: dx {dx}, dy {dy}");
        let span = image.pixel(w - 1, 0)[0] - image.pixel(0, 0)[0];
        assert!((span / (w - 1) as f32 - dx).abs() < 1e-3 * dx, "evenly spaced");
    }

    /// **An escape render's records are its orbits' ends** (D1): a
    /// Mandelbrot whose formula counts its passes in `aux0` and keeps
    /// `|z|^2`'s bits in `aux1`, coloured directly by `(z.re, z.im,
    /// ctx.aux0)`. Each record's `z` is the raw image's red and green to
    /// the bit, its count the blue and its own `n`, its escape flag whether
    /// the count stopped short, and the `.npy` holds them field by field.
    /// A render antialiased is refused: its records are not its pixels.
    #[test]
    fn an_escape_renders_records_are_its_orbits_ends() {
        let Some((device, queue)) = device() else {
            eprintln!("skipped: no GPU");
            return;
        };
        let formula = rhai(
            "fn start(pixel, p) { #{ z: complex(0.0, 0.0), c: pixel, aux0: u32(0), aux1: float_bits(0.0) } }\n\
             fn step(s, p) {\n    s.z = s.z * s.z + s.c;\n    s.aux0 = s.aux0 + u32(1);\n    s.aux1 = float_bits(s.z.norm_sqr());\n    s\n}\n\
             fn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n",
        );
        let coloring = rhai(
            "fn finish(s, z, p, ctx) { 0.0 }\n\
             fn color(s, z, p, ctx) { vec3(z.re, z.im, ctx.aux0.to_float()) }\n",
        );
        let mut config = crate::config::FractalConfig::default();
        config.render_mode = crate::scene::transforms::RenderMode::Escape;
        config.escape.formula = crate::escape::custom::name_of(crate::lang::EntryKind::Formula, &formula);
        config.escape.custom_formula = Some(formula);
        config.escape.coloring = crate::escape::custom::name_of(crate::lang::EntryKind::Coloring, &coloring);
        config.escape.custom_coloring = Some(coloring);
        config.escape.max_iter = 60;
        config.escape.center_re = "-0.6".into();
        config.escape.supersample = 1;
        let (w, h) = (40u32, 30u32);
        let job = crate::renderer::RenderJob::new(&config, w, h).with_raw(true).with_records(true);
        let out = pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("render");
        let (image, recs) = (out.raw.expect("a raw image"), out.records.expect("records"));
        assert_eq!((recs.width, recs.height, recs.data.len()), (w, h, (w * h) as usize));
        let mut escaped = 0;
        for y in 0..h {
            for x in 0..w {
                let r = recs.data[(y * w + x) as usize];
                let [red, green, blue, _] = image.pixel(x, y);
                assert_eq!((r.z[0].to_bits(), r.z[1].to_bits()), (red.to_bits(), green.to_bits()), "({x}, {y}): z");
                assert_eq!((r.aux[0], r.aux[0] as f32), (r.n, blue), "({x}, {y}): the count");
                let norm = f32::from_bits(r.aux[1]);
                assert!((norm - (r.z[0] * r.z[0] + r.z[1] * r.z[1])).abs() <= 1e-5 * norm.max(1.0), "({x}, {y}): |z|^2 {norm}");
                assert_eq!(r.tags & 1 != 0, r.n < 60, "({x}, {y}): escaped");
                escaped += usize::from(r.tags & 1 != 0);
            }
        }
        assert!(escaped > 100 && escaped < (w * h) as usize, "{escaped} escaped");
        // The file: numpy's header for the dtype, then each record packed.
        let bytes = records_npy(&recs);
        let len = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
        let header = std::str::from_utf8(&bytes[10..10 + len]).expect("ascii");
        assert!(header.starts_with(&format!("{{'descr': {RECORD_DTYPE}, 'fortran_order': False, 'shape': ({h}, {w}), }}")), "{header}");
        assert_eq!(bytes.len(), 10 + len + RECORD_NPY_BYTES * recs.data.len());
        let k = (h / 2 * w + w / 3) as usize;
        let rec = &bytes[10 + len + RECORD_NPY_BYTES * k..][..RECORD_NPY_BYTES];
        let r = recs.data[k];
        let word = |at: usize| u32::from_le_bytes(rec[at..at + 4].try_into().unwrap());
        assert_eq!((word(0), word(4), word(16)), (r.z[0].to_bits(), r.z[1].to_bits(), r.n));
        assert_eq!((rec[20], rec[21], word(22)), (u8::from(r.tags & 1 != 0), 0, r.tags >> 2));
        assert_eq!((word(26), word(30), word(34), word(38)), (r.aux[0], r.aux[1], r.aux[2], r.aux[3]));
        // Antialiased, the records are not the pixels: refused.
        config.escape.supersample = 2;
        let job = crate::renderer::RenderJob::new(&config, w, h).with_records(true);
        assert!(pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).is_err());
    }

    /// **A field colouring's own colour** (engine-work-plan.md, A2): a
    /// field whose one term is the pixel's coordinates (`value` its x, the
    /// gradient's y its y), and a field colouring whose `color` writes
    /// `(sum, grad.y, 0.25)`. The raw image is those numbers, whatever the
    /// palette: x along the rows, y down the columns. And the field shader
    /// of a colouring without `color` is the one it was.
    #[test]
    fn a_field_colouring_gives_its_own_colour() {
        let Some((device, queue)) = device() else {
            eprintln!("skipped: no GPU");
            return;
        };
        let field = rhai(
            "const INFO = #{ title: \"Coordinates\" };\n\
             fn start(pos, p) { #{ pos: pos, value: 0.0, grad: complex(0.0, 0.0) } }\n\
             fn term(s, p) { s.value = s.pos.re; s.grad = complex(0.0, s.pos.im); s }\n",
        );
        let coloring = rhai(
            "fn shade(sum, grad, n) { sum }\n\
             fn color(sum, grad, n) { vec3(sum, grad.im, 0.25) }\n",
        );
        let mut config = crate::config::FractalConfig::default();
        config.render_mode = crate::scene::transforms::RenderMode::Escape;
        config.escape.formula = crate::escape::custom::name_of(crate::lang::EntryKind::Field, &field);
        config.escape.custom_formula = Some(field);
        config.escape.coloring = crate::escape::custom::name_of(crate::lang::EntryKind::FieldColoring, &coloring);
        config.escape.custom_coloring = Some(coloring);
        config.escape.max_iter = 1;
        config.escape.supersample = 1;
        let src = config.escape.custom_coloring.clone().unwrap();
        let def = crate::escape::custom::compile_field_coloring(&src, &config.escape.coloring).expect("compiles");
        assert!(def.direct && def.wgsl.contains("fn field_direct("), "{}", def.wgsl);
        let (w, h) = (40u32, 24u32);
        let job = crate::renderer::RenderJob::new(&config, w, h).with_raw(true);
        let out = pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("render");
        let image = out.raw.expect("a raw image");
        for y in 0..h {
            for x in 0..w {
                let [r, g, b, a] = image.pixel(x, y);
                assert_eq!((b, a), (0.25, 1.0), "({x}, {y})");
                assert_eq!(r.to_bits(), image.pixel(x, 0)[0].to_bits(), "({x}, {y})");
                assert_eq!(g.to_bits(), image.pixel(0, y)[1].to_bits(), "({x}, {y})");
            }
        }
        let dx = image.pixel(1, 0)[0] - image.pixel(0, 0)[0];
        let dy = image.pixel(0, 0)[1] - image.pixel(0, 1)[1];
        assert!(dx > 0.0 && (dx - dy).abs() < 1e-3 * dx, "dx {dx}, dy {dy}");
        // Without `color`, the palette's, the shader byte for byte.
        let weierstrass = crate::escape::fields::get_field("weierstrass").expect("a built-in field");
        for c in crate::escape::fields::FIELD_COLORINGS {
            let src = crate::escape::assembler::assemble_field(weierstrass, c);
            assert!(!src.contains("field_direct"), "{}", c.name);
        }
    }

    /// A flame's raw image is its accumulator: the hit count in alpha,
    /// non-negative and finite everywhere, some pixels hit.
    /// **A flame renders the same twice with `deterministic_rng`** (what
    /// `export --deterministic` sets): the dispatch seed is fixed, the
    /// histogram is integer atomics, so two renders of one config agree to
    /// the bit -- the picture and the accumulator.
    #[test]
    fn a_deterministic_flame_renders_the_same_twice() {
        let Some((device, queue)) = device() else {
            eprintln!("skipped: no GPU");
            return;
        };
        let mut config = crate::resources::presets::load_embedded_presets()
            .expect("presets")
            .into_iter()
            .find(|c| c.render_mode == crate::scene::transforms::RenderMode::TwoD)
            .expect("a 2D preset");
        config.deterministic_rng = true;
        let render = || {
            let job = crate::renderer::RenderJob::new(&config, 96, 64).with_iterations(2_000_000).with_raw(true);
            pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("render")
        };
        let (a, b) = (render(), render());
        assert_eq!(a.rgba_data, b.rgba_data, "the pictures differ");
        let bits = |o: &crate::renderer::RenderOutput| o.raw.as_ref().expect("raw").data.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&a), bits(&b), "the accumulators differ");
    }

    #[test]
    fn a_flame_raw_image_is_its_accumulator() {
        let Some((device, queue)) = device() else {
            eprintln!("skipped: no GPU");
            return;
        };
        let config = crate::resources::presets::load_embedded_presets()
            .expect("presets")
            .into_iter()
            .find(|c| c.render_mode == crate::scene::transforms::RenderMode::TwoD)
            .expect("a 2D preset");
        let job = crate::renderer::RenderJob::new(&config, 64, 48).with_iterations(200_000).with_raw(true);
        let out = pollster::block_on(crate::renderer::render(&device, &queue, job, &mut crate::renderer::NoProgress)).expect("render");
        let image = out.raw.expect("a raw image");
        assert_eq!((image.width, image.height), (64, 48));
        assert!(image.data.iter().all(|v| v.is_finite()));
        let hits: Vec<f32> = image.data.chunks_exact(4).map(|p| p[3]).collect();
        assert!(hits.iter().all(|&a| a >= 0.0));
        assert!(hits.iter().filter(|&&a| a > 0.0).count() > 100, "{} pixels hit", hits.iter().filter(|&&a| a > 0.0).count());
    }
}
