//! What each band of a direct render cost the GPU: what halves the direct
//! path's budget ([`breaker::SLOW_MS`]) and what lets it recover.
//!
//! The direct path measured nothing but the gap between its calls, which
//! is the app's frame as often as the band, and a hidden window's pause
//! read as a band that hung. Each band carries GPU timestamps of its own
//! here, several in flight at once, read a few calls later; a device
//! without them times the band's completion instead, which errs long.
//!
//! A picture speaks for the budget only if it held it back -- it took more
//! than one band -- and only if every band of it was measured: the one
//! that was not may be the one that mattered.

use super::breaker::{self, Breaker};
use super::resume::Timestamps;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use wgpu::{CommandEncoder, Device, Queue};

/// Bands measured at once: more than the frames an app has in flight.
const SLOTS: usize = 6;

/// Not finished yet, in [`Slot::done`].
const PENDING: u32 = u32::MAX;

#[derive(Clone, Copy, PartialEq)]
enum State {
    Free,
    /// Recorded: the caller submits it before the next call.
    Recorded,
    /// Submitted, its completion asked for.
    Waiting,
}

struct Slot {
    timestamps: Option<Timestamps>,
    state: State,
    /// Its completion in microseconds from `t0`.
    done: Arc<AtomicU32>,
    t0: web_time::Instant,
    picture: u32,
    /// The halvings it was sent at.
    shift: u32,
}

#[derive(Default)]
struct Picture {
    id: u32,
    sent: u32,
    measured: u32,
    /// A band went out with no slot free, or its measurement failed.
    missed: bool,
    worst_ms: f32,
    /// Its last band has gone out.
    done: bool,
}

#[derive(Default)]
pub(super) struct BandTimes {
    slots: Vec<Slot>,
    pictures: Vec<Picture>,
    current: u32,
}

impl BandTimes {
    /// A new picture: one part-drawn says nothing more.
    pub(super) fn begin(&mut self) {
        self.pictures.retain(|p| p.done);
        self.current = self.current.wrapping_add(1);
        self.pictures.push(Picture { id: self.current, ..Default::default() });
    }

    /// Ask after the bands submitted since the last call and read those
    /// finished, for `breaker`. Whether one of the current picture's was
    /// slow.
    pub(super) fn poll(&mut self, queue: &Queue, breaker: &Breaker) -> bool {
        let mut slow = false;
        for s in &mut self.slots {
            let picture = self.pictures.iter_mut().find(|p| p.id == s.picture);
            if s.state == State::Recorded {
                let (done, t0) = (s.done.clone(), s.t0);
                let finish = move || done.store(t0.elapsed().as_micros().min(PENDING as u128 - 1) as u32, Ordering::Release);
                s.state = State::Waiting;
                match &s.timestamps {
                    Some(ts) => ts.map(move |_| finish()),
                    // A picture's last band is asked after when the next
                    // picture begins, however long that is: no measure.
                    None if picture.as_ref().is_none_or(|p| p.done) => {
                        s.state = State::Free;
                        if let Some(p) = picture {
                            p.measured += 1;
                        }
                    }
                    None => queue.on_submitted_work_done(finish),
                }
                continue;
            }
            let us = s.done.load(Ordering::Acquire);
            if s.state != State::Waiting || us == PENDING {
                continue;
            }
            s.state = State::Free;
            let ms = match &s.timestamps {
                Some(ts) => ts.read(),
                None => Some(us as f32 / 1000.0),
            };
            if let Some(ms) = ms.filter(|ms| *ms > breaker::SLOW_MS) {
                breaker.slow(ms, s.shift);
                slow |= s.picture == self.current;
            }
            if let Some(p) = picture {
                match ms {
                    Some(ms) => {
                        p.measured += 1;
                        p.worst_ms = p.worst_ms.max(ms);
                    }
                    None => p.missed = true,
                }
            }
        }
        self.pictures.retain(|p| {
            if p.done && !p.missed && p.measured < p.sent {
                return true;
            }
            if p.done && !p.missed && p.sent > 1 {
                if p.worst_ms <= breaker::ROOM_MS {
                    breaker.room();
                } else {
                    breaker.tight();
                }
            }
            !p.done
        });
        slow
    }

    /// A slot for the band about to be recorded, where one is free.
    pub(super) fn start(&mut self, device: &Device, queue: &Queue) -> Option<usize> {
        if let Some(i) = self.slots.iter().position(|s| s.state == State::Free) {
            return Some(i);
        }
        if self.slots.len() == SLOTS {
            return None;
        }
        self.slots.push(Slot { timestamps: Timestamps::new(device, queue), state: State::Free, done: Arc::new(AtomicU32::new(PENDING)), t0: web_time::Instant::now(), picture: 0, shift: 0 });
        Some(self.slots.len() - 1)
    }

    /// The timestamps the band's pass writes.
    pub(super) fn writes(&self, slot: Option<usize>) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        slot.and_then(|i| self.slots[i].timestamps.as_ref()).map(Timestamps::writes)
    }

    /// The band recorded, sent at `shift` halvings, the picture's `last`
    /// or not.
    pub(super) fn sent(&mut self, slot: Option<usize>, encoder: &mut CommandEncoder, shift: u32, last: bool) {
        if let Some(s) = slot.map(|i| &mut self.slots[i]) {
            if let Some(ts) = &s.timestamps {
                ts.resolve(encoder);
            }
            s.state = State::Recorded;
            s.done = Arc::new(AtomicU32::new(PENDING));
            s.t0 = web_time::Instant::now();
            s.picture = self.current;
            s.shift = shift;
        }
        if let Some(p) = self.pictures.iter_mut().find(|p| p.id == self.current) {
            p.sent += 1;
            p.missed |= slot.is_none();
            p.done = last;
        }
    }

    pub(super) fn destroy(&self) {
        self.slots.iter().filter_map(|s| s.timestamps.as_ref()).for_each(Timestamps::destroy);
    }
}
