//! The circuit breakers: how large a dispatch each of the escape engine's
//! generators may send on this machine, learned and saved.
//!
//! A dispatch the driver's watchdog (about two seconds on Windows) sees as
//! hung loses the device, so each generator has a calibrated budget, and a
//! breaker that halves it -- its `shift`, 0 to [`MAX_SHIFT`] halvings --
//! when the device is lost with that generator's work in flight, or when a
//! dispatch is measured past [`SLOW_MS`]. The shifts are saved, so the next
//! session starts below the budget that lost the device.
//!
//! They used only to halve. A loss need not be the budget's fault (a cause
//! since fixed; a window's one-second stall wgpu reports as a loss), and a
//! machine that had reached six halvings rendered at a sixty-fourth of its
//! budget from then on: 540 bands where 8 did. So a budget **recovers**, a
//! halving at a time, on measurements alone: [`PICTURES`] pictures the
//! budget held back, every dispatch it held back measured at no more than
//! a room that leaves twice the work far from the watchdog. The doubled
//! budget is measured in its turn before the next step.
//!
//! What was cheap to draw says little of the next scene, so a recovered
//! budget can lose the device again. That is a **strike**: the budget
//! halves, and each strike asks four times the pictures of the next step.

use std::sync::Mutex;

/// The most halvings: even there an ordinary picture draws whole.
pub(super) const MAX_SHIFT: u32 = 6;

/// A dispatch measured past this halves its generator's budget: it is
/// pushing the watchdog's two seconds, and it is what "the app hangs
/// between lines" is.
pub(super) const SLOW_MS: f32 = 700.0;

/// The most a dispatch the budget held back may take and leave room for
/// twice it: 300 ms then, under half of [`SLOW_MS`].
pub(super) const ROOM_MS: f32 = 150.0;

/// The pictures with room a halving is undone after, before any strike.
const PICTURES: u32 = 8;

/// The strikes past which the next step asks no more: 2,048 pictures.
const MAX_STRIKES: u32 = 4;

/// What a breaker has learned, as saved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Learned {
    /// Halvings of the budget.
    pub shift: u32,
    /// Times a recovered budget had to be halved again.
    pub strikes: u32,
    /// Pictures with room since the last change.
    pub credit: u32,
    /// The last change was a recovery: the next halving is a strike.
    pub raised: bool,
}

impl Learned {
    /// The pictures with room the next step takes.
    fn needed(&self) -> u32 {
        PICTURES << (2 * self.strikes.min(MAX_STRIKES))
    }

    fn halve(&mut self) {
        if self.raised {
            self.strikes = (self.strikes + 1).min(MAX_STRIKES);
        }
        self.raised = false;
        self.credit = 0;
        self.shift = (self.shift + 1).min(MAX_SHIFT);
    }

    /// One picture with room; whether it undid a halving.
    fn room(&mut self) -> bool {
        if self.shift == 0 {
            return false;
        }
        self.credit += 1;
        if self.credit < self.needed() {
            return false;
        }
        self.shift -= 1;
        self.credit = 0;
        self.raised = true;
        true
    }
}

/// One generator's breaker, process-wide: the viewport's renderer and an
/// export's learn together.
pub(super) struct Breaker {
    /// Which, in the log.
    name: &'static str,
    learned: Mutex<Learned>,
}

/// Direct and field renders', and mode D's walk: the halvings of
/// [`super::DIRECT_DISPATCH_BUDGET`], [`super::IFS_DISPATCH_BUDGET`] and
/// [`super::IFS_SOLID_BUDGET`].
pub(super) static DIRECT: Breaker = Breaker::new("direct");

/// The perturbed path's, over its seed chunk and its ceiling.
///
/// The perturbed path chunks by ITERATION, and its adaptive sizer has a
/// structural blind spot: at high max_iter over a view containing set
/// interior the early chunks are nearly free (most pixels escape at once,
/// BLA skips the rest), so the size doubles to the ceiling -- and then the
/// cost profile flips, because the pixels still alive are exactly the ones
/// where skips stop applying and they grind per-step. No feedback loop can
/// see that cliff coming; this bounds what happens when it arrives.
pub(super) static PERTURB: Breaker = Breaker::new("perturbed");

/// Mode D's PATH TRACER's, over its dispatch ceiling and band cap
/// (`renderer::solid_path`). Its own, not the walk's: the walk's is
/// learned from escape renders at any iteration count, and a machine's
/// four halvings there made the path tracer's bands a row high.
pub(super) static PATH: Breaker = Breaker::new("path tracer");

impl Breaker {
    pub(super) const fn new(name: &'static str) -> Self {
        Breaker { name, learned: Mutex::new(Learned { shift: 0, strikes: 0, credit: 0, raised: false }) }
    }

