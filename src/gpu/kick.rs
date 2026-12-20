//! **Firefox's late GPU callbacks**, and the kick that hurries them.
//!
//! Firefox's GPU process looks for finished work only when the page
//! submits, or on a timer of 100 ms (`POLL_TIME_MS` in its
//! `WebGPUParent.cpp`). A done callback, a buffer map or a canvas present
//! whose work finishes after the submit that queued it therefore waits
//! for the timer: measured by others, a trivial readback took 100 ms
//! where Chrome took under 2, and an animation whose frames outlast a
//! refresh ran at about 20 fps in bursts. Here the quality governor read
//! the editor's frame intervals as a GPU too slow for 60 fps, and the
//! renderer module's pacer read the wait as a fixed cost of every frame
//! (session/pace.rs), so the live previews got a fraction of Chrome's
//! samples.
//!
//! A submit ends with a poll of the device, so while the app waits on the
//! GPU this submits an empty batch (`queue.submit([])`) on a timer, at
//! gaps doubling from [`START_MS`] to [`CAP_MS`]: a finished frame is
//! noticed within a few milliseconds. Two kinds of waiting:
//!
//! - [`after_submit`]: the editor, after each frame's present, until the
//!   queue's done callback for everything submitted so far lands;
//! - [`hold`]: a guard, kicking while it lives -- a live session's frame
//!   (the renderer module's previews) and `gpu::settled`.
//!
//! Firefox only (its user agent): Chrome and Safari answer without it,
//! and Chrome's performance is not to be put at risk for a cost others
//! measured as nothing. Outside a browser everything here is a no-op.

#[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
mod web {
    use std::cell::{Cell, RefCell};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    /// The first gap after a wait begins, and the longest. A browser
    /// clamps nested timers to about 4 ms anyway.
    pub const START_MS: f64 = 0.5;
    pub const CAP_MS: f64 = 4.0;

    #[derive(Default)]
    struct State {
        queue: Option<wgpu::Queue>,
        /// Live [`super::Hold`]s.
        holds: u32,
        /// Done callbacks registered by `after_submit` and not yet landed.
        waits: u32,
        /// A timer is scheduled.
        ticking: bool,
        /// The next gap, ms.
        gap: f64,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::new(State::default());
        static FIREFOX: Cell<Option<bool>> = const { Cell::new(None) };
    }

    /// Whether this is Firefox: its user agent, in a page or a worker.
    pub fn needed() -> bool {
        FIREFOX.with(|f| {
            if let Some(v) = f.get() {
                return v;
            }
            let ua = js_sys::Reflect::get(&js_sys::global(), &"navigator".into())
                .and_then(|n| js_sys::Reflect::get(&n, &"userAgent".into()))
                .ok()
                .and_then(|u| u.as_string())
                .unwrap_or_default();
            let v = ua.contains("Firefox/");
            f.set(Some(v));
            v
        })
    }

    /// A new wait: the queue to kick, and the gap back to its start.
    pub fn begin(queue: &wgpu::Queue, wait: bool) {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.queue = Some(queue.clone());
            if wait {
                s.waits += 1;
            } else {
                s.holds += 1;
            }
            s.gap = START_MS;
        });
        if wait {
            queue.on_submitted_work_done(|| {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    s.waits = s.waits.saturating_sub(1);
                });
            });
        }
        ensure_ticking();
    }

    pub fn release() {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.holds = s.holds.saturating_sub(1);
        });
    }

    fn ensure_ticking() {
        let gap = STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.ticking || s.holds + s.waits == 0 {
                return None;
            }
            s.ticking = true;
            Some(s.gap)
        });
        if let Some(gap) = gap {
            schedule(gap);
        }
    }

    fn tick() {
        let queue = STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.holds + s.waits == 0 {
                s.ticking = false;
                return None;
            }
            let gap = s.gap;
            s.gap = (gap * 2.0).min(CAP_MS);
            s.queue.clone().map(|q| (q, s.gap))
        });
        let Some((queue, gap)) = queue else { return };
        // The borrow is released: a submit runs no callback synchronously,
        // but nothing here should rely on that.
        queue.submit(std::iter::empty());
        schedule(gap);
    }

    /// `tick` after `ms`, by the global `setTimeout` (a page's or a
    /// worker's: the renderer module may run in either).
    fn schedule(ms: f64) {
        let global = js_sys::global();
        let set_timeout = js_sys::Reflect::get(&global, &"setTimeout".into())
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok());
        let Some(set_timeout) = set_timeout else {
            STATE.with(|s| s.borrow_mut().ticking = false);
            return;
        };
        let callback = Closure::once_into_js(tick);
        if set_timeout.call2(&global, &callback, &JsValue::from_f64(ms)).is_err() {
            STATE.with(|s| s.borrow_mut().ticking = false);
        }
    }
}

/// The editor submitted a frame: in Firefox, kick the queue until the
/// GPU has done everything submitted so far.
pub fn after_submit(queue: &wgpu::Queue) {
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    if web::needed() {
        web::begin(queue, true);
    }
    #[cfg(not(all(target_arch = "wasm32", not(target_os = "wasi"))))]
    let _ = queue;
}

/// Kicking while it lives ([`hold`]).
#[must_use = "the kicking stops when the guard drops"]
pub struct Hold {
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    active: bool,
}

/// In Firefox, kick the queue until the returned guard drops: for an
/// async wait on the GPU (a session's frame, `gpu::settled`).
pub fn hold(queue: &wgpu::Queue) -> Hold {
    #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
    {
        let active = web::needed();
        if active {
            web::begin(queue, false);
        }
        Hold { active }
    }
    #[cfg(not(all(target_arch = "wasm32", not(target_os = "wasi"))))]
    {
        let _ = queue;
        Hold {}
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        #[cfg(all(target_arch = "wasm32", not(target_os = "wasi")))]
        if self.active {
            web::release();
        }
    }
}
