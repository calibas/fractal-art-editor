//! **Crash-safe rendering** (docs/archive/projects/crash-safe-rendering.md): what
//! the app does after a lost GPU device, so it does not walk back into it.
//!
//! - **A stopped preview is drawn again by itself, a few times.** While a
//!   preview renders, its config's key is written down ([`start_preview`],
//!   a file in the data directory, so an abnormal exit leaves it too). If
//!   the device is lost while it is there -- the frame catches the panic
//!   and rebuilds, or the process or the page went down and
//!   [`adopt_left_over`] finds it at the next start -- that is counted
//!   against it, and it is tried again after the others ([`Standing::Again`]),
//!   under the GPU budgets the loss lowered; in the same run not before
//!   [`LOSS_WINDOW`] is over. After [`MAX_LOSSES`] it is left alone, as is
//!   one that took longer than a preview may
//!   (`renderer::PREVIEW_BUDGET`): a placeholder, which the galleries show
//!   but do not cache, until the user asks ([`release`]) or another build
//!   of the app runs, which may have fixed it. Counted on disk: a preview
//!   used to be tried again every time its row was drawn, and one that
//!   crashed made the Catalog unusable (the user, 2026-12-11).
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

/// The window's device lost this soon after the previews' went with it: a
/// driver's reset takes about two seconds to be seen, and the window may be
/// waiting on another job.
const SAME_LOSS: std::time::Duration = std::time::Duration::from_secs(20);

/// The previews in flight, written before they render.
const INFLIGHT_FILE: &str = "gpu_inflight.json";
/// The previews that did not finish ([`TroubleFile`]).
const TROUBLE_FILE: &str = "gpu_quarantine.json";
/// Lost devices, or runs that went down, while a preview drew, after which
/// it is not tried again on its own.
pub const MAX_LOSSES: u32 = 3;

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
    hold() == Some(Hold::All) || BACKGROUND.lock().is_ok_and(|b| b.held_until.is_some_and(|t| web_time::Instant::now() < t))
}

/// What the previews' own device went through ([`on_background_loss`]).
struct Background {
    /// Its last loss, and the previews it took.
    lost: Option<(web_time::Instant, Vec<String>)>,
    /// Lost twice within [`LOSS_WINDOW`]: previews wait until then.
    held_until: Option<web_time::Instant>,
}

static BACKGROUND: Mutex<Background> = Mutex::new(Background { lost: None, held_until: None });

/// The previews' own device was lost under one of them, or it panicked
/// (`gpu::background`): counted against it, as the window's loss would be.
/// A driver often takes every device down together, so the window's loss
/// just after is known as this one ([`LossPolicy::on_recovered_loss`]),
/// and where the window noticed first there is nothing left to count here.
/// A second loss within [`LOSS_WINDOW`] makes every preview wait as long.
#[cfg(not(target_arch = "wasm32"))]
pub fn on_background_loss() {
    let now = web_time::Instant::now();
    let previews = count_inflight(now);
    let Ok(mut b) = BACKGROUND.lock() else { return };
    if previews.is_empty() && b.lost.is_some() {
        // Told of already: the textures' device and the previews' are lost
        // together.
        return;
    }
    if b.lost.as_ref().is_some_and(|(t, _)| now.duration_since(*t) < LOSS_WINDOW) {
        b.held_until = Some(now + LOSS_WINDOW);
    }
    b.lost = Some((now, previews));
}

/// Count a loss against the previews in flight, to be drawn again after
/// [`LOSS_WINDOW`]; their names.
fn count_inflight(now: web_time::Instant) -> Vec<String> {
    let mut previews = Vec::new();
    change_inflight(|list| previews = std::mem::take(list));
    for (key, label) in &previews {
        note_loss(key, label, Some(now + LOSS_WINDOW));
    }
    previews.into_iter().map(|(_, label)| label).collect()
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
    if let Ok(mut b) = BACKGROUND.lock() {
        b.held_until = None;
    }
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

/// Where a preview stands: whether to draw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Nothing against it.
    Clear,
    /// Drawing when the GPU stopped or the app went down: to be drawn
    /// again, after the others.
    Again,
    /// As [`Standing::Again`], but not yet: the loss was in this run and
    /// another within [`LOSS_WINDOW`] would hold everything.
    Later,
    /// Took longer than a preview may. Not drawn on its own.
    TooSlow,
    /// Drawing at [`MAX_LOSSES`] losses. Not drawn on its own.
    GaveUp,
}

