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
