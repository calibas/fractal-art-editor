//! **A registry read as a snapshot**: a reader holds the registry as it
//! stood when it asked, and no lock.
//!
//! Callers keep a registry's read guard for a whole function, and what
//! they call asks for another. Under an `RwLock` guard that deadlocks as
//! soon as another thread waits to write between the two -- a variation
//! downloaded, or a script's registered, while a background thread draws
//! (docs/archive/projects/preview-thread.md) -- and a thread that writes while it
//! reads deadlocks alone. A snapshot does neither: the lock is held to
//! clone an `Arc`, and a writer changes a copy where one is still being
//! read.

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, RwLock, RwLockWriteGuard};

pub struct Snapshot<T>(RwLock<Arc<T>>);

/// The value as it stood when it was read.
pub struct Reading<T>(Arc<T>);

/// The value, to change: seen by every read from when this is dropped.
pub struct Writing<'a, T: Clone>(RwLockWriteGuard<'a, Arc<T>>);

impl<T: Clone> Snapshot<T> {
    pub fn new(value: T) -> Self {
        Snapshot(RwLock::new(Arc::new(value)))
    }

    pub fn read(&self) -> Reading<T> {
        Reading(self.0.read().expect("a registry's lock is poisoned").clone())
    }

    pub fn write(&self) -> Writing<'_, T> {
        Writing(self.0.write().expect("a registry's lock is poisoned"))
    }
}

impl<T> Deref for Reading<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> Deref for Writing<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Writing<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A thread that reads can write, and read again: the first reading
    /// keeps what it had.
    #[test]
    fn a_reader_keeps_what_it_read_and_blocks_no_writer() {
        let s = Snapshot::new(vec![1]);
        let before = s.read();
        s.write().push(2);
        assert_eq!((before.len(), s.read().len()), (1, 2));
    }
}