impl Standing {
    /// Not drawn again until the user asks.
    pub fn is_stopped(self) -> bool {
        matches!(self, Standing::TooSlow | Standing::GaveUp)
    }
}

/// A preview that did not finish.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Trouble {
    key: String,
    label: String,
    #[serde(default)]
    losses: u32,
    #[serde(default)]
    slow: bool,
    /// In this run: when it may be tried again.
    #[serde(skip)]
    again_at: Option<web_time::Instant>,
}

impl Trouble {
    fn standing(&self) -> Standing {
        if self.slow {
            Standing::TooSlow
        } else if self.losses >= MAX_LOSSES {
            Standing::GaveUp
        } else if self.again_at.is_some_and(|t| web_time::Instant::now() < t) {
            Standing::Later
        } else {
            Standing::Again
        }
    }
}

/// [`TROUBLE_FILE`], and the build that wrote it: another build's is not
/// read, so a fixed fault does not leave its previews stopped.
#[derive(serde::Serialize, serde::Deserialize)]
struct TroubleFile {
    build: String,
    previews: Vec<Trouble>,
}

fn this_build() -> String {
    let v = crate::version::get_version_info();
    format!("{} {}", v.version, v.git_hash)
}

fn read_troubles() -> Vec<Trouble> {
    store_read(TROUBLE_FILE)
        .and_then(|t| serde_json::from_str::<TroubleFile>(&t).ok())
        .filter(|f| f.build == this_build())
        .map(|f| f.previews)
        .unwrap_or_default()
}

fn troubles() -> &'static Mutex<Vec<Trouble>> {
    static T: OnceLock<Mutex<Vec<Trouble>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(read_troubles()))
}

/// Change the list and keep it.
fn change_troubles(change: impl FnOnce(&mut Vec<Trouble>)) {
    let Ok(mut list) = troubles().lock() else { return };
    change(&mut list);
    if list.is_empty() {
        store_write(TROUBLE_FILE, None);
    } else if let Ok(text) = serde_json::to_string(&TroubleFile { build: this_build(), previews: list.clone() }) {
        store_write(TROUBLE_FILE, Some(&text));
    }
}

fn trouble<'a>(list: &'a mut Vec<Trouble>, key: &str, label: &str) -> &'a mut Trouble {
    let i = list.iter().position(|t| t.key == key).unwrap_or_else(|| {
        list.push(Trouble { key: key.to_string(), label: label.to_string(), losses: 0, slow: false, again_at: None });
        list.len() - 1
    });
    &mut list[i]
}

/// The device was lost, or the app went down, while this preview drew.
fn note_loss(key: &str, label: &str, again_at: Option<web_time::Instant>) {
    change_troubles(|list| {
        let t = trouble(list, key, label);
        t.losses += 1;
        t.again_at = again_at;
        log::warn!("GPU: the preview of `{label}` was rendering when the device was lost or the app went down ({} of {MAX_LOSSES})", t.losses);
    });
}

/// Where the preview of `config` stands.
pub fn standing(config: &FractalConfig) -> Standing {
    // The key is the whole config's text hashed: not for nothing.
    if troubles().lock().map_or(true, |t| t.is_empty()) {
        return Standing::Clear;
    }
    standing_of(&preview_key(config))
}

fn standing_of(key: &str) -> Standing {
    troubles().lock().ok().and_then(|l| l.iter().find(|t| t.key == key).map(Trouble::standing)).unwrap_or(Standing::Clear)
}

static RELEASES: AtomicU32 = AtomicU32::new(0);

