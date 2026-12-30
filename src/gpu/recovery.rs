//! **Crash-safe rendering** (docs/archive/projects/crash-safe-rendering.md): what
//! the app does after a lost GPU device, so it does not walk back into it.
//!
//! - **Previews are quarantined.** Before a preview renders, its config's
//!   key is written down ([`begin_preview`], a file in the data directory,
//!   so an abnormal exit leaves it too). If the device is lost while it is
//!   there -- the frame catches the panic and rebuilds, or the process went
//!   down and [`adopt_left_over`] finds it at the next start -- the preview
//!   is quarantined: never rendered again on its own ([`guarded_preview`]
//!   gives a placeholder, which the galleries show but do not cache), until
//!   the user tries it again ([`release`], [`release_all`]). Persisted, so a
//!   restart does not undo it. A preview used to be tried again every time
//!   its row was drawn, and one that crashed made the Catalog unusable (the
//!   user, 2026-12-11).
//! - **The viewport is held.** A loss with no preview in flight was the
//!   viewport's: it draws nothing until the user chooses Render again or
//!   Undo ([`Hold::Viewport`]).
//! - **A loss budget.** A second loss within [`LOSS_WINDOW`] of the last
//!   stops every automatic GPU job -- previews too -- until the user resumes
//!   ([`Hold::All`]): no rebuild loop.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::config::FractalConfig;

/// A second loss this soon after the last stops automatic rendering.
pub const LOSS_WINDOW: std::time::Duration = std::time::Duration::from_secs(120);

/// The preview in flight, written before it renders.
const INFLIGHT_FILE: &str = "gpu_inflight.json";
/// The quarantined previews: `[[key, label], ...]`.
const QUARANTINE_FILE: &str = "gpu_quarantine.json";

/// What is held after a lost device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The viewport draws nothing until Render again or Undo.
    Viewport,
    /// Nothing automatic renders -- the viewport, previews, a playing
    /// animation -- until the user resumes: a second loss within
    /// [`LOSS_WINDOW`].
    All,
}

static HOLD: AtomicU8 = AtomicU8::new(0);

/// What is held now, if anything.
pub fn hold() -> Option<Hold> {
    match HOLD.load(Ordering::Acquire) {
        1 => Some(Hold::Viewport),
        2 => Some(Hold::All),
        _ => None,
    }
}

/// Whether the viewport is to draw nothing this frame.
pub fn viewport_held() -> bool {
    hold().is_some()
}

/// Whether previews are to wait.
pub fn previews_held() -> bool {
    hold() == Some(Hold::All)
}

fn set_hold(h: Option<Hold>) {
    HOLD.store(
        match h {
            None => 0,
            Some(Hold::Viewport) => 1,
            Some(Hold::All) => 2,
        },
        Ordering::Release,
    );
}

/// The user resumes (Render again, Undo, Resume): nothing held.
pub fn resume() {
    set_hold(None);
}

/// A preview's key: its config's text hashed (FNV-1a, 64 bits), so the
/// same picture is the same key in every gallery and across versions.
pub fn preview_key(config: &FractalConfig) -> String {
    let text = config.to_json().unwrap_or_default();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

// The two files, in the data directory -- and in memory under test, so a
// test never touches the user's.
#[cfg(not(test))]
fn store_read(name: &str) -> Option<String> {
    crate::storage::backend::read_file(std::path::Path::new(name)).ok()
}
#[cfg(not(test))]
fn store_write(name: &str, text: Option<&str>) {
    let _ = match text {
        Some(t) => crate::storage::backend::write_file(std::path::Path::new(name), t),
        None => crate::storage::backend::delete_file(std::path::Path::new(name)),
    };
}
#[cfg(test)]
fn test_store() -> &'static Mutex<std::collections::HashMap<String, String>> {
    static S: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();
    S.get_or_init(Default::default)
}
#[cfg(test)]
fn store_read(name: &str) -> Option<String> {
    test_store().lock().ok()?.get(name).cloned()
}
#[cfg(test)]
fn store_write(name: &str, text: Option<&str>) {
    if let Ok(mut s) = test_store().lock() {
        match text {
            Some(t) => s.insert(name.to_string(), t.to_string()),
            None => s.remove(name),
        };
    }
}

fn quarantine_list() -> &'static Mutex<Vec<(String, String)>> {
    static Q: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
    Q.get_or_init(|| {
        let list = store_read(QUARANTINE_FILE)
            .and_then(|t| serde_json::from_str::<Vec<(String, String)>>(&t).ok())
            .unwrap_or_default();
        Mutex::new(list)
    })
}

