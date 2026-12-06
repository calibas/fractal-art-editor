//! fae-render — the Endless Gallery's renderer.
//!
//! One call: a `FractalConfig` JSON string (exactly what the script
//! module's `config_json` field carries, or any `.fflame` file) plus
//! dimensions and an iteration budget, out come raw RGBA pixels for
//! `canvas.putImageData`. Internally this is the main crate's unified
//! headless render path, unchanged.
//!
//! Device lifecycle: **one device and one renderer, reused across
//! tiles.** This was per-render once, destroying the device each time,
//! and that is what a real gallery scroll exhausted — reported as
//! `requestDevice` itself failing with "Not enough memory left".
//!
//! The reason is specific to WebGPU: wgpu implements `Drop` for
//! `WebBuffer` and `WebTexture` as a **no-op**, so a finished renderer's
//! GPU memory survives until the JS garbage collector collects the
//! wrappers. `device.destroy()` is the only synchronous reclamation, and
//! it can only sweep a whole device — so a device per tile made
//! reclamation a race against the scroll, and the scroll won.
//!
//! Reuse removes the garbage rather than sweeping it faster.
//! `load_config` is a full reset point (transforms, variation params,
//! palette size, accumulation), so a new config needs no new renderer;
//! only a size change does, and that branch destroys the old one
//! explicitly. The shader cache surviving is a real bonus: consecutive
//! seeds of one generator usually share a variation set, so the compile
//! amortizes across the hallway.
//!
//! The same rule extends below the renderer: the per-render readback
//! staging buffer is persistent in `FlameRenderer` (grow-only,
//! re-mapped each read), and the effect chain in `render_with` is only
//! built when an effect is enabled and is destroyed after the pixel
//! read. Steady-state, a render creates **zero** GPU buffers — the
//! client measured 2,137 `createBuffer` calls and zero `destroy()`
//! across 1,000 renders before that, growing without bound because the
//! JS GC feels no GPU-memory pressure.
//!
//! Renders are serial. A second call while one is in flight gets an
//! error rather than sharing the renderer — see `render_impl`. `release()`
//! frees everything for a page that is done.
//!
//! **A render that cannot draw its config fails** rather than drawing
//! something else: a name this build has no engine entry for, or a
//! carried Rhai source that does not compile, is an error naming it (and
//! the source's first error), where it used to render the engine's
//! default (`unknown_names`) -- a Mandelbrot for a broken formula. A GPU
//! validation or out-of-memory error during the render is an error too,
//! caught by error scopes, where it used to come back as a blank image.
//!
//! The device asks for what every device the renderer makes asks for
//! (`fae::gpu::requirements`); `requirements()` publishes it for a page
//! deciding, before the download, whether to offer a live render.
//!
//! **Live sessions** (`Session`, the `session` module) keep a config and
//! its engines between calls and draw a frame at a time. They share the
//! one device with `render()`; each owns its renderers.

pub mod session;

use fae::config::defaults::DEFAULT_EXPORT_ITERATIONS_PER_THREAD;
use fae::config::FractalConfig;
use fae::renderer::compute_kernel::FlameRenderer;
use fae::renderer::render::{render_with, NoProgress, RenderJob};
use std::cell::{Cell, RefCell};

/// The module's one device, its queue, and its maximum 2D texture
/// dimension: shared by `render()` and every session (wgpu's device and
/// queue are handles; a clone is the same device).
#[derive(Clone)]
pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub max_dim: u32,
}

/// The one-off `render()`'s renderer, kept across tiles, with the size it
/// was built for (a dimension change needs a new one, not just
/// `load_config`).
type Live = (FlameRenderer, u32, u32);

/// A slot whose `Drop` deliberately **leaks** what it holds (the device,
/// a renderer on it).
///
/// Dropping a wgpu `Device` reaches into other thread-locals. At thread
/// exit those may already have been destroyed, and the access panics —
/// inside a destructor, which Rust turns into an abort
/// (`STATUS_STACK_BUFFER_OVERRUN`). The native smoke test hit exactly
/// that the moment the device outlived a single call.
///
/// Leaking is the right answer rather than a dodge: this only runs when
/// the thread is ending, which on wasm means the page is being torn down
/// and the whole linear memory plus every GPU resource goes with it.
/// Callers wanting deterministic cleanup have `release()`, which runs
/// while the thread is alive and can drop safely.
struct Leak<T>(RefCell<Option<T>>);

