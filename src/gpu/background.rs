//! **GPU work off the window's thread** (docs/archive/projects/preview-thread.md):
//! a gallery's previews, the Start panel's looks at random pictures, a
//! texture, an upload's thumbnail.
//!
//! - **On the desktop** a thread does it, in turn, on a GPU device of its
//!   own (textures on another, as one can take minutes): the window waits
//!   neither for a render nor for a shader's compile, and wgpu's locks are
//!   not shared with it. What somebody is waiting for
//!   ([`Order::First`]) goes before what a gallery fills in. The device is
//!   made when first needed, made again after it was lost, and dropped when
//!   idle.
//! - **In a browser** it runs on the page's own device and thread, given
//!   its turn at every wait (`gpu::settled`).
//!
//! Either way the caller holds a [`Landing`] and takes the result from it
//! when it is in; the UI is woken then.
//!
//! What the engines keep process-wide about the render in hand exists twice
//! ([`Sided`]): the window's and the worker's.

use std::sync::{Arc, Mutex};

/// Which waiting work is taken next, and by which thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Asked for by somebody waiting: a search, an upload.
    First,
    /// Filling in: a gallery's previews.
    Later,
    /// A texture: on a thread of its own, which nothing else waits for.
    Texture,
}

/// Work in hand, or done and not yet taken.
pub struct Landing<T>(Arc<Mutex<State<T>>>);

enum State<T> {
    Working,
    /// `None`: no device could be made, or it was lost under the work.
    Done(Option<T>),
    Taken,
}

impl<T> Landing<T> {
    /// The result, once: `None` while it is in hand, `Some(None)` where
    /// there is none to have.
    pub fn take(&self) -> Option<Option<T>> {
        let mut state = self.0.lock().ok()?;
        if !matches!(*state, State::Done(_)) {
            return None;
        }
        match std::mem::replace(&mut *state, State::Taken) {
            State::Done(result) => Some(result),
            _ => None,
        }
    }
}

/// Puts the result in its landing and wakes the UI -- or, dropped with none
/// (the work panicked, or never began), says there is none.
struct Lander<T> {
    to: Arc<Mutex<State<T>>>,
    result: Option<T>,
    wake: Option<Box<dyn FnOnce() + Send>>,
}

impl<T> Lander<T> {
    // WASI runs nothing.
    #[cfg(any(not(target_arch = "wasm32"), browser))]
    fn land(mut self, result: T) {
        self.result = Some(result);
    }
}

impl<T> Drop for Lander<T> {
    fn drop(&mut self) {
        if let Ok(mut state) = self.to.lock() {
            *state = State::Done(self.result.take());
        }
        if let Some(wake) = self.wake.take() {
            wake();
        }
    }
}

fn lander<T>(wake: impl FnOnce() + Send + 'static) -> (Landing<T>, Lander<T>) {
    let state = Arc::new(Mutex::new(State::Working));
    (Landing(state.clone()), Lander { to: state, result: None, wake: Some(Box::new(wake)) })
}

/// A value kept twice, the window's and the background threads': reads and
/// writes go to the side of the thread they are made on.
pub struct Sided<T> {
    window: T,
    worker: T,
}

impl<T> Sided<T> {
    pub const fn new(window: T, worker: T) -> Self {
        Sided { window, worker }
    }
}

impl<T> std::ops::Deref for Sided<T> {
    type Target = T;
    fn deref(&self) -> &T {
        if on_worker() {
            &self.worker
        } else {
            &self.window
        }
    }
}

/// Run `work` on the page's device; `wake` once its result is in.
#[cfg(target_arch = "wasm32")]
pub fn run<T, F, W>(device: &wgpu::Device, queue: &wgpu::Queue, _order: Order, work: F, wake: W) -> Landing<T>
where
    T: 'static,
    F: AsyncFnOnce(wgpu::Device, wgpu::Queue) -> T + 'static,
    W: FnOnce() + Send + 'static,
{
    let (landing, lander) = lander(wake);
    #[cfg(browser)]
    {
        let (device, queue) = (device.clone(), queue.clone());
        wasm_bindgen_futures::spawn_local(async move {
            lander.land(work(device, queue).await);
        });
    }
    // WASI has no executor: there is no result.
    #[cfg(not(browser))]
    {
        let _ = (device, queue, work, lander);
    }
    landing
}

