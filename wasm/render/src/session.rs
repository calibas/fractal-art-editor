//! A live session (`fae::session`; docs/archive/projects/live-session.md): a
//! config kept between calls, edited by key and by gesture, drawn a frame
//! at a time. Several sessions and the one-off `render()` share the
//! module's one device; each session owns its renderers, which `free`
//! releases at once.
//!
//! A session's document and its GPU state are held apart: a frame works
//! from the config as it was when it began, and an edit made while it is
//! in flight -- JavaScript can call `set` while awaiting `frame` -- is
//! recorded for the next. Every method returns an error rather than
//! panicking: a panic would poison the module, every session on the page
//! with it.

use fae::session::{Change, Doc, FrameOut, Frames, Target};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A session, without the JavaScript wrapper (the native tests use it as
/// it is).
pub struct SessionCore {
    doc: RefCell<Doc>,
    /// `None` while a frame is in flight (it holds them).
    frames: RefCell<Option<Frames>>,
    target: Cell<Option<Target>>,
    reseed: Cell<bool>,
    /// A simulation held (`set_paused`), applied at the next frame.
    paused: Cell<bool>,
    iterations_per_thread: Cell<u32>,
    /// The last frame's size, which a gesture is measured against.
    size: Cell<Option<[f32; 2]>>,
    freed: Cell<bool>,
}

fn json(text: &str, what: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(text).map_err(|e| format!("{what} is not JSON: {e}"))
}

impl SessionCore {
    /// A session on `config_json`, refused as `render()` refuses a config
    /// it cannot draw.
    pub fn new(config_json: &str) -> Result<Rc<Self>, String> {
        let doc = Doc::from_json(config_json)?;
        crate::SESSIONS.with(|n| n.set(n.get() + 1));
        Ok(Rc::new(SessionCore {
            doc: RefCell::new(doc),
            frames: RefCell::new(Some(Frames::new())),
            target: Cell::new(None),
            reseed: Cell::new(false),
            paused: Cell::new(false),
            iterations_per_thread: Cell::new(256),
            size: Cell::new(None),
            freed: Cell::new(false),
        }))
    }

    fn live(&self) -> Result<(), String> {
        if self.freed.get() {
            Err("this session has been freed".into())
        } else {
            Ok(())
        }
    }

    fn doc(&self) -> Result<std::cell::RefMut<'_, Doc>, String> {
        self.live()?;
        self.doc.try_borrow_mut().map_err(|_| "this session is busy".to_string())
    }

    /// `set(key, value_json)`: the keys it changed and their values,
    /// `{ changed: [{ key, value }], keys_changed }`.
    pub fn set(&self, key: &str, value_json: &str) -> Result<String, String> {
        let value = json(value_json, "the value")?;
        Ok(self.doc()?.set(key, &value)?.to_json().to_string())
    }

    pub fn get(&self, key: &str) -> Result<String, String> {
        Ok(self.doc()?.get(key)?.to_string())
    }

    pub fn describe(&self, key: &str) -> Result<String, String> {
        Ok(self.doc()?.describe(key)?.to_string())
    }

    pub fn keys(&self) -> Result<String, String> {
        Ok(self.doc()?.keys().to_string())
    }

    /// A pointer gesture (`fae::session::gesture_edit`), measured against
    /// the event's own `w`, `h` or the last frame's size.
    pub fn gesture(&self, event_json: &str) -> Result<String, String> {
        let event = json(event_json, "the gesture")?;
        let size = self.size.get();
        Ok(self.doc()?.gesture(&event, size)?.to_json().to_string())
    }

    pub fn config_json(&self) -> Result<String, String> {
        self.doc()?.config_json()
    }

    /// An animation over the config (its base), or none: its description
    /// as JSON (`fae::session::Doc::set_animation`).
    pub fn set_animation(&self, animation: Option<&str>, fps: Option<u32>) -> Result<String, String> {
        Ok(self.doc()?.set_animation(animation, fps)?.to_string())
    }

    /// Motion blur on or off over the animation's own setting.
    pub fn set_motion_blur(&self, on: bool) -> Result<(), String> {
        self.doc()?.set_motion_blur(on)
    }

    /// The animation at `t` seconds, from the next frame.
    pub fn set_time(&self, t: f64) -> Result<(), String> {
        self.doc()?.set_time(t)
    }

    /// The animation's time (wrapped by its loop mode), if there is one.
    pub fn time(&self) -> Result<Option<f64>, String> {
        Ok(self.doc()?.time())
    }

    /// A script being edited in place of the one of its kind the config
    /// runs (`fae::session::Doc::set_source`): the check's JSON.
    pub fn set_source(&self, source: &str) -> Result<String, String> {
        Ok(self.doc()?.set_source(source)?.to_string())
    }

    /// `{ samples_per_pixel }`, `{ iterations }` or `null` (automatic).
    pub fn set_target(&self, target_json: &str) -> Result<(), String> {
        self.live()?;
        let target = Target::from_json(&json(target_json, "the target")?)?;
        self.target.set(Some(target));
        Ok(())
    }

    pub fn reseed(&self) -> Result<(), String> {
        self.live()?;
        self.reseed.set(true);
        Ok(())
    }

    /// Hold a simulation (frames still colour, tone and follow edits,
    /// but take no steps), or let it go on; let go at its step cap, it
    /// goes on past it. From the next frame.
    pub fn set_paused(&self, paused: bool) -> Result<(), String> {
        self.live()?;
        self.paused.set(paused);
        Ok(())
    }

    pub fn paused(&self) -> Result<bool, String> {
        self.live()?;
        Ok(self.paused.get())
    }

    /// A flame's iterations a thread, 64-16384 (clamped), from the next
    /// frame (`Frames::set_iterations_per_thread`).
    pub fn set_iterations_per_thread(&self, n: u32) -> Result<(), String> {
        self.live()?;
        let (lo, hi) = fae::session::ITERATIONS_PER_THREAD;
        self.iterations_per_thread.set(n.clamp(lo, hi));
        Ok(())
    }

    pub fn iterations_per_thread(&self) -> Result<u32, String> {
        self.live()?;
        Ok(self.iterations_per_thread.get())
    }

    /// One frame at `width x height` within about `budget_ms`.
    pub async fn frame(self: Rc<Self>, width: u32, height: u32, budget_ms: f64) -> Result<FrameOut, String> {
        self.live()?;
        let mut frames = self.frames.borrow_mut().take().ok_or("a frame of this session is already in flight: await it")?;
        if let Some(t) = self.target.take() {
            frames.set_target(t);
        }
        if self.reseed.take() {
            frames.reseed();
        }
        frames.set_paused(self.paused.get());
        frames.set_iterations_per_thread(self.iterations_per_thread.get());
        let (config, change, timeline, moments) = {
            let mut doc = self.doc.borrow_mut();
            (doc.config().clone(), doc.take_change(), doc.timeline_frame(), doc.moments())
        };
        frames.set_timeline(timeline);
        frames.set_moments(moments);
        let outcome = Self::draw(&mut frames, &config, change, width, height, budget_ms).await;
        if outcome.is_err() {
            // What the edits asked is still owed to the next frame.
            self.doc.borrow_mut().require(change.max(Change::Restart));
        } else {
            self.size.set(Some([width as f32, height as f32]));
        }
        if self.freed.get() {
            // Freed while the frame was in flight: its renderers go now.
            frames.destroy();
        } else {
            *self.frames.borrow_mut() = Some(frames);
        }
        outcome
    }

    async fn draw(frames: &mut Frames, config: &fae::config::FractalConfig, change: Change, width: u32, height: u32, budget_ms: f64) -> Result<FrameOut, String> {
        let gpu = crate::gpu().await?;
        if width > gpu.max_dim || height > gpu.max_dim {
            return Err(format!("{width}x{height} exceeds this device's maximum texture dimension of {}", gpu.max_dim));
        }
        // A validation or out-of-memory error during the frame is its
        // error, not a blank picture. Popped in the reverse order.
        let oom = gpu.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let validation = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let outcome = frames.frame(&gpu.device, &gpu.queue, config, change, width, height, budget_ms).await;
        let gpu_error = match validation.pop().await {
            Some(e) => Some(e),
            None => oom.pop().await,
        };
        match (gpu_error, outcome) {
            (Some(e), Err(frame)) => Err(format!("the GPU refused the frame: {e} ({frame})")),
            (Some(e), Ok(_)) => Err(format!("the GPU refused the frame: {e}")),
            (None, outcome) => outcome,
        }
    }

    /// Release the session's GPU memory now. Idempotent; later calls on
    /// it are errors.
    pub fn free(&self) {
        if self.freed.replace(true) {
            return;
        }
        if let Some(mut frames) = self.frames.borrow_mut().take() {
            frames.destroy();
        }
        crate::SESSIONS.with(|n| n.set(n.get().saturating_sub(1)));
    }
}