/// How many times the user asked for a stopped preview again: a gallery
/// showing placeholders drops them when this moves, so they are made again.
pub fn releases() -> u32 {
    RELEASES.load(Ordering::Acquire)
}

/// The user asks for a stopped preview again: nothing against it.
pub fn release(config: &FractalConfig) {
    let key = preview_key(config);
    change_troubles(|list| list.retain(|t| t.key != key));
    RELEASES.fetch_add(1, Ordering::AcqRel);
}

/// The previews rendering now, (key, name): on the web the Catalog's, the
/// Fractal Browser's and the Start panel's can overlap.
fn inflight() -> &'static Mutex<Vec<(String, String)>> {
    static I: OnceLock<Mutex<Vec<(String, String)>>> = OnceLock::new();
    I.get_or_init(Default::default)
}

fn change_inflight(change: impl FnOnce(&mut Vec<(String, String)>)) {
    let Ok(mut list) = inflight().lock() else { return };
    change(&mut list);
    let text = if list.is_empty() { None } else { serde_json::to_string(&*list).ok() };
    store_write(INFLIGHT_FILE, text.as_deref());
}

/// A preview rendering: written down, here and on disk, until it is
/// finished. Not when dropped -- a loss unwinds through it, and the
/// recovery has to find it.
#[must_use]
pub struct InFlight {
    key: String,
    label: String,
}

/// The preview of `config` is about to render; `None` where it is not to
/// ([`Standing::Later`], or stopped).
pub fn start_preview(config: &FractalConfig) -> Option<InFlight> {
    if CLOSING.load(Ordering::Acquire) {
        return None;
    }
    let key = preview_key(config);
    let standing = standing_of(&key);
    if standing == Standing::Later || standing.is_stopped() {
        return None;
    }
    let label = if config.flame.name.is_empty() { key.clone() } else { config.flame.name.clone() };
    change_inflight(|list| list.push((key.clone(), label.clone())));
    Some(InFlight { key, label })
}

impl InFlight {
    /// Stopped for something else, to be drawn later: neither drawn nor at
    /// fault.
    pub fn put_off(self) {
        change_inflight(|list| list.retain(|(k, _)| *k != self.key));
    }

    /// It rendered (`in_time`), or ran out of its time.
    pub fn finish(self, in_time: bool) {
        // The device lost under it without a panic (the callback fired in
        // a poll that returned): what it drew is nothing, and it stays in
        // flight for the recovery, or the next start, to count.
        if crate::gpu::device::lost_pending() {
            return;
        }
        change_inflight(|list| list.retain(|(k, _)| *k != self.key));
        if !in_time {
            log::warn!("The preview of `{}` took too long and was stopped", self.label);
            change_troubles(|list| trouble(list, &self.key, &self.label).slow = true);
        } else if standing_of(&self.key) != Standing::Clear {
            change_troubles(|list| list.retain(|t| t.key != self.key));
        }
    }
}

/// Set when the app is closing: no preview starts.
static CLOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The app is closed with a preview in flight: not the preview's doing.
#[cfg(not(target_arch = "wasm32"))]
pub fn forget_previews_on_exit() {
    CLOSING.store(true, Ordering::Release);
    change_inflight(Vec::clear);
}

/// The page is closed or reloaded with a preview in flight: not the
/// preview's doing, unless the GPU is gone. A tab that hung on it runs no
/// events, so that one is still found at the next start.
#[cfg(browser)]
pub fn forget_previews_on_page_hide() {
    use wasm_bindgen::JsCast;
    let Some(window) = web_sys::window() else { return };
    let hide = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(|| {
        if !crate::gpu::device::lost_pending() {
            change_inflight(Vec::clear);
        }
    });
    let _ = window.add_event_listener_with_callback("pagehide", hide.as_ref().unchecked_ref());
    hide.forget();
}