    fn with<T>(&self, f: impl FnOnce(&mut Learned) -> T) -> T {
        f(&mut self.learned.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub(super) fn learned(&self) -> Learned {
        self.with(|l| *l)
    }

    pub(super) fn set(&self, to: Learned) {
        self.with(|l| *l = to);
    }

    /// The halvings in force, the saved ones read first.
    pub(super) fn shift(&self) -> u32 {
        ensure_loaded();
        self.learned().shift
    }

    /// The device was lost with this generator's work in flight: halve,
    /// and save.
    pub(super) fn lost(&self) {
        ensure_loaded();
        let l = self.with(|l| {
            l.halve();
            *l
        });
        log::warn!("escape: device lost with the {} generator's work in flight -- its dispatch budget is now 1/{}", self.name, 1u32 << l.shift);
        save();
    }

    /// A dispatch sent at `shift` halvings was measured past [`SLOW_MS`]:
    /// halve, once for all those in flight together, and save.
    pub(super) fn slow(&self, ms: f32, shift: u32) {
        ensure_loaded();
        let l = self.with(|l| {
            if l.shift > shift {
                return None;
            }
            l.halve();
            Some(*l)
        });
        if let Some(l) = l {
            log::warn!("escape: a {} dispatch took {ms:.0} ms -- its budget is now 1/{}", self.name, 1u32 << l.shift);
            save();
        }
    }

    /// A dispatch the budget held back had no room: the pictures are
    /// counted again.
    pub(super) fn tight(&self) {
        self.with(|l| l.credit = 0);
    }

    /// A picture the budget held back, every dispatch it held back with
    /// room for twice its work: enough of them undo a halving.
    pub(super) fn room(&self) {
        ensure_loaded();
        let (raised, l) = self.with(|l| (l.room(), *l));
        if raised {
            log::info!("escape: the {} generator's dispatches have room -- its budget is now 1/{}", self.name, 1u32 << l.shift);
            save();
        } else if l.shift > 0 {
            save_soon();
        }
    }
}

/// The version of what is saved. Raised when what earlier versions learned
/// should be forgotten: 2 forgets the shifts of 2026-08-28 to 2026-12-22,
/// which only grew, some of them for causes since fixed (custom formulas
/// with orbits too long for a dispatch, which resume now; a window's stall
/// read as a lost device; on the web a first call's compile).
const VERSION: u64 = 2;

fn encode(all: [Learned; 3]) -> String {
    let one = |l: Learned| serde_json::json!({ "shift": l.shift, "strikes": l.strikes, "credit": l.credit, "raised": l.raised });
    serde_json::json!({ "version": VERSION, "direct": one(all[0]), "perturbed": one(all[1]), "path": one(all[2]) }).to_string()
}

/// The three from a file's contents. Anything unreadable, missing or of an
/// earlier version reads as nothing learned, and no number past its range:
/// a hand-edited or corrupted file must never shrink a budget into
/// uselessness.
fn decode(text: &str) -> [Learned; 3] {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return Default::default();
    };
    if v.get("version").and_then(|x| x.as_u64()) != Some(VERSION) {
        return Default::default();
    }
    ["direct", "perturbed", "path"].map(|k| {
        let get = |f: &str, max: u32| v.get(k).and_then(|b| b.get(f)).and_then(|x| x.as_u64()).unwrap_or(0).min(max as u64) as u32;
        Learned {
            shift: get("shift", MAX_SHIFT),
            strikes: get("strikes", MAX_STRIKES),
            credit: get("credit", PICTURES << (2 * MAX_STRIKES)),
            raised: v.get(k).and_then(|b| b.get("raised")).and_then(|x| x.as_bool()).unwrap_or(false),
        }
    })
}

/// What this machine has learned to send at once, for the Settings panel:
/// the share of its calibrated budget each generator has, as the
/// denominator (1 is all of it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuLimits {
    pub direct: u32,
    pub perturbed: u32,
    pub path: u32,
    /// Something is learned that [`reset_gpu_limits`] would forget: a
    /// halving, or a strike against the next recovery.
    pub learned: bool,
}

pub fn gpu_limits() -> GpuLimits {
    ensure_loaded();
    let all = [&DIRECT, &PERTURB, &PATH].map(Breaker::learned);
    let [direct, perturbed, path] = all.map(|l| 1 << l.shift);
    GpuLimits { direct, perturbed, path, learned: all.iter().any(|l| l.shift > 0 || l.strikes > 0) }
}

/// Forget it all, and save: every generator back at its calibrated budget.
pub fn reset_gpu_limits() {
    ensure_loaded();
    [&DIRECT, &PERTURB, &PATH].iter().for_each(|b| b.set(Default::default()));
    log::info!("escape: the dispatch budgets are reset");
    save();
}

/// Read the saved breakers, once a process, before the first is asked.
///
/// The file sits next to the orbit cache rather than in SystemSettings:
/// this is renderer-side state written from a device-lost callback with no
/// ConfigManager in reach, and it is machine tuning, not a user preference
/// -- it should not travel with a synced profile. In a browser, the same
/// file through the storage backend: a browser does not recover a lost
/// device at all, so "reload and lose it again at the same budget" was the
/// whole loop.
///
/// Inert under `cfg(test)`, as [`save`] is: tests start from the
/// calibrated budgets whatever the developer's machine has learned, and
/// the breaker tests must not write theirs into it.
fn ensure_loaded() {
    #[cfg(not(test))]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let Some(text) = file::read() else { return };
            let all = decode(&text);
            for (b, l) in [&DIRECT, &PERTURB, &PATH].into_iter().zip(all) {
                b.set(l);
                if l.shift > 0 {
                    log::info!("escape: the {} generator's budget is 1/{}, learned in an earlier session", b.name, 1u32 << l.shift);
                }
            }
        });
    }
}

