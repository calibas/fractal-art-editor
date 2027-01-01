//! **Resumable orbits** (docs/projects/resumable-orbits.md): an expensive
//! escape-time formula's orbits run in windows of passes across
//! dispatches, each pixel's state kept between them, so no dispatch
//! outruns the driver's watchdog however long one pixel's orbit is.
//!
//! The direct path runs a pixel's whole orbit in one dispatch and bounds a
//! dispatch only by rows (pixels x max_iter at a built-in's cost). The
//! other session's point-vortex and four-body formulas cost hundreds of
//! times a built-in's per pass: 48 pixels took 200 ms to a second, one
//! thread a pixel, and a slightly larger view lost the device.
//!
//! Who resumes: a custom formula whose estimated cost a pixel -- its step
//! weight (`lang::cost`) times `max_iter`, times the relief's extra orbits
//! -- passes [`RESUME_THRESHOLD`], or one a slow direct band marked heavy
//! this session ([`mark_heavy`]). Every built-in and every cheap custom
//! formula keeps the direct path, its shader and its dispatch unchanged.
//!
//! The windows are sized by MEASUREMENT, ROW BY ROW, as `solid_path`'s
//! bands are. Each row keeps its last band's milliseconds a row and the
//! passes they covered ([`ResumeState::price`]): a row's cost only falls as
//! its pixels finish, so that bounds the next window over it (scaled by
//! the passes past those measured; not below them, since a window's fixed
//! part -- the state's load and store, the start, the colour -- does not
//! shrink with fewer passes). A row not yet measured is priced at twice the
//! costliest that is. A band takes rows, eight at a time (a workgroup's),
//! while their prices fit the target.
//!
//! A window takes the passes the whole picture holds in one band, so each
//! dispatch has as many pixels as there are ([`ResumeState::window_passes`]).
//! It takes more, in several even bands, where so few would go mostly to
//! each window's load and store; never more than eight of the costliest
//! rows hold, nor than twice the last window's. It used to take all that
//! those eight rows hold: its bands shrank to eight rows and fewer, and a
//! long orbit's few pixels left most of the card idle (100 x 100 in 5.2 s
//! of GPU time, now 1.4, GTX 1660 SUPER, 2026-12-31).
//!
//! The first band of a render is one pass
//! over the model's rows (the weight times the row's pixels, against
//! [`FIRST_WINDOW_UNITS`]), at most 64k pixels. Each window is measured
//! by GPU timestamps around its pass ([`Timestamps`]) where the device has
//! them, else by the wall clock from its recording to its completion
//! callback less the shortest such span this render (what a window waits
//! besides its work); one is in flight at a time, so each measurement is
//! its own (completion callbacks run when wgpu next looks: several in
//! flight share one timestamp). A pixel
//! finished in an earlier window returns at once, so the windows cost
//! only the pixels still running.
//!
//! Two sizings before this one failed, measured 2026-12-10 on the point-
//! vortex and four-body formulas: a cost a pass for the whole frame pinned
//! windows at one pass (the state's load and store were 100 ms of the
//! CLI's 200 at 640 x 360: 8,000 windows of 106 ms); a fixed part plus a
//! part a pass, for the whole frame, priced a band over long-lived orbits
//! from one over finished pixels, and a 320 x 240 four-body window ran
//! 1.9 s and lost the device.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use wgpu::{
    BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingResource, BindingType, Buffer, BufferBindingType, BufferDescriptor, BufferUsages,
    CommandEncoder, ComputePassDescriptor, ComputePipelineDescriptor, Device, PipelineLayoutDescriptor, Queue, ShaderModuleDescriptor, ShaderSource, ShaderStages, TextureView,
};

use super::{assembler, EscapeParamsGpu, EscapeRenderer};
use crate::config::escape::EscapeConfig;
use crate::escape::custom::Resume;

/// A pixel's estimated cost (step weight x max_iter x orbits, in
/// Mandelbrot steps) past which a render resumes: about a Mandelbrot pixel
/// at 17 million iterations. Every shipped formula at its defaults is far
/// below (the heaviest, Frothy Basin, ~6e4); the point-vortex formula is
/// 7e7, the four-body 3.4e8.
pub const RESUME_THRESHOLD: f64 = 2.0e7;

