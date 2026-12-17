//! **The app's own heavy GPU work**, counted: a gallery preview, a texture
//! baked from a simulation. The flame governor reads a frame during which
//! one ran -- or one is still running, in a browser -- as not the flame's
//! cost, and holds rather than sheds (docs/archive/projects/governor-response.md,
//! step 2): it used to cut a flame's batch to a quarter whenever a Catalog
//! preview rendered.

use std::sync::atomic::{AtomicU64, Ordering};

static STARTED: AtomicU64 = AtomicU64::new(0);
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// A piece of work in progress, finished when dropped.
pub struct Work(());

/// A piece of heavy work begins (a preview, a texture bake).
pub fn begin() -> Work {
    STARTED.fetch_add(1, Ordering::AcqRel);
    Work(())
}

impl Drop for Work {
    fn drop(&mut self) {
        FINISHED.fetch_add(1, Ordering::AcqRel);
    }
}

/// How many pieces have begun and how many finished: one began since an
/// earlier reading if the first moved, and one is running if they differ.
pub fn marks() -> (u64, u64) {
    (STARTED.load(Ordering::Acquire), FINISHED.load(Ordering::Acquire))
}

/// **What a background export is doing**, for crash.log's account of a
/// lost device: its frame, how many, and its step, since when.
static EXPORT: std::sync::Mutex<Option<(u32, u32, &'static str, web_time::Instant)>> = std::sync::Mutex::new(None);

/// A background export is at frame `frame` of `of`, doing `step`; `None`
/// when it ends.
pub fn set_export(at: Option<(u32, u32, &'static str)>) {
    if let Ok(mut e) = EXPORT.lock() {
        *e = at.map(|(f, n, s)| (f, n, s, web_time::Instant::now()));
    }
}

/// "no export", or the export's frame and step and how long it has been
/// at it.
pub fn export_note() -> String {
    match EXPORT.lock().ok().and_then(|e| *e) {
        Some((f, n, s, t)) => format!("export at frame {} of {n}, {s} for {:.1} s", f + 1, t.elapsed().as_secs_f64()),
        None => "no export".into(),
    }
}

/// Clears the export's note when dropped: an export that ends any way.
pub struct ExportNote(());

pub fn export_running() -> ExportNote {
    ExportNote(())
}

impl Drop for ExportNote {
    fn drop(&mut self) {
        set_export(None);
    }
}