impl<T> Drop for Leak<T> {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.0.try_borrow_mut() {
            std::mem::forget(slot.take());
        }
    }
}

thread_local! {
    static GPU: Leak<Gpu> = const { Leak(RefCell::new(None)) };
    static LIVE: Leak<Live> = const { Leak(RefCell::new(None)) };
    /// A `render()` in flight: the re-entrancy guard (single-threaded by
    /// construction, but `async`: a second call during the first's await
    /// gets a clear error instead of sharing the renderer).
    static RENDERING: Cell<bool> = const { Cell::new(false) };
    /// Live sessions, which keep the device alive through `release()`.
    pub(crate) static SESSIONS: Cell<usize> = const { Cell::new(0) };
}

/// The module's device, made on first use. Created once and kept:
/// creating one per tile is what exhausted the GPU -- wgpu's WebGPU
/// backend implements `Drop` for buffers and textures as a NO-OP, so a
/// finished renderer's memory lives until the JS garbage collector runs,
/// and `device.destroy()` can only sweep a whole device; a scroll of tiles
/// created devices faster than the browser reclaimed them, until
/// `requestDevice` itself failed with "Not enough memory left". Reuse
/// also keeps the shader cache warm.
pub(crate) async fn gpu() -> Result<Gpu, String> {
    if let Some(g) = GPU.with(|c| c.0.borrow().clone()) {
        return Ok(g);
    }
    let (device, queue, max_dim) = create_device(&adapter().await?).await?;
    let g = Gpu { device, queue, max_dim };
    GPU.with(|c| *c.0.borrow_mut() = Some(g.clone()));
    Ok(g)
}

pub struct RenderedTile {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub iterations: u64,
    pub ms: f64,
}

/// The high-performance adapter, or an error saying WebGPU is missing.
async fn adapter() -> Result<wgpu::Adapter, String> {
    let backends = if cfg!(target_arch = "wasm32") {
        wgpu::Backends::BROWSER_WEBGPU
    } else {
        // Native builds exist for the smoke test only.
        wgpu::Backends::PRIMARY
    };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });

    instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        })
        .await
        .map_err(|e| format!("no GPU adapter (WebGPU unavailable?): {e:?}"))
}

/// The device on `adapter`, its queue, and its maximum 2D texture
/// dimension — the ceiling a render must respect.
async fn create_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue, u32), String> {
    // What every device the renderer makes asks for
    // (`fae::gpu::requirements`): the adapter's own buffer and texture
    // sizes, FLOAT32_FILTERABLE where it has it. This module once asked
    // for the downlevel set's 2048 px textures and read its ceiling off
    // the request, refusing a 4096 px render on a GPU with 16384.
    let limits = fae::gpu::requirements::limits(&adapter.limits());
    let required_features =
        fae::gpu::requirements::features(adapter.features(), fae::gpu::requirements::WITHOUT_TIMESTAMPS);

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("Gallery Renderer Device"),
            required_features,
            required_limits: limits,
            memory_hints: wgpu::MemoryHints::Performance,
            experimental_features: Default::default(),
            trace: Default::default(),
        })
        .await
        .map_err(|e| format!("device request failed: {e:?}"))?;
    // The ceiling is what the device was given, never less than asked.
    let max_dim = device.limits().max_texture_dimension_2d;

    // wgpu's default handler PANICS on a validation error. In wasm a
    // panic poisons the module: every later call fails and the page has
    // to reload. This module promises `Result`, so route uncaptured
    // errors to the log and let the render return its own error
    // instead. (Dimensions are checked up front, but a config can be
    // hostile in ways no up-front check enumerates.)
    device.on_uncaptured_error(std::sync::Arc::new(|e| {
        log::error!("wgpu error (render will fail): {e}");
    }));

    Ok((device, queue, max_dim))
}