/// The first band's model budget: pixels x weight x passes. At the
/// four-body formula's measured ~3 ns a weight unit a lane and a
/// thousand lanes at once, about 100 ms; the weight errs high, so in
/// practice less.
const FIRST_WINDOW_UNITS: f64 = 3.0e10;

/// The rows of a workgroup, the fewest a dispatch runs: a band is whole
/// ones, but for the picture's last.
const GROUP_ROWS: u32 = 8;

/// How many times its load and store a window's passes cost at least: what
/// they take is at most a part in this, and one.
const WORK_PER_STORE: f32 = 16.0;

/// How much of the target a window of the whole picture is sized for, so
/// what is measured a little dear does not split off a last thin band.
const WHOLE_FRAME_FILL: f32 = 0.9;

/// A window's GPU-time target when the caller sets none (the app's): a
/// frame's share, with the watchdog's two seconds far away.
const TARGET_MS: f32 = 24.0;

/// Formulas a slow direct band showed to be heavy, this session.
fn heavy() -> &'static Mutex<Vec<String>> {
    static H: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    H.get_or_init(|| Mutex::new(Vec::new()))
}

/// Mark a custom formula heavy for the session: its next render resumes.
/// Shrink-only, as the direct path's band budget is.
pub(super) fn mark_heavy(name: &str) {
    if let Ok(mut h) = heavy().lock() {
        if !h.iter().any(|n| n == name) {
            log::warn!("escape: `{name}` ran a slow direct band; resuming its orbits from now on");
            h.push(name.to_string());
        }
    }
}

fn is_heavy(name: &str) -> bool {
    heavy().lock().is_ok_and(|h| h.iter().any(|n| n == name))
}

/// A window recorded and not yet measured.
struct Pending {
    /// When it was recorded: its measurement runs from here, so it errs
    /// long.
    t0: web_time::Instant,
    passes: u32,
    rows: u32,
    /// Its band's first row.
    y0: u32,
    /// Its completion callback registered (the call after it was
    /// recorded, once the caller has submitted it).
    armed: bool,
    /// Microseconds from `t0` to completion; `u32::MAX` until then.
    done: Arc<AtomicU32>,
    /// It carries GPU timestamps ([`Timestamps`]): measured by those, not
    /// the wall clock.
    timed: bool,
    /// The render it belonged to restarted (a zoom, a pan): it is still
    /// waited for -- its timestamps' staging buffer is mapped once it
    /// lands, and only reading it unmaps it -- but measures nothing.
    /// Dropped instead, the next window copied into the still-mapped
    /// buffer and mapped it again: wgpu's "Buffer is already mapped"
    /// assertion, an aborted app on the first zoom (the user, 2026-12-10).
    stale: bool,
}

/// A window's GPU time, from timestamps written at its pass's start and
/// end, read back once it is done. The wall clock from recording to the
/// completion callback is no measure in the app: the callback runs only
/// when a later frame polls, so every window read a frame or two long --
/// 16 to 33 ms against the app's 24 ms target -- the rows were priced at
/// that, bands shrank to one row and windows to one pass, and the
/// four-body formula took tens of seconds a row (the user, 2026-12-10;
/// the CLI waits on each window, so its measurements were tight).
pub(super) struct Timestamps {
    query_set: wgpu::QuerySet,
    resolve: Buffer,
    staging: Buffer,
    period_ns: f32,
}

