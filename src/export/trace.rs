//! A path traced 3D flame in a large export
//! (docs/archive/projects/flame-path-tracing.md): `renderer::flame_path` on the
//! exporter's own picture, a band of rows at a time, whose textures stay
//! bounded whatever the picture's size.

use wgpu::*;

use crate::config::FractalConfig;
use crate::renderer::flame_path::{FlamePath, FlameView};
use crate::renderer::light_grid::{GridFit, GridTextures};
use crate::renderer::shade_pass::ShadePass;

/// The flame's iterations the light grid is filled from, at most: a
/// thousand a surface's cell.
const GRID_ITERATIONS: u64 = 500_000_000;
/// Pixels a band traces at once: some 110 bytes each.
const BAND_PIXELS: u32 = 2 * 1024 * 1024;

pub(super) struct ExportTrace {
    path: FlamePath,
    grid: (GridTextures, GridFit),
    even: f32,
    sample_density: f32,
    picture: (u32, u32),
}

impl ExportTrace {
    /// The light grid of `config`'s flame, from a small render of it: the
    /// grid is the world's, whatever the picture. None where the device
    /// holds none.
    pub async fn new(device: &Device, queue: &Queue, config: &FractalConfig, picture: (u32, u32), even: f32, sample_density: f32) -> Option<Self> {
        let long = picture.0.max(picture.1) as f32;
        let small = [picture.0, picture.1].map(|n| ((n as f32 * 512.0 / long).round() as u32).max(16));
        let mut c = config.clone();
        c.flame_path = crate::config::escape::PathTraceConfig { samples: 1, denoise: false, environment_map: String::new(), ..c.flame_path };
        let scope = device.push_error_scope(ErrorFilter::OutOfMemory);
        let mut r = crate::renderer::FlameRenderer::for_job(device, queue, TextureFormat::Rgba8Unorm, small[0], small[1], &c);
        let job = crate::renderer::RenderJob::new(&c, small[0], small[1]).with_iterations(config.max_iterations.min(GRID_ITERATIONS));
        let made = crate::renderer::render_with(&mut r, device, queue, job, &mut crate::renderer::NoProgress).await;
        let grid = made.ok().and_then(|_| r.take_light_grid());
        r.destroy();
        let failed = scope.pop().await;
        if let Some(e) = &failed {
            log::warn!("High-res export: no light grid ({e})");
        }
        let (textures, fit) = grid?;
        if failed.is_some() {
            textures.destroy();
            return None;
        }
        Some(ExportTrace { path: FlamePath::new(device), grid: (textures, fit), even, sample_density, picture })
    }

    /// Rows a trace reads about its own.
    pub fn apron(config: &FractalConfig) -> u32 {
        if config.flame_path.denoise { crate::escape::path_core::DENOISE_REACH } else { 0 }
    }

    /// Trace the picture's rows `y0..y1` into `out`, a texture of theirs.
    /// `colour` and `lit` hold the rows from `first` to `last`, which the
    /// shade pass's last region was, its surface `thickness` thick.
    #[allow(clippy::too_many_arguments)]
    pub async fn rows(&mut self, device: &Device, queue: &Queue, config: &FractalConfig, shade: &ShadePass, depths: &Buffer, thickness: f32, colour: &TextureView, lit: &Texture, (first, last): (u32, u32), (y0, y1): (u32, u32), out: &Texture) {
        let width = self.picture.0;
        let apron = Self::apron(config);
        let band = (BAND_PIXELS / width.max(1)).max(8);
        for y in (y0..y1).step_by(band as usize) {
            let rows = band.min(y1 - y);
            let from = y.saturating_sub(apron).max(first);
            let size = (width, (y + rows + apron).min(last) - from);
            let part = device.create_texture(&TextureDescriptor {
                label: Some("Export Trace Lit"),
                size: Extent3d { width, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba32Float,
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
            });
            copy_rows(device, queue, (lit, from - first), (&part, 0), size);
            let part_view = part.create_view(&Default::default());
            shade.run_surfaces_band(device, queue, colour, depths, config.solid_shading.normal_smoothing, thickness, self.path.surfaces(device, size), size, (first, from - first, self.picture.1));
            let view = FlameView { origin: (0, from), ..FlameView::of(config, self.picture, self.even, self.sample_density, self.grid.1) };
            self.path.begin(device, queue, config, &view);
            self.path.finish(device, queue, &self.grid.0, &part_view, 0.05, |_| true).await;
            self.path.show(device, queue, &part_view, true);
            copy_rows(device, queue, (self.path.picture_texture(), y - from), (out, y - y0), (width, rows));
            crate::gpu::settled(device, queue).await;
            part.destroy();
        }
    }

    pub fn destroy(self) {
        self.path.destroy();
        self.grid.0.destroy();
    }
}

fn copy_rows(device: &Device, queue: &Queue, from: (&Texture, u32), to: (&Texture, u32), size: (u32, u32)) {
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Export Trace Copy") });
    encoder.copy_texture_to_texture(
        TexelCopyTextureInfo { texture: from.0, mip_level: 0, origin: Origin3d { x: 0, y: from.1, z: 0 }, aspect: TextureAspect::All },
        TexelCopyTextureInfo { texture: to.0, mip_level: 0, origin: Origin3d { x: 0, y: to.1, z: 0 }, aspect: TextureAspect::All },
        Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
    );
    queue.submit(Some(encoder.finish()));
}
