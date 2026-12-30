//! Thumbnails and gallery previews
//!
//! Both render a FractalConfig through the unified render API at a fixed
//! size and sample count: the thumbnail Save Online uploads (512, what
//! the API wants), and the Fractal Browser's previews (256, lit; see
//! [`render_preview_async`]).
//!
//! The app draws them off the window's thread (`gpu::background`).

use wgpu::*;

use crate::config::FractalConfig;
use crate::renderer::{render, NoProgress, RenderError, RenderJob, RenderProgress};

/// Thumbnail rendering configuration
pub const THUMBNAIL_SIZE: u32 = 512;
pub const THUMBNAIL_ITERATIONS: u64 = 50_000_000; // 50M iterations
pub const THUMBNAIL_ITERATIONS_PER_THREAD: u32 = 256;

/// Async thumbnail rendering (used by both desktop and WASM)
pub async fn render_thumbnail_async(
    device: &Device,
    queue: &Queue,
    config: &FractalConfig,
) -> image::RgbaImage {
    // Use unified render API
    // Where orbits are reset every dispatch, a dispatch is an orbit, so
    // the job keeps the length `RenderJob::new` gives it.
    let job = RenderJob::new(config, THUMBNAIL_SIZE, THUMBNAIL_SIZE).with_iterations(THUMBNAIL_ITERATIONS);
    let job = if config.resets_orbits() { job } else { job.with_iterations_per_thread(THUMBNAIL_ITERATIONS_PER_THREAD) };

    let result = render(device, queue, job, &mut NoProgress).await;

    match result {
        Ok(output) => {
            image::RgbaImage::from_raw(output.width, output.height, output.rgba_data)
                .unwrap_or_else(|| image::RgbaImage::new(THUMBNAIL_SIZE, THUMBNAIL_SIZE))
        }
        Err(e) => {
            log::error!("Failed to render thumbnail: {}", e);
            // Return empty image on error
            image::RgbaImage::new(THUMBNAIL_SIZE, THUMBNAIL_SIZE)
        }
    }
}

/// The Fractal Browser's previews: the size the gallery shows a card at
/// most, and the cache keeps (`thumbnail_cache::CACHE_PIXELS`).
pub const PREVIEW_SIZE: u32 = 256;
/// A flame preview's samples: the thumbnail's density per pixel, scaled
/// to the preview's area.
pub const PREVIEW_ITERATIONS: u64 =
    THUMBNAIL_ITERATIONS * (PREVIEW_SIZE * PREVIEW_SIZE) as u64 / (THUMBNAIL_SIZE * THUMBNAIL_SIZE) as u64;

/// The longest a gallery's preview may take: generous, the slowest that
/// ship being under a minute on a modest card.
pub const PREVIEW_BUDGET: std::time::Duration = std::time::Duration::from_secs(120);

/// A render stopped once it has run for `limit`. One wait counts for ten
/// seconds at most: a computer that slept, or a long shader compile, is
/// not a slow picture.
struct TimeLimit {
    limit: std::time::Duration,
    ran: std::cell::Cell<std::time::Duration>,
    /// Put off for work somebody waits for (`gpu::background`).
    put_off: std::cell::Cell<bool>,
    last: std::cell::Cell<web_time::Instant>,
}

impl TimeLimit {
    fn new(limit: std::time::Duration) -> Self {
        Self { limit, ran: Default::default(), put_off: Default::default(), last: std::cell::Cell::new(web_time::Instant::now()) }
    }
}

impl RenderProgress for TimeLimit {
    fn on_progress(&mut self, _current: u64, _total: u64) {}

    fn is_cancelled(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if crate::gpu::background::someone_waits() {
            self.put_off.set(true);
            return true;
        }
        let waited = self.last.replace(web_time::Instant::now()).elapsed();
        self.ran.set(self.ran.get() + waited.min(std::time::Duration::from_secs(10)));
        self.ran.get() > self.limit
    }
}