/// At startup: the previews left in flight by the last run (it went down
/// while they rendered) are counted against. How many.
pub fn adopt_left_over() -> usize {
    let left = store_read(INFLIGHT_FILE).and_then(|t| serde_json::from_str::<Vec<(String, String)>>(&t).ok()).unwrap_or_default();
    store_write(INFLIGHT_FILE, None);
    for (key, label) in &left {
        note_loss(key, label, None);
    }
    left.len()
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
    // On the previews' thread it is their device that is lost.
    if !crate::gpu::background::lose_device_for_simulation() {
        crate::gpu::device::raise_lost_for_simulation();
    }
    panic!("Error in Device::poll: Parent device is lost (simulated at the {point}: FAE_SIMULATE_DEVICE_LOSS)");
}

#[cfg(target_arch = "wasm32")]
pub fn simulate_loss_at(_point: &str) {}

/// What a stopped preview shows: a dark tile crossed by a diagonal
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
    /// The names of the previews that were drawing.
    pub previews: Vec<String>,
    pub hold: Option<Hold>,
}

/// The decision after a lost device the app recovered from: a preview that
/// was rendering is counted against, or the viewport held, and a second
/// loss within [`LOSS_WINDOW`] holds everything.
#[derive(Default)]
pub struct LossPolicy {
    last: Option<web_time::Instant>,
}