/// Probe for a usable adapter without rendering — lets a page fail
/// early with a clear message instead of on the first tile. An error
/// where there is no adapter or no device; otherwise what was found, as
/// JSON: `{ ok, adapter: { name, backend, device_type, driver },
/// max_dimension, features: [...], missing: [...], degraded: [...] }`
/// -- `features` the optional ones the device got (WebGPU names),
/// `missing` what the renderer needs and the adapter lacks (then `ok` is
/// false), `degraded` what renders differently without an optional one.
pub async fn probe_impl() -> Result<String, String> {
    use fae::gpu::requirements as req;
    let adapter = adapter().await?;
    let info = adapter.get_info();
    let missing = req::missing(&adapter.limits());
    let (device, _queue, max_dim) = create_device(&adapter).await?;
    let features = device.features();
    device.destroy();
    let present: Vec<&str> = req::WITHOUT_TIMESTAMPS.iter().filter(|o| features.contains(o.feature)).map(|o| o.web_name).collect();
    let report = serde_json::json!({
        "ok": missing.is_empty(),
        "adapter": {
            "name": info.name,
            "backend": format!("{:?}", info.backend),
            "device_type": format!("{:?}", info.device_type),
            "driver": info.driver,
        },
        "max_dimension": max_dim,
        "features": present,
        "missing": missing,
        "degraded": req::degraded(features, req::WITHOUT_TIMESTAMPS),
    });
    Ok(report.to_string())
}

/// `animation_info(anim_json)`: an animation's description, `{ duration,
/// loop_mode, fps, tracks: [{ target, kind }], warnings }`, the warnings
/// what a render of it cannot give (an audio signal), with no GPU.
pub fn animation_info_impl(anim_json: &str) -> Result<String, String> {
    let animation = fae::animation::Animation::from_json(anim_json).map_err(|e| format!("the animation did not parse: {e}"))?;
    let base = animation.base_config.clone().unwrap_or_default();
    let source = fae::animation::frames::FrameSource::new(&animation, base, fae::session::DEFAULT_FPS, &std::collections::HashMap::new());
    Ok(fae::session::animation_info_of(&animation, fae::session::DEFAULT_FPS, &source.warnings).to_string())
}