fn save_quarantine(list: &[(String, String)]) {
    if list.is_empty() {
        store_write(QUARANTINE_FILE, None);
    } else if let Ok(text) = serde_json::to_string(list) {
        store_write(QUARANTINE_FILE, Some(&text));
    }
}

/// Whether a preview is quarantined.
pub fn is_quarantined(key: &str) -> bool {
    quarantine_list().lock().is_ok_and(|q| q.iter().any(|(k, _)| k == key))
}

/// Quarantine a preview (its key, and a name to show).
pub fn quarantine(key: &str, label: &str) {
    if let Ok(mut q) = quarantine_list().lock() {
        if !q.iter().any(|(k, _)| k == key) {
            log::warn!("GPU: the preview of `{label}` was rendering when the device was lost; it will not be rendered again on its own");
            q.push((key.to_string(), label.to_string()));
            save_quarantine(&q);
        }
    }
}

/// The quarantined previews, (key, name).
pub fn quarantined() -> Vec<(String, String)> {
    quarantine_list().lock().map(|q| q.clone()).unwrap_or_default()
}

static RELEASES: AtomicU32 = AtomicU32::new(0);

/// How many times previews were let out of quarantine: a gallery showing
/// placeholders drops them when this moves, so they are made again.
pub fn releases() -> u32 {
    RELEASES.load(Ordering::Acquire)
}

/// Try a quarantined preview again.
pub fn release(key: &str) {
    if let Ok(mut q) = quarantine_list().lock() {
        q.retain(|(k, _)| k != key);
        save_quarantine(&q);
    }
    RELEASES.fetch_add(1, Ordering::AcqRel);
}

/// Try every quarantined preview again.
pub fn release_all() {
    if let Ok(mut q) = quarantine_list().lock() {
        q.clear();
        save_quarantine(&q);
    }
    RELEASES.fetch_add(1, Ordering::AcqRel);
}

fn inflight() -> &'static Mutex<Option<(String, String)>> {
    static I: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
    I.get_or_init(|| Mutex::new(None))
}

/// A preview is about to render: written down, here and on disk.
pub fn begin_preview(key: &str, label: &str) {
    if let Ok(mut i) = inflight().lock() {
        *i = Some((key.to_string(), label.to_string()));
    }
    if let Ok(text) = serde_json::to_string(&(key, label)) {
        store_write(INFLIGHT_FILE, Some(&text));
    }
}

/// The preview finished: nothing in flight.
pub fn end_preview() {
    if let Ok(mut i) = inflight().lock() {
        *i = None;
    }
    store_write(INFLIGHT_FILE, None);
}

/// The page is closed or reloaded with a preview in flight: not the
/// preview's doing. A tab that hung on it runs no events, so that one is
/// still found at the next start.
#[cfg(target_arch = "wasm32")]
pub fn forget_preview_on_page_hide() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else { return };
    let hide = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(end_preview);
    let _ = window.add_event_listener_with_callback("pagehide", hide.as_ref().unchecked_ref());
    hide.forget();
}

/// The preview in flight, if one is.
pub fn preview_in_flight() -> Option<(String, String)> {
    inflight().lock().ok().and_then(|i| i.clone())
}

/// At startup: a preview left in flight by the last run (it ended while
/// the preview rendered) is quarantined. Whether one was.
pub fn adopt_left_over() -> bool {
    let left = store_read(INFLIGHT_FILE).and_then(|t| serde_json::from_str::<(String, String)>(&t).ok());
    store_write(INFLIGHT_FILE, None);
    match left {
        Some((key, label)) => {
            quarantine(&key, &label);
            true
        }
        None => false,
    }
}

/// A preview of `config` through `render`, unless it is quarantined:
/// `Some` the picture, `None` for a quarantined one (the caller shows
/// [`placeholder`] and does not cache it). In flight while `render` runs,
/// so a loss inside it -- caught by the frame or not -- names it.
pub fn guarded_preview(config: &FractalConfig, render: impl FnOnce(&FractalConfig) -> image::RgbaImage) -> Option<image::RgbaImage> {
    let key = preview_key(config);
    if is_quarantined(&key) {
        return None;
    }
    let label = if config.flame.name.is_empty() { key.clone() } else { config.flame.name.clone() };
    begin_preview(&key, &label);
    simulate_loss_at("preview");
    let image = render(config);
    // The device lost under it without a panic (the callback fired in a
    // poll that returned): the picture is nothing, and the preview stays
    // in flight for the recovery to quarantine.
    if crate::gpu::device::lost_pending() {
        return None;
    }
    end_preview();
    Some(image)
}

