//! What each band of a direct render cost the GPU: what halves the direct
//! path's budget ([`breaker::SLOW_MS`]) and what lets it recover.
//!
//! The direct path measured nothing but the gap between its calls, which
//! is the app's frame as often as the band, and a hidden window's pause
//! read as a band that hung. Each band carries GPU timestamps of its own
//! here, several in flight at once, read a few calls later; a device
//! without them times the band's completion instead, which errs long.
//!
//! The measurements size the next bands too ([`BandTimes::holds`]). The
//! budget is a model of a pixel's cost, and a formula or a colouring
//! someone wrote can cost any multiple of its model. What a band cost over
//! what the model said is the same at any size, so the last picture's rate
//! bounds the next one's bands when the antialiasing goes up.
//!
//! And they bound what is queued ([`BandTimes::full`]): the app sends a
//! band a frame with several frames in flight, and a window that waits a
//! second for its next frame loses the device (wgpu 29 takes the timeout
//! for a loss). A formula at 1.3 us a sample lost it over and over at 4x
//! antialiasing, no band of it near the watchdog (2026-12-22).
//!
//! A picture speaks for the budget only if the budget held a band of it
//! back, and not its measured rate, and only if every band of it was measured: the one
//! that was not may be the one that mattered.

use super::breaker::{self, Breaker};
use super::resume::Timestamps;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use wgpu::{CommandEncoder, Device, Queue};

/// Bands measured at once: more than the frames an app has in flight.
const SLOTS: usize = 6;

/// How much further than the largest band measured the next may go, for a
/// formula whose model is a guess: the region ahead may cost more.
const GROWTH: f64 = 8.0;

/// The most work queued at once: far enough under the second a window
/// waits that a region dearer than any measured stays under it too.
const QUEUED_MS: f64 = 250.0;

/// What a completion timed without timestamps may have waited besides its
/// work: a few of the app's frames.
const UNTIMED_WAIT_MS: f32 = 50.0;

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
    /// Its modelled cost, in the units of the pipeline drawn then
    /// ([`BandTimes::pipeline`]).
    units: f64,
    pipeline: u32,
    /// Its place in the order sent.
    order: u64,
    /// What it should take, by the rate it was sent at.
    expected_ms: f64,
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
    /// The budget held a band back, not its measured rate.
    held: bool,
}

#[derive(Default)]
pub(super) struct BandTimes {
    slots: Vec<Slot>,
    pictures: Vec<Picture>,
    current: u32,
    /// The pipeline the rates are of, and its number.
    key: String,
    pipeline: u32,
    /// The most a modelled unit has cost, in milliseconds: over this
    /// picture so far, and over the last one finished.
    worst: f64,
    last_worst: f64,
    /// The largest band measured, in modelled units (0: none yet).
    largest: f64,
    /// The bands sent, and when the last one measured ended, by the
    /// device's clock.
    sent: u64,
    ended: f64,
}

impl BandTimes {
    /// A new picture: one part-drawn says nothing more.
    pub(super) fn begin(&mut self) {
        if self.worst > 0.0 && self.pictures.last().is_none_or(|p| p.done) {
            self.last_worst = std::mem::take(&mut self.worst);
        }
        self.pictures.retain(|p| p.done);
        self.current = self.current.wrapping_add(1);
        self.pictures.push(Picture { id: self.current, ..Default::default() });
    }

    /// The pipeline about to draw: another's rates say nothing of it.
    pub(super) fn draws(&mut self, key: &str) {
        if self.key != key {
            self.key = key.to_string();
            self.pipeline = self.pipeline.wrapping_add(1);
            (self.worst, self.last_worst, self.largest) = (0.0, 0.0, 0.0);
        }
    }

    /// A modelled unit's cost in milliseconds, as measured (0: not yet).
    fn rate(&self) -> f64 {
        self.worst.max(self.last_worst)
    }