impl LossPolicy {
    /// The device was lost and the GPU context rebuilt, at `now`. The
    /// previews in flight are counted against, to be drawn again after
    /// [`LOSS_WINDOW`]; with none the viewport is held, unless the
    /// previews' device was lost [`SAME_LOSS`] ago or less; a loss within
    /// [`LOSS_WINDOW`] of the last holds all.
    pub fn on_recovered_loss(&mut self, now: web_time::Instant) -> Outcome {
        let again = self.last.is_some_and(|t| now.duration_since(t) < LOSS_WINDOW);
        self.last = Some(now);
        let mut previews = count_inflight(now);
        if let Some((at, names)) = BACKGROUND.lock().ok().and_then(|b| b.lost.clone()) {
            if now.saturating_duration_since(at) < SAME_LOSS {
                previews.extend(names);
            }
        }
        let hold = if again {
            Some(Hold::All)
        } else if !previews.is_empty() {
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
        Outcome { previews, hold }
    }
}

/// Held by the tests that lose a device: what a loss does is process-wide.
#[cfg(test)]
pub(crate) static STATE_TEST: Mutex<()> = Mutex::new(());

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
    /// with a preview in flight counts against it, and it waits, is drawn
    /// again, and is left alone after [`MAX_LOSSES`]; one drawn in time is
    /// clear and one too slow is stopped, until the user asks or another
    /// build runs; a loss with none in flight holds the viewport, a second
    /// within the window everything.
    #[test]
    fn the_loss_policy_retries_stops_and_holds() {
        use std::time::Duration;
        let _alone = STATE_TEST.lock().unwrap_or_else(|e| e.into_inner());
        resume();
        change_troubles(Vec::clear);
        change_inflight(Vec::clear);
        let named = |name: &str| {
            let mut c = FractalConfig::default();
            c.flame.name = name.into();
            c
        };
        let ago = |s: u64| web_time::Instant::now().checked_sub(Duration::from_secs(s)).expect("the machine has been up this long");
        let mut policy = LossPolicy::default();

        // Lost just now: later, and not before.
        let crasher = named("crasher");
        let _ = start_preview(&crasher).expect("nothing against it");
        assert!(store_read(INFLIGHT_FILE).is_some_and(|t| t.contains("crasher")), "the breadcrumb is on disk");
        let out = policy.on_recovered_loss(web_time::Instant::now());
        assert_eq!((out.previews.as_slice(), out.hold), (["crasher".to_string()].as_slice(), None));
        assert!(store_read(INFLIGHT_FILE).is_none());
        assert_eq!(standing(&crasher), Standing::Later);
        assert!(start_preview(&crasher).is_none());
        // The window over: again. Drawn, nothing against it.
        change_troubles(|l| l[0].again_at = None);
        assert_eq!(standing(&crasher), Standing::Again);
        start_preview(&crasher).expect("tried again").finish(true);
        assert_eq!(standing(&crasher), Standing::Clear);
        assert!(store_read(TROUBLE_FILE).is_none());

        // Down at every start: tried again until it has had its tries.
        for n in 1..=MAX_LOSSES {
            assert!(!standing(&crasher).is_stopped(), "before loss {n}");
            let _ = start_preview(&crasher).expect("tried");
            inflight().lock().unwrap().clear(); // the process is gone; the file is not
            assert_eq!(adopt_left_over(), 1);
            assert_eq!(adopt_left_over(), 0, "adopted once");
        }
        assert_eq!(standing(&crasher), Standing::GaveUp);
        assert!(start_preview(&crasher).is_none());

        // Too slow, beside one that is not.
        let (slow, fine) = (named("slow"), named("fine"));
        let (a, b) = (start_preview(&slow).unwrap(), start_preview(&fine).unwrap());
        b.finish(true);
        assert!(store_read(INFLIGHT_FILE).is_some_and(|t| t.contains("slow") && !t.contains("fine")));
        a.finish(false);
        assert_eq!((standing(&slow), standing(&fine)), (Standing::TooSlow, Standing::Clear));
        // Kept for this build, and not for another.
        let kept = store_read(TROUBLE_FILE).unwrap();
        assert_eq!(read_troubles().len(), 2);
        store_write(TROUBLE_FILE, Some(&kept.replace(&this_build(), "0.0.1 abc")));
        assert!(read_troubles().is_empty());
        store_write(TROUBLE_FILE, Some("[[\"k\",\"the list an older app kept\"]]"));
        assert!(read_troubles().is_empty());
        // The user asks: the galleries are told.
        let before = releases();
        release(&slow);
        release(&crasher);
        assert!(releases() > before);
        assert_eq!((standing(&slow), standing(&crasher)), (Standing::Clear, Standing::Clear));

        // No preview in flight, long after the last loss: the viewport's.
        let mut policy = LossPolicy::default();
        let out = policy.on_recovered_loss(ago(30));
        assert_eq!((out.previews.len(), out.hold), (0, Some(Hold::Viewport)));
        assert!(viewport_held() && !previews_held());
        // Another within two minutes: everything, and a later preview's
        // loss does not loosen it.
        assert_eq!(policy.on_recovered_loss(web_time::Instant::now()).hold, Some(Hold::All));
        assert!(previews_held());
        let _ = start_preview(&fine).unwrap();
        assert_eq!(policy.on_recovered_loss(web_time::Instant::now() + 2 * LOSS_WINDOW).hold, Some(Hold::All));
        resume();
        assert_eq!(hold(), None);

        // The previews' own device: the preview is counted, once, and the
        // window's loss just after is put down to it.
        change_troubles(Vec::clear);
        BACKGROUND.lock().unwrap().lost = None;
        let again = named("again");
        let mut policy = LossPolicy::default();
        let _ = start_preview(&again).unwrap();
        on_background_loss();
        on_background_loss(); // the textures', lost with it
        assert_eq!(standing(&again), Standing::Later);
        assert_eq!(troubles().lock().unwrap().iter().map(|t| t.losses).collect::<Vec<_>>(), [1]);
        assert!(!previews_held());
        let out = policy.on_recovered_loss(web_time::Instant::now());
        assert_eq!((out.previews.as_slice(), out.hold), (["again".to_string()].as_slice(), None));
        assert_eq!(troubles().lock().unwrap()[0].losses, 1);
        // Another preview within the window: every one waits, the viewport
        // does not.
        let _ = start_preview(&fine).unwrap();
        on_background_loss();
        assert!(previews_held() && !viewport_held());
        resume();
        assert!(!previews_held());
        // Put off for a search: nothing against it.
        start_preview(&named("put off")).unwrap().put_off();
        assert_eq!(standing(&named("put off")), Standing::Clear);
        assert!(inflight().lock().unwrap().is_empty());
        change_troubles(Vec::clear);
    }
}