/// Whether a panic's message is wgpu's lost device: `Device::poll` raises
/// it as a fatal error ("Error in Device::poll: Parent device is lost").
pub fn message_is_lost_device(message: &str) -> bool {
    message.contains("device is lost")
}

/// A panic's message, when it has one.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
}

/// Whether a caught panic was a lost device: the device-lost flag is up
/// (the callback fires in the same call that then panics), or the message
/// is wgpu's. Anything else is a bug, and is resumed.
pub fn panic_is_lost_device(payload: &(dyn std::any::Any + Send)) -> bool {
    crate::gpu::device::lost_pending() || panic_message(payload).is_some_and(message_is_lost_device)
}

/// Desktop testing: `FAE_SIMULATE_DEVICE_LOSS=<point>[:<count>]` (`point`
/// one of `viewport`, `preview`) makes the first `count` (default 1)
/// passes through that point behave as a driver reset met by a poll --
/// the device-lost flags raised and wgpu's fatal panic -- so the recovery
/// runs without resetting a real driver (never induced on purpose).
#[cfg(not(target_arch = "wasm32"))]
pub fn simulate_loss_at(point: &str) {
    static PLAN: OnceLock<Option<(String, u32)>> = OnceLock::new();
    static FIRED: AtomicU32 = AtomicU32::new(0);
    let plan = PLAN.get_or_init(|| {
        let v = std::env::var("FAE_SIMULATE_DEVICE_LOSS").ok()?;
        let (p, n) = v.split_once(':').unwrap_or((v.as_str(), "1"));
        Some((p.trim().to_string(), n.trim().parse().unwrap_or(1)))
    });
    let Some((p, n)) = plan else { return };
    if p != point || FIRED.fetch_add(1, Ordering::AcqRel) >= *n {
        return;
    }
    crate::gpu::device::raise_lost_for_simulation();
    panic!("Error in Device::poll: Parent device is lost (simulated at the {point}: FAE_SIMULATE_DEVICE_LOSS)");
}

#[cfg(target_arch = "wasm32")]
pub fn simulate_loss_at(_point: &str) {}

/// What a quarantined preview shows: a dark tile crossed by a diagonal
/// band, `size` square.
pub fn placeholder(size: u32) -> image::RgbaImage {
    let mut img = image::RgbaImage::from_pixel(size, size, image::Rgba([28, 28, 32, 255]));
    let band = (size / 12).max(1);
    for y in 0..size {
        for x in 0..size {
            if x.abs_diff(y) < band || x.abs_diff(size - 1 - y) < band {
                img.put_pixel(x, y, image::Rgba([150, 60, 50, 255]));
            }
        }
    }
    img
}

/// What happened, as [`LossPolicy::on_recovered_loss`] decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The preview quarantined, (key, name).
    pub quarantined: Option<(String, String)>,
    pub hold: Option<Hold>,
}

/// The decision after a lost device the app recovered from: what was
/// rendering is quarantined or held, and a second loss within
/// [`LOSS_WINDOW`] holds everything.
#[derive(Default)]
pub struct LossPolicy {
    last: Option<web_time::Instant>,
}