impl Timestamps {
    pub(super) fn new(device: &Device, queue: &Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        // A browser's on an Apple GPU are not to be trusted (WASM.md).
        if cfg!(target_arch = "wasm32") && crate::gpu::device::apple_gpu() {
            return None;
        }
        let buffer = |label, usage| device.create_buffer(&BufferDescriptor { label: Some(label), size: 16, usage, mapped_at_creation: false });
        Some(Timestamps {
            query_set: device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("Escape Resume Timestamps"), ty: wgpu::QueryType::Timestamp, count: 2 }),
            resolve: buffer("Escape Resume Timestamp Resolve", BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
            staging: buffer("Escape Resume Timestamp Staging", BufferUsages::COPY_DST | BufferUsages::MAP_READ),
            period_ns: queue.get_timestamp_period(),
        })
    }

    /// The writes of the pass measured.
    pub(super) fn writes(&self) -> wgpu::ComputePassTimestampWrites<'_> {
        wgpu::ComputePassTimestampWrites { query_set: &self.query_set, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }
    }

    /// The pair just written, copied to where [`Self::map`] reads it.
    pub(super) fn resolve(&self, encoder: &mut CommandEncoder) {
        encoder.resolve_query_set(&self.query_set, 0..2, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.staging, 0, 16);
    }

    /// Ask for the copy, once it is submitted.
    pub(super) fn map(&self, then: impl FnOnce(bool) + Send + 'static) {
        self.staging.slice(..).map_async(wgpu::MapMode::Read, move |r| then(r.is_ok()));
    }

    pub(super) fn destroy(&self) {
        self.resolve.destroy();
        self.staging.destroy();
    }

    /// The mapped pair's span in milliseconds; `None` for a pair that
    /// makes no sense (an end before its start, nothing written).
    pub(super) fn read(&self) -> Option<f32> {
        self.read_pair().map(|(start, end)| (end - start) as f32)
    }

    /// The mapped pair itself, in milliseconds of the device's clock.
    pub(super) fn read_pair(&self) -> Option<(f64, f64)> {
        let pair = {
            let view = self.staging.slice(..).get_mapped_range();
            let start = u64::from_le_bytes(view[0..8].try_into().ok()?);
            let end = u64::from_le_bytes(view[8..16].try_into().ok()?);
            (end > start).then_some((start, end))
        };
        self.staging.unmap();
        let ms = |t: u64| t as f64 * self.period_ns as f64 * 1e-6;
        pair.map(|(start, end)| (ms(start), ms(end)))
    }
}

/// The resumable path's state on the renderer.
#[derive(Default)]
pub(super) struct ResumeState {
    buffer: Option<Buffer>,
    bytes: u64,
    params: Option<Buffer>,
    layout: Option<BindGroupLayout>,
    /// The window in progress: its first pass, its end, its passes.
    next: u32,
    window_end: u32,
    passes: u32,
    /// The windows begun this render, and what the second cost over the
    /// whole picture: its load and store, and two passes. (The first also
    /// starts every orbit, which for some formulas is most of the work.)
    windows: u32,
    store_ms: Option<f32>,
    /// The next row of that window, and the last band's rows.
    band_y: u32,
    rows: u32,
    pending: Option<Pending>,
    /// GPU timestamps, where the device has them; tried once.
    timestamps: Option<Timestamps>,
    timestamps_tried: bool,
    /// Without timestamps: the shortest wall-clock window this render, the
    /// floor of what a window waits besides its work, taken off each.
    wall_floor_ms: Option<f32>,
    /// Each row's last measurement: its band's milliseconds a row and the
    /// passes they covered (0 passes: not measured since the render
    /// restarted). A row's cost only falls as its pixels finish, so the
    /// last measurement bounds the next.
    row_cost: Vec<(f32, u32)>,
}

impl ResumeState {
    pub(super) fn destroy(&self) {
        if let Some(b) = &self.buffer {
            b.destroy();
        }
        if let Some(ts) = &self.timestamps {
            ts.destroy();
        }
        if let Some(b) = &self.params {
            b.destroy();
        }
    }

    pub(super) fn bytes(&self) -> u64 {
        self.buffer.as_ref().map_or(0, |b| b.size()) + self.params.as_ref().map_or(0, |b| b.size())
    }