/// Whether this is the worker's thread.
#[cfg(target_arch = "wasm32")]
pub fn on_worker() -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::{device_lost_here, lose_device_for_simulation, on_worker, run, run_and_wait, someone_waits};

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, OnceLock};
    use std::time::Duration;

    /// How long the device is kept with nothing to do.
    const KEPT_IDLE: Duration = Duration::from_secs(30);
    /// How long to wait after a device could not be made.
    const NO_DEVICE_FOR: Duration = Duration::from_secs(30);
    /// The worker's stack: the formula language recurses as deep as the
    /// main thread's 8 MB lets it (`lang`).
    const STACK: usize = 16 << 20;

    type Gpu = (wgpu::Device, wgpu::Queue);
    type Task = Box<dyn FnOnce(&Gpu) + Send>;

    #[derive(Default)]
    struct Waiting {
        first: VecDeque<Task>,
        later: VecDeque<Task>,
    }

    #[derive(Default)]
    struct Queue {
        waiting: Mutex<Waiting>,
        came: Condvar,
    }

    thread_local! {
        /// On the worker's thread: whether its device was lost.
        static LOST: std::cell::RefCell<Option<Arc<AtomicBool>>> = const { std::cell::RefCell::new(None) };
        static ON_WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Whether this is the worker's thread.
    pub fn on_worker() -> bool {
        ON_WORKER.get()
    }

    /// On the worker's thread, whether its device was lost; `None` on any
    /// other.
    pub fn device_lost_here() -> Option<bool> {
        if !on_worker() {
            return None;
        }
        Some(LOST.with_borrow(|l| l.as_ref().is_some_and(|l| l.load(Ordering::Acquire))))
    }

    /// On the worker's thread, its device counts as lost
    /// (`gpu::recovery::simulate_loss_at`); whether this is that thread.
    pub fn lose_device_for_simulation() -> bool {
        LOST.with_borrow(|l| l.as_ref().map(|l| l.store(true, Ordering::Release)));
        on_worker()
    }

    /// Whether work somebody waits for is behind what the worker is doing.
    pub fn someone_waits() -> bool {
        pictures().waiting.lock().is_ok_and(|w| !w.first.is_empty())
    }

    fn started(q: &'static OnceLock<Queue>, name: &str) -> &'static Queue {
        q.get_or_init(|| {
            let thread = std::thread::Builder::new().name(name.into()).stack_size(STACK);
            // It waits in `get_or_init` until this returns.
            if let Err(e) = thread.spawn(move || worker(q.get_or_init(Queue::default))) {
                log::error!("no thread for {name}: {e}");
            }
            Queue::default()
        })
    }

    fn pictures() -> &'static Queue {
        static Q: OnceLock<Queue> = OnceLock::new();
        started(&Q, "previews")
    }

    fn textures() -> &'static Queue {
        static Q: OnceLock<Queue> = OnceLock::new();
        started(&Q, "textures")
    }

    /// Run `work` on the worker's device, on its thread; `wake` once its
    /// result is in. The window's device is not used.
    pub fn run<T, F, W>(_device: &wgpu::Device, _queue: &wgpu::Queue, order: Order, work: F, wake: W) -> Landing<T>
    where
        T: Send + 'static,
        F: AsyncFnOnce(wgpu::Device, wgpu::Queue) -> T + Send + 'static,
        W: FnOnce() + Send + 'static,
    {
        start(order, work, wake)
    }

    fn start<T, F, W>(order: Order, work: F, wake: W) -> Landing<T>
    where
        T: Send + 'static,
        F: AsyncFnOnce(wgpu::Device, wgpu::Queue) -> T + Send + 'static,
        W: FnOnce() + Send + 'static,
    {
        let (landing, lander) = lander(wake);
        let task: Task = Box::new(move |(device, queue)| {
            lander.land(pollster::block_on(work(device.clone(), queue.clone())));
        });
        let q = if order == Order::Texture { textures() } else { pictures() };
        if let Ok(mut w) = q.waiting.lock() {
            match order {
                Order::First => w.first.push_back(task),
                Order::Later | Order::Texture => w.later.push_back(task),
            }
        }
        q.came.notify_one();
        landing
    }

    /// [`run`], waited for: on a thread that is not the window's.
    pub fn run_and_wait<T, F>(order: Order, work: F) -> Option<T>
    where
        T: Send + 'static,
        F: AsyncFnOnce(wgpu::Device, wgpu::Queue) -> T + Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let landing = start(order, work, move || {
            let _ = tx.send(());
        });
        rx.recv().ok()?;
        landing.take().flatten()
    }

    fn worker(q: &'static Queue) {
        ON_WORKER.set(true);
        let mut gpu: Option<Gpu> = None;
        let mut rebuilds = crate::gpu::device::RebuildWatch::default();
        let mut refused: Option<web_time::Instant> = None;
        loop {
            let task = {
                let Ok(mut w) = q.waiting.lock() else { return };
                loop {
                    let next = w.first.pop_front();
                    if let Some(t) = next.or_else(|| w.later.pop_front()) {
                        break Some(t);
                    }
                    if gpu.is_none() {
                        let Ok(woken) = q.came.wait(w) else { return };
                        w = woken;
                        continue;
                    }
                    let Ok((woken, idle)) = q.came.wait_timeout(w, KEPT_IDLE) else { return };
                    w = woken;
                    if idle.timed_out() && w.first.is_empty() && w.later.is_empty() {
                        break None;
                    }
                }
            };
            let Some(task) = task else {
                log::info!("Previews: idle, their GPU device dropped");
                gpu = None;
                continue;
            };
            // The window's device was lost and rebuilt since: this one went
            // with it, or is as well made anew.
            if rebuilds.moved() || device_lost_here() == Some(true) {
                drop_dead(&mut gpu);
            }
            if gpu.is_none() && refused.is_none_or(|t| t.elapsed() > NO_DEVICE_FOR) {
                match make_device() {
                    Ok(made) => (gpu, refused) = (Some(made), None),
                    Err(e) => {
                        log::error!("Previews: no GPU device of their own: {e}");
                        refused = Some(web_time::Instant::now());
                    }
                }
            }
            // Dropped undone: its landing says there is no result.
            let Some(on) = gpu.as_ref() else { continue };
            let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(on)));
            let lost = device_lost_here() == Some(true);
            if let Err(panic) = &ran {
                // A lost device met by a poll is a panic inside wgpu. Any
                // other is a bug, logged with its place by the panic hook;
                // it stops this picture, not the app, and is counted against
                // the picture as a loss is, or it would be drawn for ever.
                let message = crate::gpu::recovery::panic_message(panic.as_ref()).unwrap_or("no message").to_string();
                log::error!("Previews: stopped by a panic: {message}");
            }
            if lost || ran.is_err() {
                crate::gpu::recovery::on_background_loss();
                drop_dead(&mut gpu);
            }
        }
    }

    /// Drop a device that may be dead: wgpu can panic on that too.
    fn drop_dead(gpu: &mut Option<Gpu>) {
        let gpu = gpu.take();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(gpu)));
    }

    fn make_device() -> Result<Gpu, String> {
        let (device, queue) = pollster::block_on(crate::gpu::headless_device())?;
        let lost = Arc::new(AtomicBool::new(false));
        LOST.set(Some(lost.clone()));
        device.on_uncaptured_error(Arc::new(|e| log::error!("wgpu error (a preview will fail): {e}")));
        device.set_device_lost_callback(move |reason, message| {
            // Dropped by us.
            if reason == wgpu::DeviceLostReason::Destroyed {
                return;
            }
            lost.store(true, Ordering::Release);
            log::error!("Previews: their GPU device was lost ({reason:?}): {message}");
            crate::gpu::device::note_gpu_event(&format!("the previews' GPU device was lost ({reason:?}): {message}"));
            // Whose call was in flight on this side: its budget halves.
            crate::escape::renderer::note_device_lost();
        });
        log::info!("Previews: a GPU device of their own");
        Ok((device, queue))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn wait<T>(landing: &Landing<T>) -> Option<T> {
        for _ in 0..6000 {
            if let Some(r) = landing.take() {
                return r;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the work never landed");
    }

    /// Work runs on the worker's thread and device, what somebody waits for
    /// first; a panic costs that work alone; and each side has its own
    /// state.
    #[test]
    fn the_worker_works_in_order_and_survives_a_panic() {
        static STATE: Sided<AtomicU32> = Sided::new(AtomicU32::new(0), AtomicU32::new(0));
        let Ok((device, queue)) = pollster::block_on(crate::gpu::headless_device()) else {
            eprintln!("no GPU adapter; skipping");
            return;
        };
        let _alone = crate::gpu::recovery::STATE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        let order = Arc::new(Mutex::new(Vec::new()));
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let task = |which: Order, name: &'static str| {
            let (order, gate) = (order.clone(), gate.clone());
            run(
                &device,
                &queue,
                which,
                async move |device: wgpu::Device, queue: wgpu::Queue| {
                    drop(gate.lock());
                    order.lock().unwrap().push(name);
                    STATE.fetch_add(1, Ordering::Relaxed);
                    crate::gpu::settled(&device, &queue).await;
                    assert!(name != "bad", "a bug");
                    on_worker()
                },
                || {},
            )
        };
        // The first is in hand while the others queue.
        let running = task(Order::Later, "running");
        std::thread::sleep(std::time::Duration::from_millis(50));
        let (filling, bad, waited) = (task(Order::Later, "filling"), task(Order::Later, "bad"), task(Order::First, "waited"));
        assert!(running.take().is_none(), "still in hand");
        drop(held);
        assert_eq!((wait(&running), wait(&filling), wait(&bad), wait(&waited)), (Some(true), Some(true), None, Some(true)));
        assert!(running.take().is_none(), "taken once");
        let order = order.lock().unwrap().clone();
        assert_eq!(order.last(), Some(&"bad"), "{order:?}");
        assert!(order.iter().position(|n| *n == "waited") < order.iter().position(|n| *n == "filling"), "{order:?}");
        assert_eq!(STATE.load(Ordering::Relaxed), 0, "the worker's count is its own");
        assert_eq!(wait(&task(Order::Later, "after")), Some(true), "it goes on");
    }

    /// **What a preview costs the window's frame**: a stand-in for it, on a
    /// device of its own, has a small job done every 8 ms while the worker
    /// draws every preset's preview; printed, a line a preset, are the
    /// preview's time and how long those jobs took (the middle one, the
    /// slowest twentieth, the slowest). `PREVIEW_ONLY=name` for some, or
    /// `PREVIEW_FORMULAS=a.rhai;b.rhai` for formulas at 20,000 iterations.
    #[test]
    #[ignore]
    fn measure_previews_beside_a_window() {
        let (device, queue) = pollster::block_on(crate::gpu::headless_device()).expect("gpu");
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: 1280, height: 720, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let frame = || {
            let start = std::time::Instant::now();
            let mut enc = device.create_command_encoder(&Default::default());
            enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            queue.submit([enc.finish()]);
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            start.elapsed().as_secs_f64() * 1000.0
        };
        let only = std::env::var("PREVIEW_ONLY").unwrap_or_default();
        println!("{:>8} {:>7} {:>7} {:>7}  preset", "s", "median", "95%", "worst");
        let mut configs = crate::resources::presets::load_embedded_presets().expect("presets");
        if let Ok(files) = std::env::var("PREVIEW_FORMULAS") {
            configs = files
                .split(';')
                .map(|f| {
                    let source = crate::config::escape::CustomSource {
                        dialect: crate::config::escape::CustomDialect::Rhai,
                        entry: String::new(),
                        source: std::fs::read_to_string(f).expect("a formula file"),
                        variations: Vec::new(),
                    };
                    let mut c = crate::config::FractalConfig::default();
                    c.render_mode = crate::scene::transforms::RenderMode::Escape;
                    c.flame.name = f.to_string();
                    c.escape.formula = crate::escape::custom::name_of(crate::lang::EntryKind::Formula, &source);
                    c.escape.custom_formula = Some(source);
                    c.escape.max_iter = 20_000;
                    c
                })
                .collect();
        }
        for config in configs {
            let name = config.flame.name.clone();
            if !name.contains(&only) {
                continue;
            }
            let start = std::time::Instant::now();
            let draw = async move |device: wgpu::Device, queue: wgpu::Queue| crate::renderer::render_preview_async(&device, &queue, &config).await;
            let landing = run(&device, &queue, Order::Later, draw, || {});
            let mut waits = Vec::new();
            while landing.take().is_none() {
                waits.push(frame());
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            waits.sort_by(f64::total_cmp);
            let at = |f: f64| waits[((waits.len() - 1) as f64 * f) as usize];
            println!("{:>8.2} {:>7.1} {:>7.1} {:>7.1}  {name}", start.elapsed().as_secs_f64(), at(0.5), at(0.95), at(1.0));
        }
    }
}