impl LossPolicy {
    /// The device was lost and the GPU context rebuilt, at `now`. The
    /// preview in flight (if any) is quarantined; with none the viewport
    /// is held; a loss within [`LOSS_WINDOW`] of the last holds all.
    pub fn on_recovered_loss(&mut self, now: web_time::Instant) -> Outcome {
        let again = self.last.is_some_and(|t| now.duration_since(t) < LOSS_WINDOW);
        self.last = Some(now);
        let preview = preview_in_flight();
        if let Some((key, label)) = &preview {
            quarantine(key, label);
        }
        end_preview();
        let hold = if again {
            Some(Hold::All)
        } else if preview.is_some() {
            None
        } else {
            Some(Hold::Viewport)
        };
        // Never loosen a hold already standing.
        let hold = match (hold, self::hold()) {
            (_, Some(Hold::All)) | (Some(Hold::All), _) => Some(Hold::All),
            (Some(h), _) => Some(h),
            (None, h) => h,
        };
        set_hold(hold);
        Outcome { quarantined: preview, hold }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// wgpu's fatal poll is a lost device; any other panic is not.
    #[test]
    fn a_lost_device_is_told_from_a_bug() {
        assert!(message_is_lost_device("Error in Device::poll: Parent device is lost"));
        assert!(!message_is_lost_device("index out of bounds: the len is 3 but the index is 3"));
        let p: Box<dyn std::any::Any + Send> = Box::new(String::from("Error in Device::poll: Parent device is lost"));
        assert_eq!(panic_message(p.as_ref()), Some("Error in Device::poll: Parent device is lost"));
        let q: Box<dyn std::any::Any + Send> = Box::new("plain");
        assert_eq!(panic_message(q.as_ref()), Some("plain"));
    }

    /// A preview key is the config's: equal configs one key, a changed one
    /// another; and the placeholder is the size asked.
    #[test]
    fn a_preview_key_is_its_configs() {
        let a = FractalConfig::default();
        let mut b = a.clone();
        assert_eq!(preview_key(&a), preview_key(&b));
        b.flame.name = "other".into();
        assert_ne!(preview_key(&a), preview_key(&b));
        let p = placeholder(64);
        assert_eq!(p.dimensions(), (64, 64));
    }

    /// The whole policy in one test (its state is process-wide): a loss
    /// with a preview in flight quarantines it, persisted and released by
    /// Try again; a loss with none holds the viewport; a second within the
    /// window holds everything, and a later one does not loosen it; a
    /// breadcrumb left by a run that went down quarantines at the start.
    #[test]
    fn the_loss_policy_quarantines_holds_and_budgets() {
        resume();
        release_all();
        let t0 = web_time::Instant::now();
        let mut policy = LossPolicy::default();

        // A preview whose render panics as wgpu's fatal poll does: the
        // panic goes on to the frame's catch, and the preview stays in
        // flight, on disk too.
        let mut config = FractalConfig::default();
        config.flame.name = "crasher".into();
        let key = preview_key(&config);
        let caught = std::panic::catch_unwind(|| {
            guarded_preview(&config, |_| panic!("Error in Device::poll: Parent device is lost (a test)"))
        });
        let payload = caught.expect_err("the panic reaches the frame");
        assert!(panic_message(payload.as_ref()).is_some_and(message_is_lost_device));
        assert_eq!(preview_in_flight(), Some((key.clone(), "crasher".to_string())));
        assert!(store_read(INFLIGHT_FILE).is_some(), "the breadcrumb is on disk");

        // The recovery quarantines it, and holds nothing.
        let out = policy.on_recovered_loss(t0);
        assert_eq!(out.quarantined.as_ref().map(|q| q.0.as_str()), Some(key.as_str()));
        assert_eq!(out.hold, None);
        assert!(is_quarantined(&key));
        assert!(store_read(QUARANTINE_FILE).is_some_and(|t| t.contains(&key)), "persisted");
        assert!(store_read(INFLIGHT_FILE).is_none());
        assert!(guarded_preview(&config, |_| panic!("a quarantined preview must not render")).is_none());

        // Try again: rendered once more, and the galleries told.
        let before = releases();
        release(&key);
        assert!(!is_quarantined(&key));
        assert!(releases() > before);
        assert!(store_read(QUARANTINE_FILE).is_none());

        // Three minutes on, no preview in flight: the viewport's.
        let t1 = t0 + std::time::Duration::from_secs(180);
        let out = policy.on_recovered_loss(t1);
        assert_eq!((out.quarantined, out.hold), (None, Some(Hold::Viewport)));
        assert!(viewport_held() && !previews_held());

        // Another within two minutes: everything.
        let out = policy.on_recovered_loss(t1 + std::time::Duration::from_secs(30));
        assert_eq!(out.hold, Some(Hold::All));
        assert!(previews_held());

        // Long after, a preview's loss does not loosen it.
        begin_preview("k2", "second");
        let out = policy.on_recovered_loss(t1 + std::time::Duration::from_secs(600));
        assert_eq!(out.hold, Some(Hold::All));
        resume();
        assert_eq!(hold(), None);

        // A run that went down with a preview in flight.
        release_all();
        begin_preview("k3", "left over");
        inflight().lock().unwrap().take(); // the process is gone; the file is not
        assert!(adopt_left_over());
        assert!(is_quarantined("k3"));
        assert!(!adopt_left_over(), "adopted once");
        release_all();
        assert!(quarantined().is_empty());
    }
}