    /// What row `r` costs over `passes` passes, in milliseconds, from its
    /// last measurement: `t (passes / p)` past the passes measured, `t`
    /// below them (its fixed part does not shrink, its part a pass does
    /// not grow) -- an upper bound either way. A row not measured is priced
    /// at twice the costliest that is; `None` before any is.
    fn price(&self, r: u32, passes: u32) -> Option<f32> {
        let at = |(t, p): (f32, u32)| t * (passes as f32 / p as f32).max(1.0);
        match self.row_cost.get(r as usize) {
            Some(&(t, p)) if p > 0 => Some(at((t, p))),
            _ => self.row_cost.iter().filter(|(_, p)| *p > 0).map(|&c| at(c)).reduce(f32::max).map(|w| 2.0 * w),
        }
    }

    /// The passes the next window runs, in a picture whose rows were all
    /// measured by the last (the module's docs). One before that.
    fn window_passes(&mut self, target: f32) -> u32 {
        let Some(worst) = self.worst_per_pass() else { return 1 };
        let (frame, frame_pass) = self.row_cost.iter().filter(|(_, p)| *p > 0).fold((0.0, 0.0), |(ms, per), &(t, p)| (ms + t, per + t / p as f32));
        if self.windows == 2 {
            self.store_ms = Some(frame);
        }
        let whole = WHOLE_FRAME_FILL * target / frame_pass.max(1e-9);
        let store = self.store_ms.map_or(0.0, |s| WORK_PER_STORE * s / frame_pass.max(1e-9));
        let held = target / (GROUP_ROWS as f32 * worst.max(1e-9));
        (whole.max(store).min(held) as u32).clamp(1, self.passes.max(1).saturating_mul(2))
    }

    /// The rows of the next band, from `band_y` in a picture of `h`, every
    /// one priced: what is left of the window in as few bands as hold it,
    /// each its share, in whole workgroups -- one at least, since a
    /// dispatch runs nothing less, and rows it ran past an uneven band's
    /// end would run this window again in the next.
    fn band_rows(&self, h: u32, target: f32) -> u32 {
        let group = |r: u32| -> f32 { (r..(r + GROUP_ROWS).min(h)).map(|r| self.price(r, self.passes).unwrap_or(f32::MAX)).sum() };
        let left: f32 = (self.band_y..h).step_by(GROUP_ROWS as usize).map(group).sum();
        let bands = (left / target).ceil();
        let share = if bands > 1.0 { left / bands } else { f32::INFINITY };
        let mut sum = 0.0;
        let mut r = self.band_y;
        while r < h {
            let c = group(r);
            if r > self.band_y && (sum >= share || sum + c > target) {
                break;
            }
            sum += c;
            r = (r + GROUP_ROWS).min(h);
        }
        r - self.band_y
    }

    /// The costliest row's milliseconds a pass, its fixed part counted in
    /// (so high): what bounds a window's passes.
    fn worst_per_pass(&self) -> Option<f32> {
        let measured = self.row_cost.iter().filter(|(_, p)| *p > 0).map(|&(t, p)| t / p as f32).reduce(f32::max)?;
        let unmeasured = self.row_cost.iter().any(|(_, p)| *p == 0);
        Some(if unmeasured { 2.0 * measured } else { measured })
    }
}

impl EscapeRenderer {
    /// The formula's resumable form, when this render should resume: a
    /// custom formula estimated past [`RESUME_THRESHOLD`] a pixel, or one
    /// marked heavy.
    pub(super) fn resume_route(&self, escape: &EscapeConfig) -> Option<Resume> {
        let r = super::super::custom::resume(&escape.formula)?;
        #[cfg(test)]
        if self.deny_resumable {
            return None;
        }
        #[cfg(test)]
        if self.force_resumable {
            return Some(r);
        }
        let orbits = if escape.shading.wants_offset_orbits() { 3.0 } else { 1.0 };
        (r.weight * escape.max_iter.max(1) as f64 * orbits >= RESUME_THRESHOLD || is_heavy(&escape.formula)).then_some(r)
    }