/// `animation_config(anim_json, base_json?, t)`: the config an animation
/// gives at `t` seconds, over `base_json` or the base it embeds
/// (docs/archive/projects/session-animation.md), with no GPU. JSON: `{ config,
/// warnings }`, the config as a file holds it.
pub fn animation_config_impl(anim_json: &str, base_json: Option<&str>, t: f64) -> Result<String, String> {
    let animation = fae::animation::Animation::from_json(anim_json).map_err(|e| format!("the animation did not parse: {e}"))?;
    let base = match base_json {
        Some(json) => fae::config::FractalConfig::from_json(json).map_err(|e| format!("the config did not parse: {e}"))?,
        None => animation.base_config.clone().ok_or("the animation embeds no base config; pass one")?,
    };
    let mut source = fae::animation::frames::FrameSource::new(&animation, base, 30, &std::collections::HashMap::new());
    let config = source.config_at_time(if t.is_finite() { t.max(0.0) } else { 0.0 });
    let config: serde_json::Value = serde_json::from_str(&config.to_json().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(serde_json::json!({ "config": config, "warnings": source.warnings }).to_string())
}

/// Check a Rhai source of a GPU kind as the Formula Editor does before
/// Use, needing no GPU (`fae::storage::library::compile_json_gpu`): a
/// generator, modifier or track is the script module's to check, which
/// keeps the script host out of this module.
pub fn compile_impl(kind: &str, source: &str) -> String {
    fae::storage::library::compile_json_gpu(kind, source)
}

/// One `INFO` field written into a source (`fae::storage::library::set_info_json`).
pub fn set_info_impl(source: &str, key: &str, value_json: &str) -> Result<String, String> {
    fae::storage::library::set_info_json(source, key, value_json)
}

/// What the renderer asks of a GPU, as JSON in WebGPU's names, needing
/// no GPU: for a page's own check before it downloads this module
/// (`fae::gpu::requirements::requirements_json`).
pub fn requirements_impl() -> String {
    fae::gpu::requirements::requirements_json(fae::gpu::requirements::WITHOUT_TIMESTAMPS).to_string()
}

/// Upper bound on a single render's chaos-game budget.
///
/// A config carries its own `max_iterations`, and a config is a
/// shareable artifact — one asking for 5e11 ground for 90 seconds and
/// was still going when killed, which in a browser is a frozen tab or a
/// GPU reset. 8e9 is far above any sensible tile (the gallery uses 3e7)
/// while keeping a hostile file to seconds rather than forever.
const MAX_RENDER_ITERATIONS: u64 = 8_000_000_000;

/// Iterations-per-thread bounds. ipt is how many iterations each GPU
/// thread runs in ONE dispatch. Orbits persist between dispatches, so it
/// slices the budget rather than capping how deep an orbit gets — but
/// an unbounded value still turns a single dispatch into a
/// browser-watchdog-length stall the same way an unbounded iteration
/// budget would. Mirrors the CLI's documented range.
const MIN_ITERATIONS_PER_THREAD: u32 = 64;
const MAX_ITERATIONS_PER_THREAD: u32 = 16384;

pub async fn render_impl(
    config_json: &str,
    width: u32,
    height: u32,
    target_iterations: Option<u64>,
    iterations_per_thread: Option<u32>,
) -> Result<RenderedTile, String> {
    if width == 0 || height == 0 {
        return Err("width and height must be nonzero".into());
    }
    let mut config = FractalConfig::from_json(config_json)
        .map_err(|e| format!("config did not parse: {e}"))?;

    // A name the engines would replace with their default -- one this
    // build lacks, or a carried source that does not compile -- is not
    // this config's picture: refused, as the CLI refuses it, with the
    // source's first error. Needs no GPU, so it comes first.
    let unknown = fae::renderer::render::unknown_names(&config);
    if !unknown.is_empty() {
        return Err(format!("this config cannot be drawn: no {}", unknown.join(", no ")));
    }

    config.max_iterations = config.max_iterations.min(MAX_RENDER_ITERATIONS);
    let iters = target_iterations.map(|i| i.min(MAX_RENDER_ITERATIONS));

    if RENDERING.with(|r| r.replace(true)) {
        return Err("a render is already in flight — this module renders one tile at a time; await the previous call".into());
    }
    let outcome = render_guarded(&config, width, height, iters, iterations_per_thread).await;
    RENDERING.with(|r| r.set(false));
    outcome
}

async fn render_guarded(
    config: &FractalConfig,
    width: u32,
    height: u32,
    iters: Option<u64>,
    iterations_per_thread: Option<u32>,
) -> Result<RenderedTile, String> {
    let gpu = gpu().await?;
    // The renderer out of its slot for the duration, back on every path.
    // The borrow is released before the `await`, because holding a
    // `RefCell` borrow across a yield point is how a single-threaded async
    // runtime deadlocks itself.
    let mut live = LIVE.with(|l| l.0.borrow_mut().take());

    // The CLI's and Python's default when the caller names none, so a
    // tile matches their pictures pixel for pixel.
    let ipt = iterations_per_thread
        .unwrap_or(DEFAULT_EXPORT_ITERATIONS_PER_THREAD)
        .clamp(MIN_ITERATIONS_PER_THREAD, MAX_ITERATIONS_PER_THREAD);

    // A validation or out-of-memory error anywhere in the render -- a
    // shader that does not compile, a buffer past a limit -- is this
    // render's error, not a log line beside a blank image. Popped in the
    // reverse order of pushing.
    let oom = gpu.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let outcome = render_with_live(&gpu, &mut live, config, width, height, iters, ipt).await;
    let gpu_error = match validation.pop().await {
        Some(e) => Some(e),
        None => oom.pop().await,
    };

    LIVE.with(|l| *l.0.borrow_mut() = live);
    match (gpu_error, outcome) {
        (Some(e), Err(render)) => Err(format!("the GPU refused the render: {e} ({render})")),
        (Some(e), Ok(_)) => Err(format!("the GPU refused the render: {e}")),
        (None, outcome) => outcome,
    }
}

async fn render_with_live(
    gpu: &Gpu,
    live: &mut Option<Live>,
    config: &FractalConfig,
    width: u32,
    height: u32,
    target_iterations: Option<u64>,
    iterations_per_thread: u32,
) -> Result<RenderedTile, String> {
    // Build the renderer on first use, or resize it if the tile geometry
    // changed. `load_config` is a full reset for everything else —
    // transforms, variation params, palette size, accumulation — so the
    // renderer does not need to have been built for THIS config, only
    // for this size.
    if width > gpu.max_dim || height > gpu.max_dim {
        return Err(format!(
            "{width}x{height} exceeds this device's maximum texture dimension of {}",
            gpu.max_dim
        ));
    }

    let needs_new = match &*live {
        None => true,
        Some((_, w, h)) => *w != width || *h != height,
    };
    if needs_new {
        if let Some((old, _, _)) = live.take() {
            // Explicit, because dropping frees nothing on WebGPU.
            old.destroy();
        }
        let renderer = FlameRenderer::with_palette_size(
            &gpu.device,
            &gpu.queue,
            wgpu::TextureFormat::Rgba8Unorm,
            width,
            height,
            &config.flame,
            config.palette_size,
        );
        *live = Some((renderer, width, height));
    }

    let (renderer, _, _) = live.as_mut().ok_or("no renderer")?;

    let mut job = RenderJob::new(config, width, height);
    if let Some(iters) = target_iterations {
        job = job.with_iterations(iters);
    }
    job = job.with_iterations_per_thread(iterations_per_thread);

    let out = render_with(renderer, &gpu.device, &gpu.queue, job, &mut NoProgress)
        .await
        .map_err(|e| e.to_string())?;

    Ok(RenderedTile {
        pixels: out.rgba_data,
        width: out.width,
        height: out.height,
        iterations: out.total_iterations,
        ms: out.render_time_ms,
    })
}

/// Release the one-off renderer, and the device when no session is alive.
///
/// Optional — the module works without it — but a page that is done
/// rendering (navigating away, closing the gallery) can free the GPU
/// memory immediately rather than waiting for the JS garbage collector
/// to notice the wrappers. A live session keeps the device: its `free()`
/// is how a page lets go of one.
pub fn release_impl() {
    if let Some((renderer, _, _)) = LIVE.with(|l| l.0.borrow_mut().take()) {
        renderer.destroy();
    }
    if SESSIONS.with(Cell::get) == 0 {
        if let Some(g) = GPU.with(|c| c.0.borrow_mut().take()) {
            g.device.destroy();
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(start)]
    pub fn start() {
        console_error_panic_hook::set_once();
        // Errors to the console from the start (a GPU error outside a
        // render's scopes, a source that did not compile); more with
        // `set_log_level`.
        if console_log::init_with_level(log::Level::Trace).is_ok() {
            log::set_max_level(log::LevelFilter::Error);
        }
    }

    /// How much the module logs to the console: "off", "error" (the
    /// default), "warn" (a source that did not compile, with every
    /// diagnostic), "info", "debug" or "trace".
    #[wasm_bindgen]
    pub fn set_log_level(level: &str) -> Result<(), JsValue> {
        let filter = match level.to_ascii_lowercase().as_str() {
            "off" => log::LevelFilter::Off,
            "error" => log::LevelFilter::Error,
            "warn" => log::LevelFilter::Warn,
            "info" => log::LevelFilter::Info,
            "debug" => log::LevelFilter::Debug,
            "trace" => log::LevelFilter::Trace,
            other => return Err(JsValue::from_str(&format!("unknown log level `{other}`: off, error, warn, info, debug or trace"))),
        };
        log::set_max_level(filter);
        Ok(())
    }

    /// Check a Rhai source as the desktop Formula Editor does before
    /// Use, without rendering: `kind` the API's name for it
    /// ("formula", "coloring", "field", "field_coloring", "solid",
    /// "sim_model", "sim_coloring", "variation", "effect"), or "" to read
    /// it from the source. JSON: `{ ok, kind, title, errors: [{ line,
    /// column, message, stage }], warnings, parameters, category?, meta }`
    /// -- `parameters` in the API's shape, what a script published from
    /// the source carries; `meta` what the source says about itself, `{
    /// kind, id, name, title, description, authors, category, flags }`, a
    /// label a string or `{ locale: text }` (docs/projects/script-metadata.md).
    /// A generator, modifier or track is the script module's `compile()`
    /// (this module does not carry the script host): here it is a
    /// `"kind"` error.
    #[wasm_bindgen]
    pub fn compile(kind: &str, source: &str) -> String {
        crate::compile_impl(kind, source)
    }

    /// The source with one `INFO` field set, the rest as written: `key`
    /// one of `name`, `title`, `description`, `authors`, `author`, `id`,
    /// `category`; `value_json` a string, a list of strings, an object of
    /// locale to string, or `null` to remove it. A page's metadata fields
    /// edit the script itself this way (the `.rhai` file is the whole
    /// script). An error for a value it cannot write, or a handle that is
    /// not one.
    #[wasm_bindgen]
    pub fn set_info(source: &str, key: &str, value_json: &str) -> Result<String, JsValue> {
        crate::set_info_impl(source, key, value_json).map_err(|e| JsValue::from_str(&e))
    }

    /// An animation's description (an `.anim` JSON): `{ duration,
    /// loop_mode, fps, tracks: [{ target, kind }], warnings }`. Needs no GPU.
    #[wasm_bindgen]
    pub fn animation_info(anim_json: &str) -> Result<String, JsValue> {
        crate::animation_info_impl(anim_json).map_err(|e| JsValue::from_str(&e))
    }

    /// The config an animation (an `.anim` JSON) gives at `t` seconds, over
    /// `base_json` or the base it embeds. Needs no GPU. JSON: `{ config,
    /// warnings }`.
    #[wasm_bindgen]
    pub fn animation_config(anim_json: &str, base_json: Option<String>, t: f64) -> Result<String, JsValue> {
        crate::animation_config_impl(anim_json, base_json.as_deref(), t).map_err(|e| JsValue::from_str(&e))
    }

    /// What the renderer asks of a GPU, as JSON in WebGPU's names
    /// (`{ api, features: { required, optional: [{ name, without }] },
    /// limits: {...} }`). Needs no GPU: a page's check before it offers a
    /// live render.
    #[wasm_bindgen]
    pub fn requirements() -> String {
        crate::requirements_impl()
    }

    /// A live canvas's session (docs/archive/projects/live-session.md): a config
    /// kept between calls, edited by key (`set`, `get`, `describe`,
    /// `keys`) and by pointer gesture, drawn a frame at a time. Several
    /// share the module's device; `free()` (wasm-bindgen's) releases this
    /// one's GPU memory at once. Every method throws rather than traps.
    #[wasm_bindgen]
    pub struct Session {
        core: std::rc::Rc<crate::session::SessionCore>,
    }

    fn js(e: String) -> JsValue {
        JsValue::from_str(&e)
    }

    #[wasm_bindgen]
    impl Session {
        /// A session on a config's JSON; throws for a config this build
        /// cannot draw, as `render()` refuses one.
        #[wasm_bindgen(constructor)]
        pub fn new(config_json: &str) -> Result<Session, JsValue> {
            crate::session::SessionCore::new(config_json).map(|core| Session { core }).map_err(js)
        }

        /// Set a key (a track name such as "Escape.MaxIter", or a file
        /// field name) to a JSON value. JSON: `{ changed: [{ key, value }],
        /// keys_changed }` -- `keys_changed` when the controls to show
        /// moved (a formula picked).
        pub fn set(&self, key: &str, value_json: &str) -> Result<String, JsValue> {
            self.core.set(key, value_json).map_err(js)
        }

        /// A key's value now, as JSON.
        pub fn get(&self, key: &str) -> Result<String, JsValue> {
            self.core.get(key).map_err(js)
        }

        /// What a key holds, as JSON: `{ type, key, label, default?, min?,
        /// max?, options?, angle? }`.
        pub fn describe(&self, key: &str) -> Result<String, JsValue> {
            self.core.describe(key).map_err(js)
        }

        /// The controls and parameters this config has: `[{ key, group,
        /// label }]`.
        pub fn keys(&self) -> Result<String, JsValue> {
            self.core.keys().map_err(js)
        }

        /// A pointer gesture in canvas pixels (`pan`, `zoom`, `turn`,
        /// `pinch`, `reset`; see the module's README). JSON as `set`.
        pub fn gesture(&self, event_json: &str) -> Result<String, JsValue> {
            self.core.gesture(event_json).map_err(js)
        }

        /// The whole config, as a file holds it.
        pub fn config_json(&self) -> Result<String, JsValue> {
            self.core.config_json().map_err(js)
        }

        /// An animation (an `.anim` JSON) over the config, which becomes its
        /// base, at time zero; `null` takes it off. `fps` (30 by default) is
        /// the frame grid temporal effects and a simulation's frames count
        /// in. JSON: `{ duration, loop_mode, fps, tracks: [{ target, kind
        /// }], warnings }`. A frame then draws the base with the tracks at
        /// the session's time; `set` edits the base (a key a track writes
        /// answers `overridden`), and `keys()`/`describe()` mark animated
        /// keys `animated: true`.
        pub fn set_animation(&self, anim_json: Option<String>, fps: Option<u32>) -> Result<String, JsValue> {
            self.core.set_animation(anim_json.as_deref(), fps).map_err(js)
        }

        /// The animation at `t` seconds (wrapped by its loop mode), from the
        /// next frame. While the time keeps moving, frames are previews, as
        /// during an edit; when it rests, the picture refines.
        pub fn set_time(&self, t: f64) -> Result<(), JsValue> {
            self.core.set_time(t).map_err(js)
        }

        /// Motion blur on or off, over the animation's own setting (its
        /// `motion_blur`: a shutter and a number of moments). At rest the
        /// picture becomes the mean over the shutter -- a flame, an escape
        /// picture, a terrain; not yet a 2D simulation or a path-traced
        /// solid -- at that many times the work; previews are sharp.
        pub fn set_motion_blur(&self, on: bool) -> Result<(), JsValue> {
            self.core.set_motion_blur(on).map_err(js)
        }

        /// The animation's time, or undefined without one.
        pub fn time(&self) -> Result<Option<f64>, JsValue> {
            self.core.time().map_err(js)
        }

        /// A Rhai script being edited, in place of the one of its kind the
        /// config runs (a formula, colouring, field, solid, variation,
        /// effect, simulation model or colouring), from the next frame.
        /// JSON, as `compile()`: `{ ok, errors: [{ line, column, message,
        /// stage }], parameters? }`; with errors the config is left as it
        /// was, so the last good version keeps drawing. `id_minted` when a
        /// variation or effect without an id of its own (a copy of a
        /// built-in's twin) was given one -- the same at every call of the
        /// session -- to write into the copy. Throws for a source with no
        /// picture of its own, or one this config has nothing to put in
        /// place of.
        pub fn set_source(&self, source: &str) -> Result<String, JsValue> {
            self.core.set_source(source).map_err(js)
        }

        /// When a flame counts as converged: `{ samples_per_pixel }`,
        /// `{ iterations }`, or `null` for automatic.
        pub fn set_target(&self, target_json: &str) -> Result<(), JsValue> {
            self.core.set_target(target_json).map_err(js)
        }

        /// A flame's iterations a thread, as the app's Iterations per
        /// Thread: 64-16384 (clamped; 256 to begin with), from the next
        /// frame, previews too. Orbits persist across dispatches, so it
        /// slices a frame's work rather than changing the picture: the
        /// work still follows the frame budget, in fewer, longer
        /// dispatches -- at least one a frame, so past 1024 a preview's
        /// least work is one dispatch of the setting.
        pub fn set_iterations_per_thread(&self, n: u32) -> Result<(), JsValue> {
            self.core.set_iterations_per_thread(n).map_err(js)
        }

        pub fn iterations_per_thread(&self) -> Result<u32, JsValue> {
            self.core.iterations_per_thread().map_err(js)
        }

        /// A simulation starts over from its seed at the next frame.
        pub fn reseed(&self) -> Result<(), JsValue> {
            self.core.reseed().map_err(js)
        }

        /// Hold a simulation: frames still colour, tone and follow edits
        /// (so keep calling `frame()`), but take no steps. Let go at its
        /// step cap, a run goes on past it until the cap changes.
        pub fn set_paused(&self, paused: bool) -> Result<(), JsValue> {
            self.core.set_paused(paused).map_err(js)
        }

        /// Whether the simulation is held.
        pub fn paused(&self) -> Result<bool, JsValue> {
            self.core.paused().map_err(js)
        }

        /// One frame at `width x height` within about `budget_ms` (default
        /// 25): a Promise of a `FrameResult`. Edits made while it is in
        /// flight apply to the next frame.
        pub fn frame(&self, width: u32, height: u32, budget_ms: Option<f64>) -> js_sys::Promise {
            let core = self.core.clone();
            wasm_bindgen_futures::future_to_promise(async move {
                core.frame(width, height, budget_ms.unwrap_or(25.0)).await.map(|inner| JsValue::from(FrameResult { inner })).map_err(js)
            })
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            self.core.free();
        }
    }

    /// A session's frame: RGBA8 `pixels` as `render()` returns them, and
    /// where the session is.
    #[wasm_bindgen]
    pub struct FrameResult {
        inner: fae::session::FrameOut,
    }

    #[wasm_bindgen]
    impl FrameResult {
        #[wasm_bindgen(getter)]
        pub fn pixels(&self) -> js_sys::Uint8Array {
            js_sys::Uint8Array::from(&self.inner.pixels[..])
        }
        #[wasm_bindgen(getter)]
        pub fn width(&self) -> u32 {
            self.inner.width
        }
        #[wasm_bindgen(getter)]
        pub fn height(&self) -> u32 {
            self.inner.height
        }
        /// Nothing more to add until the next edit: stop calling.
        #[wasm_bindgen(getter)]
        pub fn converged(&self) -> bool {
            self.inner.converged
        }
        /// 0..1 where it is known.
        #[wasm_bindgen(getter)]
        pub fn progress(&self) -> Option<f64> {
            self.inner.progress
        }
        /// This frame started a new picture.
        #[wasm_bindgen(getter)]
        pub fn restarted(&self) -> bool {
            self.inner.restarted
        }
        /// A flame's samples so far.
        #[wasm_bindgen(getter)]
        pub fn iterations(&self) -> Option<f64> {
            self.inner.iterations.map(|i| i as f64)
        }
        /// A simulation's step drawn.
        #[wasm_bindgen(getter)]
        pub fn step(&self) -> Option<u32> {
            self.inner.step
        }
        /// A simulation: the steps this frame ran. Fewer than its steps a
        /// frame when they do not fit the frame even on the coarsest grid
        /// (the run then plays slower than asked).
        #[wasm_bindgen(getter)]
        pub fn steps_run(&self) -> Option<u32> {
            self.inner.steps_run
        }
        /// A simulation held by `set_paused`.
        #[wasm_bindgen(getter)]
        pub fn paused(&self) -> bool {
            self.inner.paused
        }
        /// A quick frame drawn while edits come in (within 100 ms of the
        /// last): a flame's samples of this frame alone (the edited view
        /// whole), an escape picture a pixel in each 2x2 block (a quarter
        /// of the work, still rendered in chunks). The full picture
        /// follows once the edits stop. Never `converged`.
        #[wasm_bindgen(getter)]
        pub fn preview(&self) -> bool {
            self.inner.preview
        }
        /// A solid path traced (Path Traced or Auto): its samples so far,
        /// toward the config's `path.samples`.
        #[wasm_bindgen(getter)]
        pub fn samples(&self) -> Option<u32> {
            self.inner.samples
        }
    }

    /// A finished tile. `pixels` is RGBA8, `width * height * 4` bytes —
    /// feed it to `new ImageData(new Uint8ClampedArray(...), w, h)`.
    #[wasm_bindgen]
    pub struct RenderResult {
        inner: crate::RenderedTile,
    }

    #[wasm_bindgen]
    impl RenderResult {
        #[wasm_bindgen(getter)]
        pub fn pixels(&self) -> js_sys::Uint8Array {
            js_sys::Uint8Array::from(&self.inner.pixels[..])
        }
        #[wasm_bindgen(getter)]
        pub fn width(&self) -> u32 {
            self.inner.width
        }
        #[wasm_bindgen(getter)]
        pub fn height(&self) -> u32 {
            self.inner.height
        }
        #[wasm_bindgen(getter)]
        pub fn iterations(&self) -> f64 {
            self.inner.iterations as f64
        }
        #[wasm_bindgen(getter)]
        pub fn ms(&self) -> f64 {
            self.inner.ms
        }
    }

    /// Fail early if WebGPU is unavailable, with a clear message; where
    /// it is, what was found, as JSON (`{ ok, adapter, max_dimension,
    /// features, missing, degraded }`; see `probe_impl`).
    #[wasm_bindgen]
    pub async fn probe() -> Result<String, JsValue> {
        crate::probe_impl().await.map_err(|e| JsValue::from_str(&e))
    }

    /// Render a config. `iterations` caps the chaos-game budget
    /// (defaults to the config's own `max_iterations`).
    /// `iterations_per_thread` is how many iterations each GPU thread
    /// runs per dispatch (default 1024, the CLI's and Python's; clamped
    /// to 64–16384). Orbits
    /// persist across dispatches and burn-in is paid once, so it slices
    /// the budget rather than setting orbit depth: the picture does not
    /// depend on it, though the exact pixels do (each dispatch seeds its
    /// own random streams). Larger means fewer, longer dispatches.
    #[wasm_bindgen]
    pub async fn render(
        config_json: &str,
        width: u32,
        height: u32,
        iterations: Option<f64>,
        iterations_per_thread: Option<u32>,
    ) -> Result<RenderResult, JsValue> {
        let tile = crate::render_impl(
            config_json,
            width,
            height,
            iterations.map(|i| i as u64),
            iterations_per_thread,
        )
        .await
        .map_err(|e| JsValue::from_str(&e))?;
        Ok(RenderResult { inner: tile })
    }

    /// Release the GPU device and everything on it.
    ///
    /// Optional. The module holds one device across tiles, which is what
    /// keeps GPU memory flat during a long scroll; call this when the
    /// page is done rendering (navigating away, closing the gallery) to
    /// free it immediately instead of waiting for the JS garbage
    /// collector to notice. The next `render` transparently builds a new
    /// device, so calling it early costs a device request, not a bug.
    #[wasm_bindgen]
    pub fn release() {
        crate::release_impl();
    }
}