/// A gallery's preview of `config`, in [`PREVIEW_BUDGET`] and written down
/// while it renders (`gpu::recovery`): the one way the Catalog and the
/// Fractal Browser make one, on every platform. `None` where there is none
/// to show: it is stopped or waiting (`recovery::standing`), the device
/// was lost under it, or it was put off for something somebody waits for, to
/// be asked for again.
pub async fn render_gallery_preview(device: &Device, queue: &Queue, config: &FractalConfig) -> Option<image::RgbaImage> {
    use crate::gpu::recovery;
    let flight = recovery::start_preview(config)?;
    recovery::simulate_loss_at("preview");
    let mut limit = TimeLimit::new(PREVIEW_BUDGET);
    let image = render_sized(device, queue, config, PREVIEW_SIZE, PREVIEW_SIZE, &mut limit).await;
    if image.is_none() && limit.put_off.get() {
        flight.put_off();
        return None;
    }
    flight.finish(image.is_some());
    image.filter(|_| !crate::gpu::device::lost_pending())
}

/// A gallery preview of `config`: smaller and cheaper than the
/// thumbnail Save Online uploads (`render_thumbnail_async`), which is
/// 512 because the API wants that size.
///
/// Rendered at [`PREVIEW_SIZE`] with [`PREVIEW_ITERATIONS`], and a lit 3D
/// view -- a solid, an escape terrain, a simulation's -- in the Lit tier
/// rather than path traced, which an `Auto` tier would give it (the
/// export's path; 256 samples by default). A simulation still runs its
/// whole step count: its picture is the run at that count.
pub async fn render_preview_async(device: &Device, queue: &Queue, config: &FractalConfig) -> image::RgbaImage {
    render_preview_at_async(device, queue, config, PREVIEW_SIZE).await
}

/// A preview `size` pixels a side: lit as every preview is
/// ([`render_preview_async`]), at the thumbnail's sample density -- the
/// gallery's at 256 ([`PREVIEW_ITERATIONS`]), the server's previews at 512
/// (docs/archive/projects/previews.md).
pub async fn render_preview_at_async(device: &Device, queue: &Queue, config: &FractalConfig, size: u32) -> image::RgbaImage {
    render_preview_sized_async(device, queue, config, size, size).await
}

/// [`render_preview_at_async`] at `width x height`: the server's 1200x630
/// Open Graph images (docs/archive/projects/og-images.md), at the same sample
/// density, so a wider picture is no noisier.
pub async fn render_preview_sized_async(device: &Device, queue: &Queue, config: &FractalConfig, width: u32, height: u32) -> image::RgbaImage {
    render_sized(device, queue, config, width, height, &mut NoProgress).await.unwrap_or_else(|| image::RgbaImage::new(width, height))
}

/// [`render_preview_sized_async`]; `None` where `progress` stopped it.
async fn render_sized<P: RenderProgress>(device: &Device, queue: &Queue, config: &FractalConfig, width: u32, height: u32, progress: &mut P) -> Option<image::RgbaImage> {
    // Not the picture's cost, to the flame governor (`gpu::activity`).
    let _work = crate::gpu::activity::begin();
    let config = preview_config(config);
    let iterations = THUMBNAIL_ITERATIONS * (width as u64 * height as u64) / (THUMBNAIL_SIZE as u64 * THUMBNAIL_SIZE as u64);
    let job = RenderJob::new(&config, width, height).with_iterations(iterations);
    let job = if config.resets_orbits() { job } else { job.with_iterations_per_thread(THUMBNAIL_ITERATIONS_PER_THREAD) };
    Some(match render(device, queue, job, progress).await {
        Ok(output) => image::RgbaImage::from_raw(output.width, output.height, output.rgba_data)
            .unwrap_or_else(|| image::RgbaImage::new(width, height)),
        Err(RenderError::Cancelled) => return None,
        Err(e) => {
            log::error!("Failed to render a preview: {}", e);
            image::RgbaImage::new(width, height)
        }
    })
}