    /// One call of a resumable render: a band of the current window of
    /// passes, or nothing while the last one is in flight. `None` where the
    /// state does not fit this device (the caller renders direct);
    /// otherwise whether the render is done, as `render` reports it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_resumable(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        escape: &EscapeConfig,
        palette_view: &TextureView,
        palette_generation: u64,
        params: &mut EscapeParamsGpu,
        resume: Resume,
        results_active: bool,
        iterate_key: Option<String>,
    ) -> Option<bool> {
        let formula = super::super::get_formula(&escape.formula);
        let coloring = super::super::get_coloring(&escape.coloring);
        let layer = super::super::layer_of(escape);
        let analytic = escape.wants_derivative();
        let (w, h) = (self.width.max(1), self.height.max(1));
        let limits = device.limits();
        let sized = |interior: bool| {
            let words = assembler::resumable_words(formula, coloring, layer, interior, analytic, resume);
            let bytes = w as u64 * h as u64 * words as u64 * 4;
            (interior, words, bytes, bytes <= limits.max_storage_buffer_binding_size as u64 && bytes <= limits.max_buffer_size)
        };
        // The repeat check's snapshot is given up before the state is.
        #[cfg(test)]
        let wanted = !self.disable_interior;
        #[cfg(not(test))]
        let wanted = true;
        let (mut interior, mut words, mut bytes, mut fits) = sized(wanted);
        if interior && !fits {
            (interior, words, bytes, fits) = sized(false);
        }
        if !fits {
            log::warn!("escape: a resumable render's state ({} MB) does not fit this device; rendering direct", bytes >> 20);
            return None;
        }
        self.ensure_resume_buffer(device, bytes);

        let key = format!("{}|resume{words}", self.band_key(escape, palette_generation));
        if self.chunk_key.as_deref() != Some(key.as_str()) {
            self.chunk_key = Some(key);
            let rs = &mut self.resume;
            rs.next = 0;
            rs.window_end = 0;
            rs.passes = 0;
            rs.windows = 0;
            rs.store_ms = None;
            rs.band_y = 0;
            rs.rows = 0;
            // The window in flight is finished with, not forgotten (see
            // `Pending::stale`).
            if let Some(p) = rs.pending.as_mut() {
                p.stale = true;
            }
            rs.row_cost.clear();
            rs.wall_floor_ms = None;
            super::super::diag::update(|d| {
                d.restarts += 1;
                d.inflight_frames = 0;
            });
            if self.diag_settle_start.is_none() {
                self.diag_settle_start = Some(web_time::Instant::now());
            }
        }

        // The last window: armed once submitted, measured once done. Until
        // then nothing new goes out.
        if !self.resume.timestamps_tried {
            self.resume.timestamps_tried = true;
            self.resume.timestamps = Timestamps::new(device, queue);
        }
        if let Some(p) = self.resume.pending.as_mut() {
            if !p.armed {
                let (done, t0) = (p.done.clone(), p.t0);
                match self.resume.timestamps.as_ref().filter(|_| p.timed) {
                    // Its timestamps mapped: done when they land.
                    Some(ts) => ts.map(move |ok| {
                        let us = if ok { t0.elapsed().as_micros().min(u32::MAX as u128 - 2) as u32 } else { u32::MAX - 1 };
                        done.store(us, Ordering::Release);
                    }),
                    None => queue.on_submitted_work_done(move || {
                        done.store(t0.elapsed().as_micros().min(u32::MAX as u128 - 2) as u32, Ordering::Release);
                    }),
                }
                p.armed = true;
                return Some(false);
            }
            let us = p.done.load(Ordering::Acquire);
            if us == u32::MAX {
                return Some(false);
            }
            let wall = us as f32 / 1000.0;
            // Read (so unmapped) whether or not it still counts.
            let gpu = if p.timed && us != u32::MAX - 1 { self.resume.timestamps.as_ref().and_then(Timestamps::read) } else { None };
            if p.stale {
                self.resume.pending = None;
                return Some(false);
            }
            let ms = match gpu {
                Some(ms) => ms,
                None => {
                    // The wall clock, less what a window waits besides its
                    // work (the shortest this render, most of which is
                    // that wait).
                    let floor = self.resume.wall_floor_ms.map_or(wall, |f| f.min(wall));
                    self.resume.wall_floor_ms = Some(floor);
                    (wall - 0.8 * floor).max(wall * 0.2)
                }
            };
            log::debug!("escape resume: {} passes x {} rows in {ms:.1} ms ({}; {wall:.1} ms wall)", p.passes, p.rows, if gpu.is_some() { "timestamps" } else { "wall clock" });
            let (passes, rows, y0) = (p.passes.max(1), p.rows.max(1), p.y0);
            self.resume.pending = None;
            let rs = &mut self.resume;
            rs.row_cost.resize(self.height.max(1) as usize, (0.0, 0));
            for r in y0..(y0 + rows).min(self.height.max(1)) {
                rs.row_cost[r as usize] = (ms / rows as f32, passes);
            }
        }

        let target = if self.chunk_target_ms > 0.0 { self.chunk_target_ms } else { TARGET_MS };
        let max_iter = escape.max_iter.max(1);
        let rs = &mut self.resume;
        rs.row_cost.resize(h as usize, (0.0, 0));
        if rs.band_y == 0 {
            rs.passes = rs.window_passes(target);
            rs.windows += 1;
            rs.window_end = rs.next.saturating_add(rs.passes).min(max_iter);
        }
        // Before any measurement, the model's band, at most 64k pixels (the
        // model knows the formula's step, not the state's load and store,
        // which at 1080p cost a second a pass).
        let rows = if rs.price(rs.band_y, rs.passes).is_some() {
            rs.band_rows(h, target)
        } else {
            let model = (FIRST_WINDOW_UNITS / (w as f64 * resume.weight.max(0.1))) as u32;
            (model.min(65_536 / w) / GROUP_ROWS).max(1) * GROUP_ROWS
        }
        .min(h - rs.band_y);
        let (band_y, iter_start, iter_end) = (rs.band_y, rs.next, rs.window_end);

        params.tile_y0 = band_y;
        queue.write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(params));
        let pipeline_key = self.ensure_resume_pipeline(device, escape, resume, words, interior);
        let rp = self.resume.params.as_ref().expect("made with the buffer");
        queue.write_buffer(rp, 0, bytemuck::cast_slice(&[iter_start, iter_end, 0u32, 0u32]));
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Escape Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: self.params_buffer.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&self.output_view) },
                BindGroupEntry { binding: 2, resource: BindingResource::TextureView(palette_view) },
                BindGroupEntry { binding: 3, resource: BindingResource::Sampler(&self.palette_sampler) },
                BindGroupEntry { binding: 4, resource: BindingResource::TextureView(&self.height_view) },
                BindGroupEntry { binding: 5, resource: self.results_binding() },
                BindGroupEntry { binding: 14, resource: BindingResource::TextureView(self.loop_texture_view()) },
            ],
        });
        let resume_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Escape Resume Bind Group"),
            layout: self.resume.layout.as_ref().expect("made with the buffer"),
            entries: &[
                BindGroupEntry { binding: 0, resource: self.resume.buffer.as_ref().expect("made above").as_entire_binding() },
                BindGroupEntry { binding: 1, resource: rp.as_entire_binding() },
            ],
        });
        let timed = self.resume.timestamps.is_some();
        {
            let pipeline = &self.pipelines[&pipeline_key];
            let writes = self.resume.timestamps.as_ref().map(Timestamps::writes);
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Escape Resume Pass"), timestamp_writes: writes });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            if let Some(l) = self.lens_gpu.as_ref() {
                pass.set_bind_group(2, l.bind_group(), &[]);
            }
            pass.set_bind_group(3, &resume_group, &[]);
            pass.dispatch_workgroups(w.div_ceil(8), rows.div_ceil(GROUP_ROWS), 1);
        }
        if let Some(ts) = self.resume.timestamps.as_ref() {
            ts.resolve(encoder);
        }
        self.run_resolve(device, queue, encoder, escape);

        let rs = &mut self.resume;
        rs.pending = Some(Pending { t0: web_time::Instant::now(), passes: iter_end - iter_start, rows, y0: band_y, armed: false, done: Arc::new(AtomicU32::new(u32::MAX)), timed, stale: false });
        rs.rows = rows;
        rs.band_y = band_y + rows;
        if rs.band_y >= h {
            rs.band_y = 0;
            rs.next = iter_end;
        }
        let mut done = rs.band_y == 0 && rs.next >= max_iter;
        self.last_path = "resumable";
        super::super::diag::update(|d| {
            d.path = "resumable";
            d.last_chunk_iters = iter_end - iter_start;
            d.inflight_frames += 1;
            if done {
                d.settle_frames = d.inflight_frames;
                d.inflight_frames = 0;
            }
        });
        super::RENDER_WANT.store(if done { 0 } else { max_iter }, Ordering::Relaxed);
        super::RENDER_DONE.store(iter_start, Ordering::Relaxed);
        if done {
            if let Some(t0) = self.diag_settle_start.take() {
                super::super::diag::update(|d| d.settle_ms = t0.elapsed().as_secs_f32() * 1000.0);
            }
            if results_active {
                self.results_key = iterate_key.clone();
            }
            if !self.contrast_in_frame(device, queue, encoder, escape, palette_view, iterate_key.as_deref(), false) {
                done = false;
            }
            // A repeat of the same render starts from the first pass.
            self.chunk_key = None;
            self.resume.next = 0;
            self.resume.band_y = 0;
        }
        Some(done)
    }

    /// The state buffer (`bytes` at least), its window's uniform and
    /// their layout, made on first use.
    fn ensure_resume_buffer(&mut self, device: &Device, bytes: u64) {
        let rs = &mut self.resume;
        if rs.buffer.is_none() || rs.bytes < bytes {
            if let Some(old) = rs.buffer.take() {
                old.destroy();
            }
            rs.buffer = Some(device.create_buffer(&BufferDescriptor { label: Some("Escape Resume State"), size: bytes.max(16), usage: BufferUsages::STORAGE, mapped_at_creation: false }));
            rs.bytes = bytes;
            // A new buffer holds no state: the render starts over.
            self.chunk_key = None;
        }
        let rs = &mut self.resume;
        if rs.params.is_none() {
            rs.params = Some(device.create_buffer(&BufferDescriptor { label: Some("Escape Resume Window"), size: 16, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST, mapped_at_creation: false }));
        }
        if rs.layout.is_none() {
            let entry = |binding: u32, ty: BufferBindingType| BindGroupLayoutEntry {
                binding,
                visibility: ShaderStages::COMPUTE,
                ty: BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            };
            rs.layout = Some(device.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: Some("Escape Resume Layout"),
                entries: &[entry(0, BufferBindingType::Storage { read_only: false }), entry(1, BufferBindingType::Uniform)],
            }));
        }
    }

    /// The resumable pipeline for this config, compiled on first use: the
    /// direct pipeline's identity, the state's size and the window's group.
    fn ensure_resume_pipeline(&mut self, device: &Device, escape: &EscapeConfig, resume: Resume, words: u32, interior: bool) -> String {
        let formula = super::super::get_formula(&escape.formula);
        let coloring = super::super::get_coloring(&escape.coloring);
        let layer = super::super::layer_of(escape);
        let damped = escape.is_damped();
        let analytic = escape.wants_derivative();
        let registry = crate::variations::global_registry();
        let lens_src = super::super::lens::lens_source(escape, &registry);
        let key = format!(
            "resume{words}|{interior}|{}|{}|{}|{}|{}|{}",
            formula.name,
            coloring.name,
            layer.map_or("", |l| l.name),
            damped,
            analytic,
            super::super::lens::lens_key(escape, &registry),
        );
        if !self.pipelines.contains_key(&key) {
            let source = assembler::assemble_resumable(formula, coloring, layer, damped, interior, analytic, lens_src.as_deref(), resume);
            let module = device.create_shader_module(ShaderModuleDescriptor { label: Some(&format!("Escape Shader {key}")), source: ShaderSource::Wgsl(source.into()) });
            let resume_layout = self.resume.layout.as_ref().expect("made with the buffer");
            let lens = lens_src.is_some().then_some(&self.lens_bind_group_layout);
            let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("Escape Resume Pipeline Layout"),
                bind_group_layouts: &[Some(&self.bind_group_layout), None, lens, Some(resume_layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(&format!("Escape Pipeline {key}")),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("escape_main"),
                compilation_options: Default::default(),
                cache: None,
            });
            self.pipelines.insert(key.clone(), pipeline);
        }
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A render of `h` rows played out against a card whose bands cost
    /// `store` a row and `pass` a row a pass: every window's passes and
    /// rows, until `max_iter`.
    fn play(h: u32, max_iter: u32, target: f32, store: f32, pass: impl Fn(u32) -> f32) -> Vec<(u32, u32, f32)> {
        let mut rs = ResumeState { row_cost: vec![(0.0, 0); h as usize], ..Default::default() };
        let mut bands = Vec::new();
        while rs.next < max_iter {
            if rs.band_y == 0 {
                rs.passes = rs.window_passes(target);
                rs.windows += 1;
                rs.window_end = (rs.next + rs.passes).min(max_iter);
            }
            let rows = if rs.price(rs.band_y, rs.passes).is_some() { rs.band_rows(h, target) } else { h - rs.band_y };
            let passes = rs.window_end - rs.next;
            let ms: f32 = (rs.band_y..rs.band_y + rows).map(|r| store + pass(r) * passes as f32).sum();
            for r in rs.band_y..rs.band_y + rows {
                rs.row_cost[r as usize] = (ms / rows as f32, passes);
            }
            bands.push((passes, rows, ms));
            rs.band_y += rows;
            if rs.band_y >= h {
                rs.band_y = 0;
                rs.next = rs.window_end;
            }
        }
        bands
    }

    /// A picture that fits the target runs whole, window after window: its
    /// bands used to shrink to eight rows, too few pixels to fill the card.
    #[test]
    fn a_small_picture_resumes_whole() {
        let bands = play(104, 100_000, 200.0, 0.001, |_| 0.0001);
        assert!(bands.iter().all(|&(_, rows, _)| rows == 104), "{bands:?}");
        assert!(bands.iter().all(|&(.., ms)| ms <= 200.0), "{bands:?}");
        let full = bands.iter().filter(|&&(.., ms)| ms > 150.0).count();
        assert!(full >= 5, "the windows never fill the target: {bands:?}");
    }

    /// Where the load and store are most of a pass, a window takes the
    /// passes that outweigh them, in even bands that keep the target.
    #[test]
    fn dear_stores_are_outweighed() {
        // 24 ms a frame's share, and 100 ms to load and store the picture.
        let bands = play(1080, 50_000, 24.0, 100.0 / 1080.0, |_| 2.0 / 1080.0);
        let (mut work, mut store) = (0.0, 0.0);
        // Past the first, which nothing measured yet prices.
        for &(passes, rows, ms) in &bands[1..] {
            store += rows as f32 * 100.0 / 1080.0;
            work += rows as f32 * passes as f32 * 2.0 / 1080.0;
            assert!(ms <= 24.0 * 1.01, "{passes} passes x {rows} rows: {ms} ms");
        }
        assert!(store < 0.12 * work, "{store} ms of stores for {work} ms of work");
        // No scrap of a band at a window's end.
        let late = &bands[bands.len() / 2..];
        let (few, many) = late.iter().fold((u32::MAX, 0), |(a, b), &(_, r, _)| (a.min(r), b.max(r)));
        assert!(few * 2 >= many, "uneven bands, {few} to {many} rows");
    }

    /// A few rows far dearer than the rest never hold more than the target.
    #[test]
    fn dear_rows_bound_a_window() {
        let bands = play(512, 20_000, 24.0, 0.002, |r| if (200..216).contains(&r) { 0.05 } else { 0.0005 });
        for &(passes, rows, ms) in &bands {
            assert!(ms <= 24.0 * 2.1, "{passes} passes x {rows} rows: {ms} ms");
        }
    }
}