    /// The modelled units a band may hold and take `target_ms`, by what
    /// this pipeline's have cost. `guess`: its model is a guess, so its
    /// first bands hold `first` units and later ones no more than
    /// [`GROWTH`] times the largest measured.
    pub(super) fn holds(&self, target_ms: f32, guess: bool, first: f64) -> f64 {
        let rate = self.rate();
        let by_time = if rate > 0.0 { target_ms as f64 / rate } else { f64::INFINITY };
        by_time.min(if guess { first.max(GROWTH * self.largest) } else { f64::INFINITY })
    }

    /// Whether a band of `units` more would queue too much behind the ones
    /// still out: the caller sends nothing this call. A `guess` waits for
    /// its first measurement.
    pub(super) fn full(&self, units: f64, guess: bool) -> bool {
        let mut out = self.slots.iter().filter(|s| s.state != State::Free).peekable();
        if out.peek().is_none() {
            return false;
        }
        let rate = self.rate();
        // Another pipeline's band has the time it was sent to take.
        let queued: f64 = out.map(|s| if s.pipeline == self.pipeline { s.units * rate } else { s.expected_ms }).sum();
        (guess && rate == 0.0) || queued + units * rate > QUEUED_MS
    }

    /// Ask after the bands submitted since the last call and read those
    /// finished, for `breaker`. Whether one of the current picture's was
    /// slow.
    pub(super) fn poll(&mut self, queue: &Queue, breaker: &Breaker) -> bool {
        let mut slow = false;
        self.slots.sort_by_key(|s| s.order);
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
                // A band's start is stamped while the one before it still
                // runs: it is charged from that one's end.
                Some(ts) => ts.read_pair().map(|(start, end)| {
                    let ms = end - start.max(self.ended.min(end));
                    self.ended = end;
                    ms as f32
                }),
                None => Some(us as f32 / 1000.0),
            };
            if let Some(ms) = ms.filter(|ms| *ms > breaker::SLOW_MS) {
                breaker.slow(ms, s.shift);
                slow |= s.picture == self.current;
            }
            if let Some(ms) = ms {
                let work = if s.timestamps.is_some() { ms } else { (ms - UNTIMED_WAIT_MS).max(0.0) };
                if s.units > 0.0 && s.pipeline == self.pipeline {
                    self.worst = self.worst.max(work as f64 / s.units);
                    self.largest = self.largest.max(s.units);
                }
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
            if p.done && !p.missed && p.held {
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
        self.slots.push(Slot { timestamps: Timestamps::new(device, queue), state: State::Free, done: Arc::new(AtomicU32::new(PENDING)), t0: web_time::Instant::now(), picture: 0, shift: 0, units: 0.0, pipeline: 0, order: 0, expected_ms: 0.0 });
        Some(self.slots.len() - 1)
    }

    /// The timestamps the band's pass writes.
    pub(super) fn writes(&self, slot: Option<usize>) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        slot.and_then(|i| self.slots[i].timestamps.as_ref()).map(Timestamps::writes)
    }

    /// The band recorded: its modelled cost, the halvings it was sent at,
    /// whether the budget `held` it back, and whether it is the picture's
    /// `last`.
    pub(super) fn sent(&mut self, slot: Option<usize>, encoder: &mut CommandEncoder, units: f64, shift: u32, held: bool, last: bool) {
        self.sent += 1;
        let expected_ms = units * self.rate();
        if let Some(s) = slot.map(|i| &mut self.slots[i]) {
            if let Some(ts) = &s.timestamps {
                ts.resolve(encoder);
            }
            s.state = State::Recorded;
            s.done = Arc::new(AtomicU32::new(PENDING));
            s.t0 = web_time::Instant::now();
            s.picture = self.current;
            s.shift = shift;
            s.units = units;
            s.pipeline = self.pipeline;
            s.expected_ms = expected_ms;
            s.order = self.sent;
        }
        if let Some(p) = self.pictures.iter_mut().find(|p| p.id == self.current) {
            p.sent += 1;
            p.missed |= slot.is_none();
            p.held |= held;
            p.done = last;
        }
    }

    pub(super) fn destroy(&self) {
        self.slots.iter().filter_map(|s| s.timestamps.as_ref()).for_each(Timestamps::destroy);
    }
}