/// `config` as a preview renders it: every 3D view in the Lit tier.
fn preview_config(config: &FractalConfig) -> FractalConfig {
    use crate::config::escape::RenderTier;
    let mut c = config.clone();
    c.escape.solid_tier = RenderTier::Lit;
    c.escape.terrain.tier = RenderTier::Lit;
    c.sim.terrain.tier = RenderTier::Lit;
    c.flame_tier = RenderTier::Lit;
    c
}

/// [`render_preview_async`], waited for.
#[cfg(test)]
pub fn render_preview(device: &Device, queue: &Queue, config: &FractalConfig) -> image::RgbaImage {
    pollster::block_on(render_preview_async(device, queue, config))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A preview is the gallery's size at the thumbnail's density, and
    /// every 3D view in it lit: a solid at `Auto` -- the export's path
    /// tracing -- a path-traced terrain, a simulation's terrain.
    #[test]
    fn a_preview_is_small_and_lit() {
        use crate::config::escape::RenderTier;
        assert_eq!(THUMBNAIL_SIZE, 512, "the API's upload");
        assert_eq!(PREVIEW_SIZE, 256);
        assert_eq!(PREVIEW_ITERATIONS, THUMBNAIL_ITERATIONS / 4);
        let mut c = FractalConfig::default();
        c.escape.solid_tier = RenderTier::Auto;
        c.escape.terrain.tier = RenderTier::PathTraced;
        c.sim.terrain.tier = RenderTier::Auto;
        c.flame_tier = RenderTier::PathTraced;
        let p = preview_config(&c);
        assert_eq!([p.escape.solid_tier, p.escape.terrain.tier, p.sim.terrain.tier, p.flame_tier], [RenderTier::Lit; 4]);
    }

    /// The limit counts waits, a long one for no more than ten seconds.
    #[test]
    fn a_time_limit_counts_no_sleep() {
        let s = std::time::Duration::from_secs;
        let limit = TimeLimit::new(s(25));
        for stopped in [false, false, true] {
            limit.last.set(web_time::Instant::now().checked_sub(s(3600)).unwrap_or_else(web_time::Instant::now));
            if limit.last.get().elapsed() < s(10) {
                return; // a machine up for less than an hour
            }
            assert_eq!(limit.is_cancelled(), stopped);
        }
        assert!(!TimeLimit::new(s(25)).is_cancelled());
    }

    /// A solid's preview renders, at the preview's size, through the lit
    /// tier: drawn, not the black an error leaves.
    #[test]
    fn a_solid_preview_renders_lit() {
        let instance = Instance::new(InstanceDescriptor { backends: Backends::all(), ..InstanceDescriptor::new_without_display_handle() });
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&RequestAdapterOptions::default())) else {
            eprintln!("no GPU adapter; skipping");
            return;
        };
        let Ok((device, queue)) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("preview tests"),
            required_features: adapter.features() & Features::CLEAR_TEXTURE,
            required_limits: adapter.limits(),
            ..Default::default()
        })) else {
            eprintln!("no device; skipping");
            return;
        };
        let mut c = FractalConfig::default();
        c.render_mode = crate::scene::transforms::RenderMode::Escape;
        c.escape.formula = "quaternion_julia_solid".to_string();
        c.escape.solid_tier = crate::config::escape::RenderTier::Auto;
        let image = pollster::block_on(render_preview_async(&device, &queue, &c));
        assert_eq!(image.dimensions(), (PREVIEW_SIZE, PREVIEW_SIZE));
        let drawn = image.pixels().filter(|p| p.0[..3] != [0, 0, 0]).count();
        // The default solid fills about a tenth of its frame; an error
        // leaves none of it.
        assert!(drawn > (PREVIEW_SIZE * PREVIEW_SIZE / 64) as usize, "the solid shows in {drawn} pixels");
        // Out of time, no picture; in time, one.
        let flame = FractalConfig::default();
        let mut within = |limit| pollster::block_on(render_sized(&device, &queue, &flame, 64, 64, &mut TimeLimit::new(limit))).is_some();
        assert!(!within(std::time::Duration::ZERO));
        assert!(within(PREVIEW_BUDGET));
    }
}