/// Save all three. Best effort: tuning is an optimization, never a
/// correctness input, so a write failure is silent.
fn save() {
    #[cfg(not(test))]
    file::write(&encode([DIRECT.learned(), PERTURB.learned(), PATH.learned()]));
}

/// Save a picture's credit, at most every few seconds: playback draws a
/// picture a frame.
fn save_soon() {
    static LAST: Mutex<Option<web_time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_none_or(|t| t.elapsed().as_secs() >= 5) {
        *last = Some(web_time::Instant::now());
        save();
    }
}

#[cfg(not(test))]
mod file {
    const NAME: &str = "gpu_tuning.json";

    #[cfg(not(target_arch = "wasm32"))]
    fn path() -> Option<std::path::PathBuf> {
        Some(crate::storage::backend::get_app_data_dir().ok()?.join(NAME))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn read() -> Option<String> {
        std::fs::read_to_string(path()?).ok()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn write(text: &str) {
        if let Some(p) = path() {
            let _ = std::fs::write(p, text);
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn read() -> Option<String> {
        crate::storage::backend::read_file(std::path::Path::new(NAME)).ok()
    }

    #[cfg(target_arch = "wasm32")]
    pub(super) fn write(text: &str) {
        let _ = crate::storage::backend::write_file(std::path::Path::new(NAME), text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(shift: u32) -> Breaker {
        let b = Breaker::new("test");
        b.set(Learned { shift, ..Default::default() });
        b
    }

    fn pictures(b: &Breaker, n: u32) {
        (0..n).for_each(|_| b.room());
    }

    /// A halving is undone after so many pictures with room in a row, one
    /// at a time, to the calibrated budget and no further.
    #[test]
    fn a_budget_recovers_a_halving_at_a_time() {
        let b = at(2);
        pictures(&b, PICTURES - 1);
        assert_eq!(b.learned().shift, 2);
        b.tight();
        pictures(&b, PICTURES - 1);
        assert_eq!(b.learned().shift, 2, "a dispatch without room starts the count again");
        b.room();
        assert_eq!(b.learned().shift, 1);
        pictures(&b, PICTURES);
        assert_eq!(b.learned().shift, 0);
        pictures(&b, 100);
        assert_eq!(b.learned(), Learned { raised: true, ..Default::default() });
    }

    /// A recovered budget that fails is a strike: it halves again, and the
    /// next step takes four times the pictures. A run of losses on the way
    /// down is one strike, not one each.
    #[test]
    fn a_recovery_that_fails_is_slower_the_next_time() {
        let b = at(1);
        pictures(&b, PICTURES);
        assert_eq!(b.learned().shift, 0);
        (0..3).for_each(|_| b.lost());
        assert_eq!(b.learned(), Learned { shift: 3, strikes: 1, credit: 0, raised: false });
        pictures(&b, 4 * PICTURES - 1);
        assert_eq!(b.learned().shift, 3);
        b.room();
        assert_eq!(b.learned().shift, 2);
        (0..100).for_each(|_| b.lost());
        assert_eq!(b.learned().shift, MAX_SHIFT);
        for _ in 0..100 {
            b.set(Learned { raised: true, ..b.learned() });
            b.lost();
        }
        assert_eq!(b.learned().needed(), PICTURES << (2 * MAX_STRIKES), "it never stops recovering");
    }

    /// Slow dispatches in flight together halve the budget once.
    #[test]
    fn slow_dispatches_sent_together_halve_once() {
        let b = at(1);
        (0..4).for_each(|_| b.slow(900.0, 1));
        assert_eq!(b.learned().shift, 2);
        b.slow(900.0, 2);
        assert_eq!(b.learned().shift, 3);
    }

    /// What is saved reads back; what an earlier version saved is
    /// forgotten; nothing else does damage.
    #[test]
    fn the_saved_breakers_round_trip_and_forget_earlier_versions() {
        let all = [
            Learned { shift: 2, strikes: 1, credit: 7, raised: false },
            Learned { shift: 6, strikes: 4, credit: 0, raised: true },
            Learned::default(),
        ];
        assert_eq!(decode(&encode(all)), all);
        let none = [Learned::default(); 3];
        assert_eq!(decode(r#"{"direct_shift":6,"path_shift":2,"perturb_shift":6}"#), none, "an earlier version's");
        assert_eq!(decode(r#"{"version":2,"direct":{"shift":40,"strikes":99}}"#)[0], Learned { shift: MAX_SHIFT, strikes: MAX_STRIKES, ..Default::default() });
        for text in [r#"{"version":2,"direct":{"shift":"lots"}}"#, r#"{"version":2,"direct":7}"#, "{}", "not json at all", ""] {
            assert_eq!(decode(text), none, "{text}");
        }
    }
}
