//! **How a plan follows the view** (docs/archive/projects/plan-reuse.md): the app's
//! frame loop -- sync, a compute pass, a wait, with background planning --
//! on a flame whose plan is made in the background, through a few moves of
//! the view; what was on screen and when, and what was thrown away.
#![cfg(test)]

use crate::config::FractalConfig;
use crate::renderer::FlameRenderer;
use crate::scene::transforms::RenderMode;
use std::time::{Duration, Instant};

pub(crate) fn device() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        force_fallback_adapter: false,
        compatible_surface: None,
    }))
    .expect("adapter");
    let al = adapter.limits();
    let mut limits = wgpu::Limits::default();
    limits.max_storage_buffers_per_shader_stage = al.max_storage_buffers_per_shader_stage;
    limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
    limits.max_buffer_size = al.max_buffer_size;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("plan gate"),
        required_features: wgpu::Features::CLEAR_TEXTURE,
        required_limits: limits,
        ..Default::default()
    }))
    .expect("device")
}

/// A bundled preset's flame, by name.
pub(crate) fn preset(name: &str) -> Option<FractalConfig> {
    let text = std::fs::read_to_string("assets/presets.fae").ok()?;
    let all: Vec<FractalConfig> = serde_json::from_str(&text).ok()?;
    all.into_iter().find(|c| c.flame.name == name)
}

/// What one move of the view cost.
pub(crate) struct Move {
    pub what: &'static str,
    /// Seconds from the move to: the first frame a plan that covers the
    /// view drew; the last plan applied; planning stopped.
    pub lit: Option<f64>,
    pub last_plan: Option<f64>,
    pub idle: Option<f64>,
    /// Plans applied; how many of them restarted the picture; and the
    /// frames drawn before the last restart: the work thrown away.
    pub applied: usize,
    pub restarts: usize,
    pub frames_before_last: usize,
    pub frames: usize,
    pub slowest_ms: f64,
    pub state: String,
    /// The share of forced samples landing in the frame at the end, where
    /// the plan learns its rates.
    pub landing: Option<f64>,
}

/// The app's loop on `cfg` for up to `hold`, or until planning has been
/// idle a second: frames drawn as the app draws them, the picture
/// restarted where a plan is applied.
pub(crate) fn follow(device: &wgpu::Device, queue: &wgpu::Queue, r: &mut FlameRenderer, cfg: &FractalConfig, what: &'static str, at_least: Duration, hold: Duration) -> Move {
    let t0 = Instant::now();
    let mut m = Move { what, lit: None, last_plan: None, idle: None, applied: 0, restarts: 0, frames_before_last: 0, frames: 0, slowest_ms: 0.0, state: String::new(), landing: None };
    let mut idle_from: Option<Instant> = None;
    {
        // The view moved: the picture starts again.
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("move") });
        r.reset(&mut enc, queue, 256, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor);
        queue.submit(Some(enc.finish()));
    }
    while t0.elapsed() < hold {
        let t = Instant::now();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        if r.sync_cylinders(device, queue, cfg) {
            r.load_config(device, &mut enc, queue, cfg, &cfg.palette, 1, 0);
        }
        if r.take_plan_arrived() {
            m.applied += 1;
            m.last_plan = Some(t0.elapsed().as_secs_f64());
        }
        if r.take_picture_restart() {
            m.restarts += 1;
            m.frames_before_last = m.frames;
            r.reset(&mut enc, queue, 256, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor);
        }
        // The app's cap (tracker P10): the shortest dispatch while a plan
        // the view waits for is made.
        let ipt = if r.plan_caps_the_render() { 64 } else { 256 };
        r.compute_pass(
            &mut enc, queue, device, 64, ipt, 0, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor, false,
            false,
        );
        r.update_density_stats(device, queue, &mut enc);
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        m.frames += 1;
        if m.lit.is_none() && r.plan_covers_view(cfg) {
            m.lit = Some(t0.elapsed().as_secs_f64());
        }
        if m.frames > 3 && !r.plans_running() {
            m.slowest_ms = m.slowest_ms.max(t.elapsed().as_secs_f64() * 1e3);
        }
        if r.plans_running() || t0.elapsed() < Duration::from_millis(400) {
            idle_from = None;
        } else {
            let since = *idle_from.get_or_insert_with(Instant::now);
            m.idle.get_or_insert((since - t0).as_secs_f64());
            if since.elapsed() > Duration::from_secs(1) && t0.elapsed() >= at_least {
                break;
            }
        }
        if idle_from.is_none() {
            m.idle = None;
        }
    }
    m.state = format!("{:?}", r.targeting_state()).chars().take(60).collect();
    m.landing = r.rate_landing().filter(|l| l.1 > 0).map(|l| l.0);
    m
}

fn show(name: &str, moves: &[Move]) {
    let s = |x: Option<f64>| x.map_or("    -".to_string(), |v| format!("{v:5.2}"));
    println!("{name}");
    println!("  move                 lit at  last plan  idle at  plans  restarts  frames lost / drawn  slowest frame  landing  state");
    for m in moves {
        println!(
            "  {:<19}  {}s     {}s   {}s  {:>5}  {:>8}  {:>11} / {:<5}  {:>9.1} ms  {:>7}  {}",
            m.what,
            s(m.lit),
            s(m.last_plan),
            s(m.idle),
            m.applied,
            m.restarts,
            m.frames_before_last,
            m.frames,
            m.slowest_ms,
            m.landing.map_or("-".to_string(), |l| format!("{l:.3}")),
            m.state
        );
    }
}

/// The moves measured: arriving and being left alone; pans of a
/// twentieth, a quarter and a half of the view, each left as soon as
/// planning rests; the last of them held still; then a zoom in by two and
/// out by two. Each with how long the view is held at the least.
pub(crate) fn moves(cfg: &FractalConfig) -> Vec<(&'static str, FractalConfig, Duration)> {
    let w = 4.0 / cfg.zoom as f64;
    let at = |what: &'static str, zoom: f32, dx: f64, secs: u64| {
        let mut c = cfg.clone();
        c.zoom = zoom;
        c.pan_x = cfg.pan_x + dx;
        (what, c, Duration::from_secs(secs))
    };
    vec![
        at("arrive", cfg.zoom, 0.0, 0),
        at("pan 1/20 of a view", cfg.zoom, w * 0.05, 0),
        at("pan 1/4 more", cfg.zoom, w * 0.30, 0),
        at("pan 1/2 more", cfg.zoom, w * 0.80, 0),
        at("...and held still", cfg.zoom, w * 0.80, 6),
        at("zoom in 2x", cfg.zoom * 2.0, w * 0.80, 0),
        at("zoom out 2x", cfg.zoom, w * 0.80, 0),
        at("zoom out 2x again", cfg.zoom / 2.0, w * 0.80, 0),
    ]
}

/// A renderer in the app's shape for `cfg`.
pub(crate) fn renderer(device: &wgpu::Device, queue: &wgpu::Queue, cfg: &FractalConfig) -> FlameRenderer {
    let mut r = FlameRenderer::with_palette_size(device, queue, wgpu::TextureFormat::Rgba8Unorm, 1280, 720, &cfg.flame, cfg.palette_size);
    r.set_background_planning(true);
    r.set_rate_learning(true);
    r.set_cap_for_plans_ahead(std::env::var("NO_CAP_AHEAD").is_err());
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("load") });
    r.load_config(device, &mut enc, queue, cfg, &cfg.palette, 1, 0);
    queue.submit(Some(enc.finish()));
    r
}

/// **Step 0 of plan-reuse.md: what a move of the view costs today.**
/// Julian Disc at 80,000 (the case reported: ten seconds a plan, and ten
/// more for a slight pan), Grand Julian deep, and the ladder's nonlinear
/// flame. Prints; asserts nothing.
#[test]
#[ignore = "needs a GPU; a measurement that prints"]
fn what_a_move_of_the_view_costs() {
    let (device, queue) = device();
    let only = std::env::var("MOVES_ONLY").ok();
    let reg = || crate::variations::global_registry();
    let mut cases: Vec<(String, FractalConfig)> = Vec::new();
    for (name, zoom) in [("Julian Disc", 80_000.0f32), ("Grand Julian", 1.0e6)] {
        let Some(mut cfg) = preset(name) else { continue };
        cfg.render_mode = RenderMode::TwoD;
        cfg.cylinder_targeting = true;
        cfg.zoom = zoom;
        let at = match crate::scene::backward::Backward::read(&cfg.flame, &reg()) {
            Ok(b) => b.sample_point(0.75),
            Err(why) => {
                println!("{name}: the walk does not read it: {why}");
                continue;
            }
        };
        (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
        cases.push((format!("{name} at {zoom}"), cfg));
    }
    // A flame the ladder plans: the nonlinear one its gates write
    // (`write_the_nonlinear_flame_to_try`), where it has been written.
    for zoom in [3000.0f32, 20_000.0] {
        let Ok(text) = std::fs::read_to_string("output/ladder/nonlinear.fae") else { break };
        let Ok(mut cfg) = serde_json::from_str::<FractalConfig>(&text) else { break };
        cfg.zoom = zoom;
        cases.push((format!("the ladder's nonlinear flame at {zoom}"), cfg));
    }
    for (name, cfg) in cases {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let mut r = renderer(&device, &queue, &cfg);
        // A move whose planning never rests is held this long, and said.
        let hold = Duration::from_secs(std::env::var("MOVES_HOLD").ok().and_then(|s| s.parse().ok()).unwrap_or(60));
        let out: Vec<Move> = moves(&cfg)
            .into_iter()
            .map(|(what, c, at_least)| {
                let m = follow(&device, &queue, &mut r, &c, what, at_least, hold);
                if m.idle.is_none() {
                    println!("  {name}, {what}: planning did not rest in {} s", hold.as_secs());
                }
                m
            })
            .collect();
        show(&name, &out);
    }
}

/// **A plan replaced mid-picture keeps the picture** (plan-reuse.md, part
/// A). A view's wide plan (the standby's disc, twice the radius) drawn for
/// half the frames and its tight plan for the rest, nothing restarted,
/// against the tight plan drawn throughout: one picture, by density. The
/// buffer counts each dispatch at what it stood for, where it used to
/// count every sample at the current plan's scale -- which would read this
/// render dim by the factor printed.
#[test]
#[ignore = "needs a GPU"]
fn a_plan_replaced_mid_picture_keeps_the_picture() {
    use crate::renderer::density_gates::{compare_blocks, print_compared, render_blocks, Run};
    use crate::scene::backward::PlanOptions;
    use crate::scene::cylinder::{Cylinders, View};
    const N: u32 = 256;
    let (device, queue) = device();
    let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
    let mut judged = 0;
    let mut failures = Vec::new();
    for (name, zoom) in [("Julian Disc", 300.0f32), ("Julian Disc", 3000.0), ("Grand Julian", 2000.0)] {
        let Some(mut cfg) = preset(name) else { continue };
        cfg.render_mode = RenderMode::TwoD;
        cfg.zoom = zoom;
        // Levels on, as it is by default: its thresholds are multiples of
        // the frame's mean density, which is the count that would drift
        // if a wide plan's samples were counted as a tight plan's (the
        // reason this was not done before: tracker P7).
        cfg.levels_enabled = true;
        let reg = crate::variations::global_registry();
        let at = crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75);
        (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
        let view = View::of(zoom as f64, at, N, N);
        let plan = |v: View| Cylinders::plan_opts(&cfg.flame, &reg, v, PlanOptions { gpu: Some(&planner), ..Default::default() });
        let (Ok(tight), Ok(wide)) = (plan(view), plan(View { radius: view.radius * 2.0, ..view })) else {
            println!("{name} at {zoom}: no plan");
            continue;
        };
        drop(reg);
        let (mt, mw) = (1.0 / tight.iteration_scale(), 1.0 / wide.iteration_scale());
        println!("{name} at {zoom}: tight {} words, wide {} words; the old count would read {:.3} of the density", tight.words.len(), wide.words.len(), (mt / mw + 1.0) / 2.0);
        let throughout = render_blocks(&device, &queue, &cfg, N, &Run { plan: Some(&tight), frames: 8, ..Default::default() });
        let replaced = render_blocks(&device, &queue, &cfg, N, &Run { plan: Some(&wide), frames: 8, then: Some((&tight, 4)), ..Default::default() });
        let c = compare_blocks(&replaced.density, &throughout.density, &throughout.density);
        print_compared(&format!("{name} at {zoom}, wide then tight against tight throughout"), &c);
        judged += 1;
        for tier in &c.pooled[..2] {
            let (tier_name, blocks, x, sx, y, sy, _) = *tier;
            if blocks == 0 {
                continue;
            }
            let ratio = x / y.max(f64::MIN_POSITIVE);
            let noise = sx / x.max(1e-300) + sy / y.max(1e-300);
            if (ratio - 1.0).abs() > 0.005 + 3.0 * noise {
                failures.push(format!("{name} at {zoom}: {tier_name} ratio {ratio:.4}"));
            }
        }
        if c.over_5 > (c.judged / 50).max(1) {
            failures.push(format!("{name} at {zoom}: {} of {} blocks over 5", c.over_5, c.judged));
        }
        // The pictures themselves, through the tone map and Levels: the
        // mean of each channel over the frame, and how far apart pixel by
        // pixel against two renders of the tight plan throughout.
        let again = render_blocks(&device, &queue, &cfg, N, &Run { plan: Some(&tight), frames: 8, reps: 1, ..Default::default() });
        let mean = |img: &[u8]| (0..3).map(|k| img.chunks_exact(4).map(|p| p[k] as f64).sum::<f64>() / (img.len() / 4) as f64).collect::<Vec<_>>();
        let apart = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(x, y)| (*x as f64 - *y as f64).abs()).sum::<f64>() / a.len() as f64;
        let (m_r, m_t) = (mean(&replaced.image), mean(&throughout.image));
        let (d, noise) = (apart(&replaced.image, &throughout.image), apart(&again.image, &throughout.image));
        println!("    tone-mapped, Levels on: channel means {m_r:.2?} against {m_t:.2?}; pixels {d:.2} grey levels apart, two renders of the tight plan {noise:.2}");
        for k in 0..3 {
            if (m_r[k] - m_t[k]).abs() > 1.0 + 0.02 * m_t[k] {
                failures.push(format!("{name} at {zoom}: the tone-mapped picture's channel {k} is {:.2} against {:.2}", m_r[k], m_t[k]));
            }
        }
        if d > 2.0 * noise + 1.0 {
            failures.push(format!("{name} at {zoom}: the tone-mapped pictures are {d:.2} grey levels apart, the noise {noise:.2}"));
        }
    }
    assert!(judged > 0, "nothing was judged");
    assert!(failures.is_empty(), "{}", failures.join("
"));
}

/// **A move a wide plan covers starts no tight plan until the view is
/// left alone** (plan-reuse.md, part B). Julian Disc at 3,000, arrived at
/// and left until its standby is held; then a pan of a twentieth of the
/// view: lit by the standby within a second, the picture not restarted,
/// and no plan being made. Held still, the tight plan is made and replaces
/// the standby, the picture still not restarted.
#[test]
#[ignore = "needs a GPU"]
fn a_covered_move_waits_to_tighten() {
    let (device, queue) = device();
    let mut cfg = preset("Julian Disc").expect("the preset");
    cfg.render_mode = RenderMode::TwoD;
    cfg.cylinder_targeting = true;
    cfg.zoom = 3000.0;
    let at = crate::scene::backward::Backward::read(&cfg.flame, &crate::variations::global_registry()).expect("walked").sample_point(0.75);
    (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
    let mut r = renderer(&device, &queue, &cfg);
    let none = Duration::ZERO;
    let arrive = follow(&device, &queue, &mut r, &cfg, "arrive", none, Duration::from_secs(90));
    assert!(r.has_standby_plan(), "no standby after arriving: {}", arrive.state);
    let tight_radius = r.applied_plan_radius().expect("a plan");

    let mut moved = cfg.clone();
    moved.pan_x += 0.05 * 4.0 / cfg.zoom as f64;
    let pan = follow(&device, &queue, &mut r, &moved, "pan", none, Duration::from_secs(90));
    show("Julian Disc at 3000", &[arrive, pan]);
    let pan = follow(&device, &queue, &mut r, &moved, "pan, a moment on", none, Duration::from_secs(2));
    assert!(r.plan_covers_view(&moved), "the standby does not draw the moved view");
    assert_eq!(pan.restarts, 0, "a covered move restarted the picture");
    assert!(r.planning_elapsed().is_none() && pan.applied == 0, "a tight plan was started while the view was being moved");
    let wide_radius = r.applied_plan_radius().expect("a plan");
    assert!(wide_radius > 1.5 * tight_radius, "the plan drawn is not the wide one: {wide_radius:e} against {tight_radius:e}");

    let held = follow(&device, &queue, &mut r, &moved, "held still", TIGHTEN_WAIT, Duration::from_secs(90));
    show("held", std::slice::from_ref(&held));
    assert_eq!(held.restarts, 0, "the tight plan restarted the picture");
    // The wide plan it replaced is in reserve again, and no other is
    // made: planning rests with the tight plan's landing.
    assert!(r.has_standby_plan(), "the wide plan replaced was not kept in reserve");
    let (landed, rested) = (held.last_plan.expect("the tight plan landed"), held.idle.expect("planning rested"));
    assert!(rested < landed + 1.0, "another wide plan was made after the tight one: it landed at {landed:.2} s, planning rested at {rested:.2} s");
    let now = r.applied_plan_radius().expect("a plan");
    assert!(now < 1.2 * tight_radius, "left alone, the view was not given its tight plan: {now:e} against {tight_radius:e}");
    assert!(r.plan_covers_view(&moved));
}

/// Longer than the renderer waits before tightening.
const TIGHTEN_WAIT: Duration = Duration::from_secs(5);

/// **How much of a plan's work lands in the frame** (plan-reuse.md, part
/// D; a measurement that prints). A view's tight plan and its wide plan
/// drawn at 1280 by 720: the share of the forced samples that put a hit in
/// the frame. What is not in the frame is the plan's disc outside the
/// rectangle, the wide plan's ring, and the words that reach the disc only
/// in part.
#[test]
#[ignore = "needs a GPU; a measurement that prints"]
fn how_much_of_a_plan_lands_in_the_frame() {
    use crate::scene::backward::PlanOptions;
    use crate::scene::cylinder::{Cylinders, View};
    let (device, queue) = device();
    let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
    println!("flame                       plan   words   samples landing in the frame");
    for (name, zoom) in [("Julian Disc", 3000.0f32), ("Julian Disc", 80_000.0), ("Grand Julian", 1.0e5)] {
        let Some(mut cfg) = preset(name) else { continue };
        cfg.render_mode = RenderMode::TwoD;
        cfg.cylinder_targeting = true;
        cfg.zoom = zoom;
        let reg = crate::variations::global_registry();
        let at = crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75);
        (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
        let view = View::of(zoom as f64, at, 1280, 720);
        let plan = |v: View| {
            let t0 = Instant::now();
            let p = Cylinders::plan_opts(&cfg.flame, &reg, v, PlanOptions { gpu: Some(&planner), ..Default::default() });
            (p, t0.elapsed().as_secs_f64())
        };
        // Made with nothing else on the GPU: what a plan costs by itself.
        let ((Ok(tight), t_tight), (Ok(wide), t_wide)) = (plan(view), plan(View { radius: view.radius * 2.0, ..view })) else {
            println!("{name} at {zoom}: no plan");
            continue;
        };
        println!("{name} at {zoom}: planned alone, tight {t_tight:.2} s, wide {t_wide:.2} s");
        drop(reg);
        for (kind, p) in [("tight", tight), ("wide", wide)] {
            let words = p.words.len();
            let mut r = FlameRenderer::with_palette_size(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1280, 720, &cfg.flame, cfg.palette_size);
            let _ = r.show_plan(&device, &queue, &cfg, p);
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("load") });
            r.load_config(&device, &mut enc, &queue, &cfg, &cfg.palette, 1, 0);
            queue.submit(Some(enc.finish()));
            for f in 0..24 {
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
                let k = r.compute_pass(
                    &mut enc, &queue, &device, 64, 256, 20, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor,
                    true, false,
                );
                // The first frames are the orbits' burn-in.
                if f >= 8 {
                    r.accumulate_pass(&mut enc, &queue, &device, k);
                }
                queue.submit(Some(enc.finish()));
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
            }
            let hits: f64 = r.read_density_blocking(&device, &queue).iter().sum::<f64>() * r.equivalent_in_buffer();
            println!("{:<26}  {kind:<5}  {words:>6}  {:.3}", format!("{name} at {zoom}"), hits / r.samples_in_buffer().max(1) as f64);
        }
    }
}

/// **Which words a plan's missing samples are in** (plan-reuse.md, part D;
/// a measurement that prints). Each word of a plan applied by the
/// planner's kernel to 32 points of the attractor: the share that land in
/// the 1280 by 720 frame. Then the plan's probability by that share, the
/// share of all forced samples landing as the plan draws its words (by
/// probability), and as it would with each word drawn in proportion to
/// the root of its landing share and to the share itself, floored at a
/// twentieth.
#[test]
#[ignore = "needs a GPU; a measurement that prints"]
fn which_words_a_plans_misses_are_in() {
    use crate::scene::backward::{Backward, PlanOptions};
    use crate::scene::cylinder::{Cylinders, View};
    use crate::scene::plan_gpu::EvalJob;
    let (device, queue) = device();
    let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
    for (name, zoom) in [("Julian Disc", 3000.0f32), ("Julian Disc", 80_000.0), ("Grand Julian", 1.0e5)] {
        let Some(mut cfg) = preset(name) else { continue };
        cfg.render_mode = RenderMode::TwoD;
        cfg.zoom = zoom;
        let reg = crate::variations::global_registry();
        let b = Backward::cached(&cfg.flame, &reg).expect("walked");
        let at = b.sample_point(0.75);
        let view = View::of(zoom as f64, at, 1280, 720);
        let (hx, hy) = (2.0 / zoom as f64 * 1280.0 / 720.0, 2.0 / zoom as f64);
        for (kind, radius) in [("tight", 1.0), ("wide", 2.0)] {
            let Ok(plan) = Cylinders::plan_opts(&cfg.flame, &reg, View { radius: view.radius * radius, ..view }, PlanOptions { gpu: Some(&planner), ..Default::default() }) else {
                println!("{name} at {zoom} {kind}: no plan");
                continue;
            };
            let mut g = planner.lock().unwrap();
            let Some(gpu) = g.for_flame(&cfg.flame, &b) else { continue };
            let n = b.sample().len() as u32;
            let mut state = 0x9E37_79B9u32;
            let mut next = move || {
                state = state.wrapping_mul(747796405).wrapping_add(2891336453);
                (state >> 8) % n
            };
            const K: usize = 32;
            let idx: Vec<Vec<u32>> = plan.words.iter().map(|_| (0..K).map(|_| next()).collect()).collect();
            // Words drawn where they land (a blur's) are not applied whole.
            let plain: Vec<usize> = (0..plan.words.len()).filter(|&i| plan.words[i].cond.is_none()).collect();
            let jobs: Vec<EvalJob> = plain.iter().map(|&i| EvalJob { word: &plan.words[i].word, points: &idx[i] }).collect();
            let ends = gpu.endpoints(&jobs);
            let mut e = vec![f64::NAN; plan.words.len()];
            for (j, &i) in plain.iter().enumerate() {
                let hits = ends[j * K..(j + 1) * K].iter().flatten().filter(|p| (p[0] as f64 - at[0]).abs() <= hx && (p[1] as f64 - at[1]).abs() <= hy).count();
                e[i] = hits as f64 / K as f64;
            }
            let mass: f64 = plain.iter().map(|&i| plan.words[i].prob).sum();
            let share = |lo: f64, hi: f64| plain.iter().filter(|&&i| e[i] >= lo && e[i] < hi).map(|&i| plan.words[i].prob).sum::<f64>() / mass;
            let landing = |rate: &dyn Fn(f64) -> f64| {
                let (mut q, mut l) = (0.0, 0.0);
                for &i in &plain {
                    let w = plan.words[i].prob * rate(e[i]);
                    q += w;
                    l += w * e[i];
                }
                l / q
            };
            println!(
                "{name} at {zoom}, {kind}: {} words ({} drawn where they land, left out)
   probability by a word's landing share: none {:.3}, under 0.1 {:.3}, 0.1 to 0.5 {:.3}, over 0.5 {:.3}
   samples landing: as drawn {:.3}; by the root of the share {:.3}; by the share {:.3}",
                plan.words.len(),
                plan.words.len() - plain.len(),
                share(0.0, 1e-9),
                share(1e-9, 0.1),
                share(0.1, 0.5),
                share(0.5, 1.01),
                landing(&|_| 1.0),
                landing(&|x| x.sqrt().max(0.05)),
                landing(&|x| x.max(0.05)),
            );
        }
    }
}

/// What `learned` measures of one way of drawing a plan.
struct Drawn {
    /// Each replicate's density in 32-pixel blocks.
    blocks: Vec<Vec<f64>>,
    /// The share of forced samples landing in the frame: over the whole
    /// of the last replicate, and over its last quarter.
    landing: f64,
    settled: f64,
    /// The words' counters' own account of it at their first read, before
    /// any rate was in force; and the rates at the end.
    first_read: Option<f64>,
    rates: Option<Vec<f32>>,
}

/// `plan` drawn at 512 by 288 for `frames` dispatches a replicate, the
/// app's way (the rates applied before a dispatch, learned after it),
/// with rate learning or without.
fn learned(device: &wgpu::Device, queue: &wgpu::Queue, cfg: &FractalConfig, plan: &crate::scene::cylinder::Cylinders, learn: Option<f32>, frames: usize, reps: usize) -> Drawn {
    const W: u32 = 512;
    const H: u32 = 288;
    let mut r = FlameRenderer::with_palette_size(device, queue, wgpu::TextureFormat::Rgba8Unorm, W, H, &cfg.flame, cfg.palette_size);
    // `learn`: the heaviest a hit may be from a word that lands (1 is
    // even), or no learning at all.
    r.set_plan_pacing(2.0, true, Duration::from_secs(3), true, learn.unwrap_or(1.0));
    r.set_rate_learning(learn.is_some());
    let _ = r.show_plan(device, queue, cfg, plan.clone());
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("load") });
    r.load_config(device, &mut enc, queue, cfg, &cfg.palette, 1, 0);
    queue.submit(Some(enc.finish()));
    let mut out = Drawn { blocks: Vec::new(), landing: 0.0, settled: 0.0, first_read: None, rates: None };
    let hits = |r: &FlameRenderer| r.read_density_blocking(device, queue).iter().sum::<f64>() * r.equivalent_in_buffer();
    for _ in 0..reps {
        r.restart_orbits();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("reset") });
        r.reset(&mut enc, queue, 256, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor);
        queue.submit(Some(enc.finish()));
        let (mut at_three_quarters, mut first) = ((0.0, 0u64), None);
        // Burn the fresh orbits in, uncounted, then the picture.
        for f in 0..16 + frames {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
            let k = r.compute_pass(
                &mut enc, queue, device, 64, 256, 20, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor, true,
                false,
            );
            if f >= 16 {
                r.accumulate_pass(&mut enc, queue, device, k);
                r.update_density_stats(device, queue, &mut enc);
            }
            queue.submit(Some(enc.finish()));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            if first.is_none() {
                first = r.rate_landing().filter(|l| l.1 == 1).map(|l| l.0);
            }
            if f + 1 == 16 + frames * 3 / 4 {
                at_three_quarters = (hits(&r), r.samples_in_buffer());
            }
        }
        let density = r.read_density_blocking(device, queue);
        let (bw, bh) = ((W / 32) as usize, (H / 32) as usize);
        let mut blocks = vec![0.0f64; bw * bh];
        for (i, d) in density.iter().enumerate() {
            blocks[(i / W as usize / 32) * bw + i % W as usize / 32] += d;
        }
        out.blocks.push(blocks);
        let (all, n) = (hits(&r), r.samples_in_buffer());
        out.landing = all / n.max(1) as f64;
        out.settled = (all - at_three_quarters.0) / (n - at_three_quarters.1).max(1) as f64;
        out.first_read = out.first_read.or(first);
        out.rates = r.rates_in_force();
    }
    out
}

/// **A plan that learns its rates from the render draws the same picture,
/// and lands more of its samples** (plan-reuse.md, part D). Julian Disc's
/// tight and wide plans at 3,000: each drawn with the words' landing
/// counters read and the rates learned from them, against the same plan
/// drawn as it was made, by density in replicates (each replicate starts
/// its rates again, so the learning is in the comparison). And the share
/// of forced samples landing in the frame, with and without.
#[test]
#[ignore = "needs a GPU"]
fn a_plan_learns_its_rates_from_the_render() {
    use crate::renderer::density_gates::{compare_blocks, print_compared};
    use crate::scene::backward::PlanOptions;
    use crate::scene::cylinder::{Cylinders, View};
    let (device, queue) = device();
    let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
    let mut cfg = preset("Julian Disc").expect("the preset");
    cfg.render_mode = RenderMode::TwoD;
    cfg.cylinder_targeting = true;
    cfg.zoom = 3000.0;
    let reg = crate::variations::global_registry();
    let at = crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75);
    (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
    let view = View::of(cfg.zoom as f64, at, 512, 288);
    let plan = |v: View| Cylinders::plan_opts(&cfg.flame, &reg, v, PlanOptions { gpu: Some(&planner), ..Default::default() }).expect("a plan");
    let plans = [("tight", plan(view)), ("wide", plan(View { radius: view.radius * 2.0, ..view }))];
    drop(reg);
    let mut failures = Vec::new();
    // Twice: a hit from a word that lands as heavy as ten (the square
    // root of its landing share, as the rates were made), and even --
    // every word that lands drawn at its probability, the default
    // (2026-12-16: any heavier and the part of the picture a rare word
    // carries is seen to be grainier). Even, the rates only tell the
    // words that land from those that do not, and gain less.
    for (kind, plan, heaviest) in plans.iter().flat_map(|(k, p)| [(k, p, 10.0f32), (k, p, 1.0)]) {
        let as_made = learned(&device, &queue, &cfg, plan, None, 160, 6);
        let with = learned(&device, &queue, &cfg, plan, Some(heaviest), 160, 6);
        let rates = with.rates.clone().expect("the plan learns its rates");
        let lowered = rates.iter().filter(|r| **r < 1.0).count();
        let kind = &format!("{kind}, a hit from a word that lands at most {heaviest}");
        println!(
            "Julian Disc at 3000, {kind}: {} words, {lowered} drawn below their probability ({} at the floor)\n  samples landing in the frame: as made {:.3}; learning, over the whole picture {:.3}, over its last quarter {:.3} ({:.1} times)\n  the counters' first read {:.3}",
            plan.words.len(),
            rates.iter().filter(|r| **r <= 0.1001).count(),
            as_made.landing,
            with.landing,
            with.settled,
            with.settled / as_made.landing,
            with.first_read.unwrap_or(f64::NAN),
        );
        let c = compare_blocks(&with.blocks, &as_made.blocks, &as_made.blocks);
        print_compared(&format!("{kind}, learned rates against the plan as made"), &c);
        for tier in &c.pooled[..2] {
            let (tier_name, blocks, x, sx, y, sy, _) = *tier;
            if blocks == 0 {
                continue;
            }
            let ratio = x / y.max(f64::MIN_POSITIVE);
            let noise = sx / x.max(1e-300) + sy / y.max(1e-300);
            if (ratio - 1.0).abs() > 0.005 + 3.0 * noise {
                failures.push(format!("{kind}: {tier_name} ratio {ratio:.4}"));
            }
        }
        if c.over_5 > (c.judged / 50).max(1) {
            failures.push(format!("{kind}: {} of {} blocks over 5", c.over_5, c.judged));
        }
        // The counters count what the picture holds: their first read,
        // before any rate, is the share the plan as made lands.
        let first = with.first_read.unwrap_or(0.0);
        if (first / as_made.landing - 1.0).abs() > 0.15 {
            failures.push(format!("{kind}: the counters read {first:.3} landing, the picture {:.3}", as_made.landing));
        }
        // Heavier hits allowed, at least half as many samples again land;
        // even, no fewer than the plan as made lands.
        if lowered == 0 || with.settled < if heaviest > 1.0 { 1.5 } else { 1.0 } * as_made.landing {
            failures.push(format!("{kind}: learning lands {:.3} of its samples against {:.3}", with.settled, as_made.landing));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// What `run_drawn` measures: each replicate's density in 32-pixel
/// blocks, the share of the samples drawn that landed, and the plans the
/// renderer asked for.
struct RunDrawn {
    blocks: Vec<Vec<f64>>,
    landing: f64,
    plans: u64,
    state: String,
}

/// A video export's way of drawing (docs/archive/projects/video-plans.md): one
/// renderer, planning inline, each of `frames` loaded in order under
/// `disc` -- a run's -- or none; the LAST of them drawn at 512 by 288 in
/// replicates.
fn run_drawn(device: &wgpu::Device, queue: &wgpu::Queue, frames: &[&FractalConfig], disc: Option<crate::scene::cylinder::View>, dispatches: usize, reps: usize) -> RunDrawn {
    const W: u32 = 512;
    const H: u32 = 288;
    let cfg = *frames.last().expect("a frame");
    let mut r = FlameRenderer::with_palette_size(device, queue, wgpu::TextureFormat::Rgba8Unorm, W, H, &cfg.flame, cfg.palette_size);
    r.set_plan_disc(disc);
    for f in frames {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("load") });
        r.load_config(device, &mut enc, queue, f, &f.palette, 1, 0);
        queue.submit(Some(enc.finish()));
    }
    let mut out = RunDrawn { blocks: Vec::new(), landing: 0.0, plans: r.plans_made(), state: format!("{:?}", r.targeting_state()).chars().take(70).collect() };
    for _ in 0..reps {
        r.restart_orbits();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("reset") });
        r.reset(&mut enc, queue, 256, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor);
        queue.submit(Some(enc.finish()));
        // Burn the fresh orbits in, uncounted, then the picture.
        for f in 0..16 + dispatches {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
            let k = r.compute_pass(
                &mut enc, queue, device, 64, 256, 20, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor, true,
                false,
            );
            if f >= 16 {
                r.accumulate_pass(&mut enc, queue, device, k);
            }
            queue.submit(Some(enc.finish()));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
        }
        let density = r.read_density_blocking(device, queue);
        let (bw, bh) = ((W / 32) as usize, (H / 32) as usize);
        let mut blocks = vec![0.0f64; bw * bh];
        for (i, d) in density.iter().enumerate() {
            blocks[(i / W as usize / 32) * bw + i % W as usize / 32] += d;
        }
        out.landing = density.iter().sum::<f64>() * r.equivalent_in_buffer() / r.samples_in_buffer().max(1) as f64;
        out.blocks.push(blocks);
    }
    out
}

/// **A frame of a run, drawn through the run's plan, is the frame drawn
/// through a plan of its own** (docs/archive/projects/video-plans.md, stage 2).
/// By density, in replicates:
///
/// - Julian Disc at 3,000 (the inverse walk: a replayed plan with
///   references) as the last frame of a zoom in by two -- the run's disc
///   the first frame's view, twice this one's -- and as a frame of a pan,
///   the disc twice its view and nine tenths of a radius off its centre.
///   One plan is made for the two frames of the zoom, and the first
///   frame's own view is the disc.
/// - A gasket (the forward search: a composed plan, packed about one
///   view's centre): its frames are planned each for itself, as before,
///   and drawn the same.
///
/// And printed: the share of the samples drawn that lands, with the
/// run's plan and with the frame's own -- what sharing a plan costs a
/// frame (stage 3 is about that).
#[test]
#[ignore = "needs a GPU"]
fn a_runs_frame_is_its_own_plans_frame() {
    use crate::renderer::density_gates::{compare_blocks, print_compared};
    use crate::scene::cylinder::View;
    let (device, queue) = device();
    let mut failures = Vec::new();
    let judge = |what: &str, run: &RunDrawn, own: &RunDrawn, failures: &mut Vec<String>| {
        println!("{what}: {} plan(s) for the run's frames, {} for the frame alone; samples landing {:.3} through the run's plan, {:.3} through its own\n  the run's: {}\n  its own:   {}", run.plans, own.plans, run.landing, own.landing, run.state, own.state);
        let c = compare_blocks(&run.blocks, &own.blocks, &own.blocks);
        print_compared(&format!("{what}, the run's plan against the frame's own"), &c);
        for tier in &c.pooled[..2] {
            let (tier_name, blocks, x, sx, y, sy, _) = *tier;
            if blocks == 0 {
                continue;
            }
            let ratio = x / y.max(f64::MIN_POSITIVE);
            let noise = sx / x.max(1e-300) + sy / y.max(1e-300);
            if (ratio - 1.0).abs() > 0.005 + 3.0 * noise {
                failures.push(format!("{what}: {tier_name} ratio {ratio:.4}"));
            }
        }
        if c.judged == 0 || c.over_5 > (c.judged / 50).max(1) {
            failures.push(format!("{what}: {} of {} blocks over 5", c.over_5, c.judged));
        }
    };

    // The walk's flame.
    let mut cfg = preset("Julian Disc").expect("the preset");
    cfg.render_mode = RenderMode::TwoD;
    cfg.cylinder_targeting = true;
    cfg.zoom = 3000.0;
    let at = {
        let reg = crate::variations::global_registry();
        crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75)
    };
    (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
    let view = View::of(cfg.zoom as f64, at, 512, 288);
    let own = run_drawn(&device, &queue, &[&cfg], None, 160, 6);
    if own.plans != 1 {
        failures.push(format!("a frame alone asked for {} plans", own.plans));
    }
    // A zoom in by two: its first frame, then this one.
    let mut first = cfg.clone();
    first.zoom = 1500.0;
    let disc = View::of(1500.0, at, 512, 288);
    let zoom = run_drawn(&device, &queue, &[&first, &cfg], Some(disc), 160, 6);
    judge("Julian Disc at 3000, the last frame of a zoom in by two", &zoom, &own, &mut failures);
    if zoom.plans != 1 {
        failures.push(format!("the zoom's two frames asked for {} plans, not the run's one", zoom.plans));
    }
    // A pan: the disc off the view's centre.
    let disc = View { centre: [at[0] + 0.9 * view.radius * 0.6, at[1] + 0.9 * view.radius * 0.8], radius: 2.0 * view.radius, plotted: false };
    let pan = run_drawn(&device, &queue, &[&cfg], Some(disc), 160, 6);
    judge("Julian Disc at 3000, a frame of a pan", &pan, &own, &mut failures);
    // A disc that does not hold the frame's view is not its run's: the
    // frame is planned for itself.
    let off = View { centre: [at[0] + 1.5 * view.radius, at[1]], ..disc };
    let alone = run_drawn(&device, &queue, &[&cfg], Some(off), 8, 1);
    if alone.plans != 1 || alone.state != own.state {
        failures.push(format!("a frame outside the disc: {} plan(s), {} against {}", alone.plans, alone.state, own.state));
    }

    // A composed plan is each frame's own.
    let mut g = FractalConfig::default();
    g.flame.transforms.clear();
    for (i, (e, f)) in [(0.0f32, 0.0f32), (0.5, 0.0), (0.25, 0.5)].into_iter().enumerate() {
        let mut t = crate::scene::transforms::Transform::default();
        (t.a, t.b, t.c, t.d, t.e, t.f) = (0.5, 0.0, 0.0, 0.5, e, f);
        t.weight = 1.0;
        t.color = i as f32 / 2.0;
        t.variations.clear();
        t.variation_order.clear();
        t.set_variation("linear", 1.0);
        g.flame.transforms.push(t);
    }
    g.render_mode = RenderMode::TwoD;
    g.cylinder_targeting = true;
    g.levels_enabled = false;
    g.zoom = 3000.0;
    (g.pan_x, g.pan_y) = (2e-4, 1e-4);
    let mut g_first = g.clone();
    g_first.zoom = 1500.0;
    let own = run_drawn(&device, &queue, &[&g], None, 160, 6);
    let run = run_drawn(&device, &queue, &[&g_first, &g], Some(View::of(1500.0, [2e-4, 1e-4], 512, 288)), 160, 6);
    judge("a gasket at 3000 (composed), the last frame of a zoom in by two", &run, &own, &mut failures);
    // The disc's plan, then each frame's own.
    if run.plans != 3 {
        failures.push(format!("the gasket's two frames asked for {} plans, not the disc's and their own two", run.plans));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// **What a run's plan saves a zoom** (docs/archive/projects/video-plans.md,
/// stage 2): Julian Disc from 1,500 to 6,000 in 24 frames, each loaded as
/// a video export loads it -- one renderer, planning inline -- with every
/// frame planned for itself, and with the frames' schedule
/// (`scene::runs::schedule` over `FlameRenderer::run_frame`) telling the
/// renderer each run's disc. The plans made and the time they took; and
/// the plans made are the schedule's runs.
#[test]
#[ignore = "needs a GPU"]
fn what_a_run_saves_a_zoom() {
    const W: u32 = 512;
    const H: u32 = 288;
    let (device, queue) = device();
    let mut cfg = preset("Julian Disc").expect("the preset");
    cfg.render_mode = RenderMode::TwoD;
    cfg.cylinder_targeting = true;
    let at = {
        let reg = crate::variations::global_registry();
        crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75)
    };
    (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
    let n = 24;
    let frames: Vec<FractalConfig> = (0..n)
        .map(|i| {
            let mut c = cfg.clone();
            c.zoom = 1500.0 * 4f32.powf(i as f32 / (n - 1) as f32);
            c
        })
        .collect();
    let read: Vec<crate::scene::runs::Frame> = frames.iter().map(|c| FlameRenderer::run_frame(c, W, H)).collect();
    let runs = crate::scene::runs::schedule(&read, 2.0);
    let mut plans = [0u64; 2];
    for (which, shared) in [false, true].into_iter().enumerate() {
        let mut r = FlameRenderer::with_palette_size(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, W, H, &cfg.flame, cfg.palette_size);
        let t0 = Instant::now();
        let mut slowest = 0.0f64;
        for (i, c) in frames.iter().enumerate() {
            let t = Instant::now();
            if shared {
                let run = runs.iter().find(|r| r.holds(i)).expect("every frame is in a run");
                r.set_plan_disc((run.frames > 1).then_some(run.disc));
            }
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("load") });
            r.load_config(&device, &mut enc, &queue, c, &c.palette, 1, 0);
            r.compute_pass(&mut enc, &queue, &device, 64, 256, 20, c.zoom, c.pan_x as f32, c.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, c.speed_factor, true, false);
            queue.submit(Some(enc.finish()));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            slowest = slowest.max(t.elapsed().as_secs_f64());
        }
        plans[which] = r.plans_made();
        println!(
            "Julian Disc, 1500 to 6000 in {n} frames, {}: {} plans, {:.1} s to load and start every frame (the slowest {:.2} s)",
            if shared { "a plan a run" } else { "a plan a frame" },
            r.plans_made(),
            t0.elapsed().as_secs_f64(),
            slowest
        );
    }
    println!("  the schedule: {:?}", runs.iter().map(|r| (r.first, r.frames)).collect::<Vec<_>>());
    assert_eq!(plans[0], n as u64, "a plan a frame, without a schedule");
    assert_eq!(plans[1], runs.len() as u64, "a plan a run");
}

/// **A frame drawn through its run's plan lands what its own plan would
/// have** (docs/archive/projects/video-plans.md, stage 3): the last frame of a
/// zoom in by two on Julian Disc, rendered as a video export renders a
/// frame (`render_with`) -- alone; through the run's plan with the same
/// target (a quarter of the samples land: the grain that breathes); and
/// through the run's plan with the frame's budget, the square of the
/// disc's radius over the view's. The samples landed with the budget are
/// the frame's own within a tenth, and four times the samples are drawn.
#[test]
#[ignore = "needs a GPU"]
fn a_shared_plans_frame_lands_what_its_own_would() {
    use crate::renderer::render::NoProgress;
    use crate::renderer::{render_with, RenderJob};
    use crate::scene::cylinder::View;
    const W: u32 = 512;
    const H: u32 = 288;
    let (device, queue) = device();
    let mut cfg = preset("Julian Disc").expect("the preset");
    cfg.render_mode = RenderMode::TwoD;
    cfg.cylinder_targeting = true;
    cfg.zoom = 3000.0;
    cfg.max_iterations = 40_000_000;
    let at = {
        let reg = crate::variations::global_registry();
        crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75)
    };
    (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
    let view = View::of(cfg.zoom as f64, at, W, H);
    let disc = View::of(1500.0, at, W, H);
    let budget = (disc.radius / view.radius).powi(2);
    // (drawn, landed, through a run's plan)
    let frame = |disc: Option<View>, budget: f64| {
        let mut r = FlameRenderer::with_palette_size(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, W, H, &cfg.flame, cfg.palette_size);
        r.set_plan_disc(disc);
        let job = RenderJob::new(&cfg, W, H).with_iterations_per_thread(256).with_run_budget(budget);
        let out = pollster::block_on(render_with(&mut r, &device, &queue, job, &mut NoProgress)).expect("the frame");
        let landed = r.read_density_blocking(&device, &queue).iter().sum::<f64>() * r.equivalent_in_buffer();
        (out.total_iterations, landed, r.draws_run_plan())
    };
    let own = frame(None, budget);
    let same = frame(Some(disc), 1.0);
    let even = frame(Some(disc), budget);
    println!("Julian Disc at 3000, the last frame of a zoom in by two, target {}:", cfg.max_iterations);
    for (what, f) in [("its own plan", own), ("the run's plan, the same samples", same), ("the run's plan, the frame's budget", even)] {
        println!("  {what}: {} drawn, {:.3e} landed ({:.3} of them; {:.2} of its own plan's){}", f.0, f.1, f.1 / f.0 as f64, f.1 / own.1, if f.2 { ", through a run's plan" } else { "" });
    }
    assert!(!own.2 && same.2 && even.2, "which frames draw through a run's plan");
    // A frame alone is not given the budget, whatever its job says.
    assert!((own.0 as f64) < 1.1 * cfg.max_iterations as f64, "a frame alone drew {}", own.0);
    assert!((even.0 as f64 / own.0 as f64 - budget).abs() < 0.1 * budget, "the budget is {budget:.2} times, {} drawn against {}", even.0, own.0);
    assert!((even.1 / own.1 - 1.0).abs() < 0.1, "with its budget the frame lands {:.3} of its own plan's", even.1 / own.1);
    assert!(same.1 / own.1 < 0.4, "without it, a quarter or so: {:.3}", same.1 / own.1);
}

/// **How long one dispatch of a video frame takes** (a measurement that
/// prints): Julian Disc at 1920 by 1080, a frame drawn through a run's
/// plan (the disc twice its view) as a video export draws it, at zooms
/// from 3,000 deeper. Each dispatch timed alone (submitted and waited on)
/// at `DISPATCH_IPT` iterations a thread (256: a quarter of the export's
/// 1,024, so nothing here nears a driver's timeout), and scaled to 1,024.
#[test]
#[ignore = "needs a GPU"]
fn how_long_a_video_frames_dispatch_takes() {
    use crate::scene::cylinder::View;
    const W: u32 = 1920;
    const H: u32 = 1080;
    let ipt: u32 = std::env::var("DISPATCH_IPT").ok().and_then(|v| v.parse().ok()).unwrap_or(256);
    let zooms: Vec<f32> = std::env::var("DISPATCH_ZOOMS").ok().map(|v| v.split(',').filter_map(|z| z.parse().ok()).collect()).unwrap_or(vec![3e3, 3e4, 3e5]);
    let (device, queue) = device();
    let mut cfg = preset("Julian Disc").expect("the preset");
    cfg.render_mode = RenderMode::TwoD;
    cfg.cylinder_targeting = true;
    let at = {
        let reg = crate::variations::global_registry();
        crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75)
    };
    (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
    for zoom in zooms {
        cfg.zoom = zoom;
        let view = View::of(zoom as f64, at, W, H);
        let mut r = FlameRenderer::with_palette_size(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, W, H, &cfg.flame, cfg.palette_size);
        r.set_plan_disc(Some(View { radius: 2.0 * view.radius, ..view }));
        let t = Instant::now();
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("load") });
        r.load_config(&device, &mut enc, &queue, &cfg, &cfg.palette, ipt, 0);
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let planned = t.elapsed().as_secs_f64();
        let mut ms = Vec::new();
        for _ in 0..6 {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
            r.compute_pass(&mut enc, &queue, &device, 128, ipt, 20, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor, true, false);
            let t = Instant::now();
            queue.submit(Some(enc.finish()));
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        ms.sort_by(f64::total_cmp);
        println!(
            "Julian Disc at {zoom:e}: {}; planned in {planned:.1} s; a dispatch at {ipt} a thread {:.0} ms (most {:.0}), at 1,024 about {:.0} ms",
            format!("{:?}", r.targeting_state()).chars().take(60).collect::<String>(),
            ms[2],
            ms[5],
            ms[2] * 1024.0 / ipt as f64
        );
    }
}

/// **Rates learned of one view are not drawn with at another**
/// (plan-reuse.md, part D). A pan in the app is drawn in overwrite mode
/// and ends keeping its buffer: nothing resets the accumulation, and the
/// rates once started again only where it was reset -- so the moved view
/// was drawn at the old frame's rates, a tenth of its samples wherever
/// the old frame had not reached. Here: a wide plan's rates learned at
/// one view; the next dispatch is given a view a third of a width over,
/// with no reset; its rates are the plan's own again, and what was
/// learned is not put in force after.
#[test]
#[ignore = "needs a GPU"]
fn a_moved_view_starts_its_rates_again() {
    use crate::scene::backward::PlanOptions;
    use crate::scene::cylinder::{Cylinders, View};
    let (device, queue) = device();
    let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
    let mut cfg = preset("Julian Disc").expect("the preset");
    cfg.render_mode = RenderMode::TwoD;
    cfg.cylinder_targeting = true;
    cfg.zoom = 3000.0;
    let reg = crate::variations::global_registry();
    let at = crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75);
    (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
    let view = View::of(cfg.zoom as f64, at, 512, 288);
    let wide = Cylinders::plan_opts(&cfg.flame, &reg, View { radius: view.radius * 2.0, ..view }, PlanOptions { gpu: Some(&planner), ..Default::default() }).expect("a plan");
    drop(reg);
    let mut r = FlameRenderer::with_palette_size(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 512, 288, &cfg.flame, cfg.palette_size);
    r.set_rate_learning(true);
    let _ = r.show_plan(&device, &queue, &cfg, wide);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("load") });
    r.load_config(&device, &mut enc, &queue, &cfg, &cfg.palette, 1, 0);
    queue.submit(Some(enc.finish()));
    let mut frame = |r: &mut FlameRenderer, pan_x: f64| {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        let k = r.compute_pass(&mut enc, &queue, &device, 64, 256, 20, cfg.zoom, pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor, true, false);
        r.accumulate_pass(&mut enc, &queue, &device, k);
        r.update_density_stats(&device, &queue, &mut enc);
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
    };
    for _ in 0..120 {
        frame(&mut r, cfg.pan_x);
    }
    let learned = r.rates_in_force().expect("rates");
    let lowered = learned.iter().filter(|x| **x < 1.0).count();
    assert!(lowered > learned.len() / 2, "the rates were not learned: {lowered} of {} words lowered", learned.len());
    // The view moves, as a pan moves it: the dispatch is given another,
    // and nothing is reset.
    let moved = cfg.pan_x + (4.0 / cfg.zoom as f64) / 3.0;
    frame(&mut r, moved);
    let now = r.rates_in_force().expect("rates");
    assert!(now.iter().all(|x| *x == 1.0), "the moved view was drawn at the old view's rates: {} words lowered", now.iter().filter(|x| **x < 1.0).count());
    // The next few dispatches too: a read of the old view's counters,
    // still in flight, teaches the new view nothing.
    for _ in 0..3 {
        frame(&mut r, moved);
        let now = r.rates_in_force().expect("rates");
        assert!(now.iter().all(|x| *x == 1.0), "rates of the view left were put in force after the move");
    }
    // ...and then it learns its own.
    for _ in 0..120 {
        frame(&mut r, moved);
    }
    let relearned = r.rates_in_force().expect("rates");
    assert!(relearned.iter().filter(|x| **x < 1.0).count() > relearned.len() / 2, "the moved view learned no rates");
    let differ = learned.iter().zip(&relearned).filter(|(a, b)| (**a < 1.0) != (**b < 1.0)).count();
    println!("{lowered} of {} words lowered at the first view; {differ} words lowered at one view and not the other", learned.len());
    assert!(differ > 0, "the two views learned the same rates: the move changed nothing");
}

/// **A plan on the way keeps the picture, and so does the plan that
/// follows it** (plan-reuse.md, part A, extended to arriving at a view).
/// The walk hands over whole, coarser plans while it works; each used to
/// restart the picture, four or five times on the way to a view. Here the
/// first of them the app would draw, and the last, each for four frames
/// and then the plan the walk lands for four, nothing restarted, against
/// the landed plan for eight: one picture, by density.
#[test]
#[ignore = "needs a GPU"]
fn a_plan_on_the_way_keeps_the_picture() {
    use crate::renderer::density_gates::{compare_blocks, print_compared, render_blocks, Run};
    use crate::scene::backward::PlanOptions;
    use crate::scene::cylinder::{Cylinders, View};
    const N: u32 = 256;
    let (device, queue) = device();
    let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
    let mut judged = 0;
    let mut failures = Vec::new();
    for (name, zoom) in [("Julian Disc", 1000.0f32), ("Grand Julian", 1000.0)] {
        let Some(mut cfg) = preset(name) else { continue };
        cfg.render_mode = RenderMode::TwoD;
        cfg.zoom = zoom;
        cfg.levels_enabled = false;
        let reg = crate::variations::global_registry();
        let at = crate::scene::backward::Backward::read(&cfg.flame, &reg).expect("walked").sample_point(0.75);
        (cfg.pan_x, cfg.pan_y) = (at[0], at[1]);
        let got: std::cell::RefCell<Vec<Cylinders>> = Default::default();
        let keep = |p: Cylinders| got.borrow_mut().push(p);
        let landed = Cylinders::plan_opts(
            &cfg.flame,
            &reg,
            View::of(zoom as f64, at, N, N),
            PlanOptions { gpu: Some(&planner), deliver: Some(&keep), deliver_after: Duration::ZERO, ..Default::default() },
        )
        .expect("a plan");
        drop(reg);
        let got: Vec<Cylinders> = got.into_inner().into_iter().filter(|p| p.speedup() > 1.0).collect();
        if got.is_empty() {
            println!("{name} at {zoom}: no plan on the way the app would draw");
            continue;
        }
        let throughout = render_blocks(&device, &queue, &cfg, N, &Run { plan: Some(&landed), frames: 8, ..Default::default() });
        for (tag, p) in [("the first drawn", &got[0]), ("the last", &got[got.len() - 1])] {
            assert_eq!(p.unfound, 0.0, "a proving planner's plan on the way is whole");
            // A plan that draws with another shader than the landed one
            // (with reference orbits, or without) is a reload in the app,
            // which clears the picture: nothing is kept across it.
            if (p.composable, p.refs.is_empty()) != (landed.composable, landed.refs.is_empty()) {
                println!("{name} at {zoom}, {tag}: drawn with another shader than the landed plan; the app restarts there");
                continue;
            }
            let replaced = render_blocks(&device, &queue, &cfg, N, &Run { plan: Some(p), frames: 8, then: Some((&landed, 4)), ..Default::default() });
            let c = compare_blocks(&replaced.density, &throughout.density, &throughout.density);
            print_compared(&format!("{name} at {zoom}, {tag} of {} on the way ({} words of {}) then the landed plan ({} words)", got.len(), p.words.len(), p.depth, landed.words.len()), &c);
            judged += 1;
            for tier in &c.pooled[..2] {
                let (tier_name, blocks, x, sx, y, sy, _) = *tier;
                if blocks == 0 {
                    continue;
                }
                let ratio = x / y.max(f64::MIN_POSITIVE);
                let noise = sx / x.max(1e-300) + sy / y.max(1e-300);
                if (ratio - 1.0).abs() > 0.005 + 3.0 * noise {
                    failures.push(format!("{name} at {zoom}, {tag}: {tier_name} ratio {ratio:.4}"));
                }
            }
            if c.over_5 > (c.judged / 50).max(1) {
                failures.push(format!("{name} at {zoom}, {tag}: {} of {} blocks over 5", c.over_5, c.judged));
            }
        }
    }
    assert!(judged > 0, "nothing was judged");
    assert!(failures.is_empty(), "{}", failures.join("
"));
}

/// **What colours a deep view has** (an experiment that prints and writes
/// pictures): a config of `output/` (`COLOURS_OF`, the reported
/// `gj-deepzoom-wrong-colors.fae` by default) through the app's loop until
/// its plans rest and `COLOURS_SECS` more, with the plan learning its
/// rates and without. Each picture's mean colour by block of 80 pixels,
/// and the picture, to `output/colours-*.png`.
///
/// For looking at one feature of a view: `COLOURS_VIEW=zoom,pan_x,pan_y`
/// (another view of the config), `COLOURS_TAG` (its pictures' name),
/// `COLOURS_ONLY=rates|no-rates` (one variant), `COLOURS_NO_ACCOUNT=1`
/// (no account of the plan's words), `COLOURS_UNTARGETED=1` (Focused
/// Rendering off) and `COLOURS_DUMP=1` (each pixel's density to a file).
#[test]
#[ignore = "needs a GPU; reads a config of output/; writes pictures"]
fn what_colours_a_deep_view_has() {
    let (device, queue) = device();
    let name = std::env::var("COLOURS_OF").unwrap_or_else(|_| "gj-deepzoom-wrong-colors".into());
    let secs: u64 = std::env::var("COLOURS_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
    let text = std::fs::read_to_string(format!("output/{name}.fae")).expect("the config");
    let mut cfg: FractalConfig = serde_json::from_str(&text).expect("a config");
    crate::variations::custom::ensure(&cfg.flame);
    // `COLOURS_VIEW=zoom,pan_x,pan_y`: another view of the config, and
    // `COLOURS_TAG` its pictures' name.
    if let Some(v) = std::env::var("COLOURS_VIEW").ok() {
        let n: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if n.len() == 3 {
            cfg.zoom = n[0] as f32;
            (cfg.pan_x, cfg.pan_y) = (n[1], n[2]);
        }
    }
    if std::env::var_os("COLOURS_UNTARGETED").is_some() {
        cfg.cylinder_targeting = false;
    }
    let tag = std::env::var("COLOURS_TAG").map(|t| format!("-{t}")).unwrap_or_default();
    // `COLOURS_BATCH=128x1024`: a frame's workgroups and iterations a
    // thread, as the app's governor dispatches them at full batch.
    let batch: (u32, u32) = std::env::var("COLOURS_BATCH")
        .ok()
        .and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((64, 256));
    let frame = |r: &mut FlameRenderer, accumulate: bool| {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        if r.sync_cylinders(&device, &queue, &cfg) {
            r.load_config(&device, &mut enc, &queue, &cfg, &cfg.palette, 1, 0);
        }
        let restart = r.take_picture_restart();
        if restart {
            r.reset(
                &mut enc, &queue, 256, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, cfg.rotation, cfg.camera_rotation_x, cfg.camera_rotation_y,
                cfg.camera_bank, cfg.camera_x, cfg.camera_y, cfg.camera_z, cfg.speed_factor,
            );
        }
        // Not drawing: the app at its `max_iterations`, which still looks
        // for plans and restarts the picture where one asks.
        if !accumulate {
            queue.submit(Some(enc.finish()));
            let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
            return restart;
        }
        let ipt = if r.plan_caps_the_render() { 64 } else { batch.1 };
        let k = r.compute_pass(
            &mut enc, &queue, &device, batch.0, ipt, 20, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, cfg.rotation, cfg.camera_rotation_x,
            cfg.camera_rotation_y, cfg.camera_bank, cfg.camera_x, cfg.camera_y, cfg.camera_z, cfg.speed_factor, accumulate, false,
        );
        if accumulate {
            r.accumulate_pass(&mut enc, &queue, &device, k);
        }
        r.update_density_stats(&device, &queue, &mut enc);
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        restart
    };
    // What the plan's words weigh: a word deposits one over its draw rate
    // (over its learned rate too), a conditional draw its box's density.
    // `COLOURS_NO_ACCOUNT=1` skips it (and its plan).
    if std::env::var_os("COLOURS_NO_ACCOUNT").is_none() {
        let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
        let view = crate::scene::cylinder::View::of(cfg.zoom as f64, [cfg.pan_x, cfg.pan_y], 1280, 720);
        let reg = crate::variations::global_registry();
        match crate::scene::cylinder::Cylinders::plan_opts(&cfg.flame, &reg, view, crate::scene::backward::PlanOptions { gpu: Some(&planner), heaviest: 20.0, ..Default::default() }) {
            Ok(plan) => {
                // The share of the samples drawn that land in the plan's
                // disc, by the walk's own measure of each word (`eff`):
                // as the plan was made, and drawn evenly.
                let lands = |p: &crate::scene::cylinder::Cylinders| {
                    let drawn: f64 = p.words.iter().map(|c| c.prob * c.draw).sum();
                    p.words.iter().map(|c| c.prob * c.draw * c.eff).sum::<f64>() / drawn.max(f64::MIN_POSITIVE)
                };
                let even = plan.clone().evened(1.0);
                println!(
                    "{name}: of the samples drawn, {:.3} land as the plan was made and {:.3} drawn evenly ({} of {} words drawn under their probability as made, {} evenly)",
                    lands(&plan),
                    lands(&even),
                    plan.words.iter().filter(|c| c.draw < 1.0).count(),
                    plan.words.len(),
                    even.words.iter().filter(|c| c.draw < 1.0).count()
                );
                // The words drawn under a twentieth of their probability
                // (a long probe's: `backward::rate_of`): those seen to
                // land and those not, their share of the plan's
                // probability and draws, and of its light -- measured, or
                // for one that landed nothing its bound, `prob * 3 / k`
                // (`draw` is the root of a half over `k`).
                {
                    let mass: f64 = plan.words.iter().map(|c| c.prob).sum();
                    let draws: f64 = plan.words.iter().map(|c| c.prob * c.draw).sum();
                    let light: f64 = plan.words.iter().map(|c| c.prob * c.eff).sum();
                    for (what, seen) in [("seen to land", true), ("not seen to land", false)] {
                        let ws: Vec<&crate::scene::cylinder::Cylinder> = plan.words.iter().filter(|c| c.cond.is_none() && c.draw < 0.05 - 1e-9 && (c.eff > 0.0) == seen).collect();
                        let p: f64 = ws.iter().map(|c| c.prob).sum();
                        let d: f64 = ws.iter().map(|c| c.prob * c.draw).sum();
                        let l: f64 = ws.iter().map(|c| if seen { c.prob * c.eff } else { c.prob * 6.0 * c.draw * c.draw }).sum();
                        let heaviest = ws.iter().map(|c| 1.0 / c.draw).fold(0.0f64, f64::max);
                        println!("  words drawn under a twentieth, {what}: {} of them, {:.2}% of the probability, {:.2}% of the draws, {} {:.4}% of the plan's light; the heaviest deposits {heaviest:.0}", ws.len(), 100.0 * p / mass, 100.0 * d / draws, if seen { "carrying" } else { "bounded at" }, 100.0 * l / light);
                    }
                }
                let mut w: Vec<f64> = plan.words.iter().filter(|c| c.cond.is_none()).map(|c| 1.0 / c.draw.max(f64::MIN_POSITIVE)).collect();
                w.sort_by(f64::total_cmp);
                let q = |f: f64| w.get(((w.len() as f64 * f) as usize).min(w.len().saturating_sub(1))).copied().unwrap_or(f64::NAN);
                let light = |under: f64| plan.words.iter().filter(|c| c.cond.is_none() && 1.0 / c.draw < under).map(|c| c.prob * c.eff).sum::<f64>() / plan.words.iter().map(|c| c.prob * c.eff).sum::<f64>().max(f64::MIN_POSITIVE);
                println!(
                    "{name}: {} words, {} drawn conditionally; a word's deposit: least {:.4}, 10% {:.4}, median {:.4}, 90% {:.3}, most {:.2}; the plan's light in words depositing under 0.1: {:.1}%, under 0.5: {:.1}%",
                    plan.words.len(),
                    plan.words.iter().filter(|c| c.cond.is_some()).count(),
                    q(0.0),
                    q(0.1),
                    q(0.5),
                    q(0.9),
                    q(1.0),
                    100.0 * light(0.1),
                    100.0 * light(0.5)
                );
            }
            Err(why) => println!("{name}: no plan here: {why:?}"),
        }
    }
    // `COLOURS_RATES=1`: the learned rates each way -- multiplying the
    // plan's own draw rate as they did, and standing in its place at
    // floors of 0.1, 0.25 and 0.5.
    // Each: learned rates or not, the heaviest a hit may be from a word
    // that lands (`set_plan_pacing`; 1 is even), and whether a learned
    // rate multiplies the plan's own as it did.
    let variants: Vec<(&str, bool, f32, bool)> = if std::env::var_os("COLOURS_RATES").is_some() {
        vec![("as-it-was", true, 10.0, true), ("heaviest-10", true, 10.0, false), ("heaviest-4", true, 4.0, false), ("even", true, 1.0, false), ("even-no-rates", false, 1.0, false), ("no-rates-as-made", false, 20.0, false)]
    } else {
        // `COLOURS_HEAVIEST`: the machine's setting (the planners' own, 20).
        let heaviest: f32 = std::env::var("COLOURS_HEAVIEST").ok().and_then(|v| v.parse().ok()).unwrap_or(20.0);
        vec![("rates", true, heaviest, false), ("no-rates", false, heaviest, false)]
    };
    // `COLOURS_PLAN_ONLY=1`: the plan's account above, and no render.
    if std::env::var_os("COLOURS_PLAN_ONLY").is_some() {
        return;
    }
    // `COLOURS_ONLY=no-rates`: that variant alone.
    let only = std::env::var("COLOURS_ONLY").ok();
    for (label, rates, heaviest, compound) in variants {
        if only.as_deref().is_some_and(|o| o != label) {
            continue;
        }
        crate::renderer::compute_kernel::RATES_COMPOUND.with(|c| c.set(compound));
        let mut r = renderer(&device, &queue, &cfg);
        r.set_plan_pacing(2.0, true, Duration::from_secs(3), true, heaviest);
        r.set_rate_learning(rates);
        let t0 = Instant::now();
        let (mut rested, mut restarts, mut plans) = (None::<Instant>, 0usize, 0usize);
        loop {
            // `COLOURS_CAP=1`: draw as the app draws, only while under the
            // config's `max_iterations` since the picture last started.
            let draws = !(std::env::var_os("COLOURS_CAP").is_some() && cfg.max_iterations > 0 && r.total_iterations() >= cfg.max_iterations);
            let restart = frame(&mut r, draws);
            if restart || r.take_plan_arrived() {
                println!("  {:.2} s: {}{} at {} iterations", t0.elapsed().as_secs_f64(), if restart { "the picture restarts" } else { "a plan lands, the picture kept" }, if draws { "" } else { " (not drawing: at its cap)" }, r.total_iterations());
                plans += 1;
            }
            restarts += restart as usize;
            if r.plans_running() || t0.elapsed() < Duration::from_millis(600) {
                rested = None;
            } else if rested.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(secs) {
                break;
            }
            if t0.elapsed() > Duration::from_secs(90) {
                break;
            }
        }
        let acc = r.read_accumulator_blocking(&device, &queue);
        // `COLOURS_DUMP=1`: every pixel's density (`read_density_blocking`),
        // f64 little-endian by row, beside the picture -- for a profile
        // across a feature.
        if std::env::var_os("COLOURS_DUMP").is_some() {
            let bytes: Vec<u8> = acc.iter().flat_map(|px| px[3].to_le_bytes()).collect();
            let path = format!("output/colours-{name}{tag}-{label}.density.f64");
            std::fs::write(&path, bytes).expect("written");
            println!("  wrote {path} ({} iterations)", r.total_iterations());
        }
        const B: usize = 80;
        let (w, h) = (1280usize, 720usize);
        let (bw, bh) = (w / B, h / B);
        let mut sum = vec![[0.0f64; 4]; bw * bh];
        for (i, px) in acc.iter().enumerate() {
            let b = (i / w / B) * bw + (i % w) / B;
            sum[b][3] += px[3] as f64;
            for c in 0..3 {
                sum[b][c] += px[c] as f64 * px[3] as f64;
            }
        }
        // How heavy the samples are, block by block: the variance of a
        // pixel's light over its mean. One where every sample weighs one
        // and the light is even; a hit that weighs w makes it w.
        let mut grain: Vec<f64> = Vec::new();
        for by in 0..bh {
            for bx in 0..bw {
                let (mut n, mut m, mut q) = (0.0f64, 0.0f64, 0.0f64);
                for y in by * B..(by + 1) * B {
                    for x in bx * B..(bx + 1) * B {
                        let v = acc[y * w + x][3] as f64;
                        n += 1.0;
                        m += v;
                        q += v * v;
                    }
                }
                let mean = m / n;
                if mean > 0.0 {
                    grain.push((q / n - mean * mean) / mean);
                }
            }
        }
        grain.sort_by(f64::total_cmp);
        let at = |f: f64| grain.get(((grain.len() as f64 * f) as usize).min(grain.len().saturating_sub(1))).copied().unwrap_or(f64::NAN);
        println!("  grain (a pixel's variance over its mean, by block): median {:.1}, 95% {:.1}, most {:.1}; landing {:?}", at(0.5), at(0.95), at(1.0), r.rate_landing().map(|l| (l.0 * 1000.0).round() / 1000.0));
        if let Some((hits, draws, withheld)) = r.rate_held() {
            println!("  words held to the heaviest sample: {hits:.0} hits of {draws:.3e} draws; the cap withholds {:.5}% of the picture's light", 100.0 * withheld);
        }
        let total: f64 = sum.iter().map(|s| s[3]).sum();
        let whole = sum.iter().fold([0.0f64; 3], |a, s| [a[0] + s[0], a[1] + s[1], a[2] + s[2]]);
        println!("  the view's mean colour: {:.5}, {:.5}, {:.5}", whole[0] / total, whole[1] / total, whole[2] / total);
        println!("{name}, {label}: {:.1} s, {plans} plans, {restarts} restarts, state {}", t0.elapsed().as_secs_f64(), format!("{:?}", r.targeting_state()).chars().take(90).collect::<String>());
        println!("  mean colour by block (r g b in hundredths; .. where under a thousandth of the mean block's light)");
        for y in 0..bh {
            let row: Vec<String> = (0..bw)
                .map(|x| {
                    let s = sum[y * bw + x];
                    if s[3] < 1e-3 * total / (bw * bh) as f64 {
                        "   ..   ".to_string()
                    } else {
                        format!("{:02.0} {:02.0} {:02.0}", 99.0f64.min(100.0 * s[0] / s[3]), 99.0f64.min(100.0 * s[1] / s[3]), 99.0f64.min(100.0 * s[2] / s[3]))
                    }
                })
                .collect();
            println!("  {}", row.join(" | "));
        }
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("tonemap") });
        r.tonemap_pass(&queue, &mut enc);
        queue.submit(Some(enc.finish()));
        let image = pollster::block_on(r.read_fractal_pixels(&device, &queue, false, [0.0, 0.0, 0.0])).expect("pixels").2;
        let path = format!("output/colours-{name}{tag}-{label}.png");
        image::save_buffer(&path, &image, w as u32, h as u32, image::ColorType::Rgba8).expect("written");
        println!("  wrote {path}");
    }
}

/// **What plans take, counted** (docs/archive/projects/plan-controls.md, section
/// 5; a census that prints): the nodes the inverse walk takes up and the
/// forward search expands, for the flames of `output/flame-zoom` and the
/// presets the reports were about, at a point of each and zooms from 1e3
/// to 1e10, with the limit lifted. What `WORK_NODES` is set past.
#[test]
#[ignore = "needs a GPU; reads output/flame-zoom; a census that prints"]
fn what_plans_take_in_nodes() {
    use crate::scene::backward::PlanOptions;
    use crate::scene::cylinder::{Cylinders, View, Work, WORK_TAKEN};
    let (device, queue) = device();
    let planner = std::sync::Mutex::new(crate::scene::plan_gpu::GpuPlanner::new(&device, &queue));
    let mut flames: Vec<(String, crate::scene::transforms::Flame)> = Vec::new();
    for name in ["Julian Disc", "Grand Julian"] {
        if let Some(c) = preset(name) {
            flames.push((format!("preset/{name}"), c.flame));
        }
    }
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir("output/flame-zoom").into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    for path in files {
        if !crate::config::is_config_path(&path) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(cfg) = serde_json::from_str::<FractalConfig>(&text) else { continue };
        flames.push((path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), cfg.flame));
    }
    let only = std::env::var("NODES_ONLY").ok();
    println!("  flame                              zoom   planner   nodes     points     words  capped  seconds  points/s");
    let mut most = (0usize, 0usize);
    for (name, flame) in &flames {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let reg = crate::variations::global_registry();
        // A point of the attractor: the game's, played plainly in f32.
        let walked = Cylinders::walked(flame);
        let at = match crate::scene::backward::Backward::read(flame, &reg) {
            Ok(b) => b.sample_point(0.75),
            Err(_) => [0.3, 0.2],
        };
        for zoom in [1e3f64, 1e5, 1e7, 1e10] {
            let view = View::of(zoom, at, 1280, 720);
            WORK_TAKEN.with(|w| w.set((0, 0)));
            let t0 = Instant::now();
            let lifted = Work { nodes: usize::MAX, points: usize::MAX, ..Work::default() };
            let out = Cylinders::plan_opts(flame, &reg, view, PlanOptions { gpu: Some(&planner), work: lifted, ..Default::default() });
            let took = t0.elapsed().as_secs_f64();
            let (nodes, points) = WORK_TAKEN.with(|w| w.get());
            match out {
                Ok(p) => {
                    // The ladder counts runs, not nodes: not this census's.
                    if nodes == 0 {
                        continue;
                    }
                    most = if walked { (most.0, most.1.max(points)) } else { (most.0.max(nodes), most.1) };
                    println!("  {name:<32} {zoom:>7.0e}   {:<8} {nodes:>8} {points:>10}  {:>7}  {:<6}  {took:>6.2}  {:.1e}", if walked { "walk" } else { "forward" }, p.words.len(), p.capped, points as f64 / took.max(1e-9));
                }
                Err(why) => println!("  {name:<32} {zoom:>7.0e}   no plan after {nodes} nodes, {took:.2} s: {}", format!("{why:?}").chars().take(70).collect::<String>()),
            }
        }
    }
    println!("  the most a plan took: the forward search {} nodes (limit at Normal {}), the walk {} points (limit {})", most.0, crate::scene::cylinder::WORK_NODES, most.1, crate::scene::cylinder::WORK_POINTS);
}

/// **What a zoom out leaves in the picture** (an experiment that prints
/// and writes a picture): a config of `output/` (`COLOURS_OF`) reached as
/// the app reaches it from a view `ZOOMED_FROM` times closer (2 by
/// default) -- that view drawn until its plans rest, then the gesture's
/// last frame in overwrite mode and the picture kept
/// (`reset_iteration_counter_keep_buffer`), then drawn on -- against the
/// same config drawn afresh. The middle of the frame (the view it came
/// from) against the rest: light and colour, each as a ratio to the fresh
/// picture's.
#[test]
#[ignore = "needs a GPU; reads a config of output/; writes a picture"]
fn what_a_zoom_out_leaves_in_the_picture() {
    let (device, queue) = device();
    let name = std::env::var("COLOURS_OF").unwrap_or_else(|_| "grand-julian-wedge-glitch".into());
    let secs: u64 = std::env::var("COLOURS_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let from: f32 = std::env::var("ZOOMED_FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(2.0);
    let text = std::fs::read_to_string(format!("output/{name}.fae")).expect("the config");
    let cfg: FractalConfig = serde_json::from_str(&text).expect("a config");
    crate::variations::custom::ensure(&cfg.flame);
    let mut near = cfg.clone();
    near.zoom *= from;
    let frame = |r: &mut FlameRenderer, cfg: &FractalConfig| {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });
        if r.sync_cylinders(&device, &queue, cfg) {
            r.load_config(&device, &mut enc, &queue, cfg, &cfg.palette, 1, 0);
        }
        let restart = r.take_picture_restart();
        if restart {
            r.reset(
                &mut enc, &queue, 256, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, cfg.rotation, cfg.camera_rotation_x, cfg.camera_rotation_y,
                cfg.camera_bank, cfg.camera_x, cfg.camera_y, cfg.camera_z, cfg.speed_factor,
            );
        }
        let ipt = if r.plan_caps_the_render() { 64 } else { 256 };
        let k = r.compute_pass(
            &mut enc, &queue, &device, 64, ipt, 20, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, cfg.rotation, cfg.camera_rotation_x,
            cfg.camera_rotation_y, cfg.camera_bank, cfg.camera_x, cfg.camera_y, cfg.camera_z, cfg.speed_factor, true, false,
        );
        r.accumulate_pass(&mut enc, &queue, &device, k);
        r.update_density_stats(&device, &queue, &mut enc);
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        restart
    };
    // Frames until the plans rest and `secs` more; back the restarts and
    // the plans that landed.
    let settle = |r: &mut FlameRenderer, cfg: &FractalConfig, secs: u64| {
        let t0 = Instant::now();
        let (mut rested, mut restarts, mut plans) = (None::<Instant>, 0usize, 0usize);
        loop {
            restarts += frame(r, cfg) as usize;
            plans += r.take_plan_arrived() as usize;
            if r.plans_running() || t0.elapsed() < Duration::from_millis(600) {
                rested = None;
            } else if rested.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(secs) {
                break;
            }
            if t0.elapsed() > Duration::from_secs(120) {
                break;
            }
        }
        (restarts, plans)
    };
    const B: usize = 40;
    let (w, h) = (1280usize, 720usize);
    let (bw, bh) = (w / B, h / B);
    let blocks = |r: &mut FlameRenderer| {
        let acc = r.read_accumulator_blocking(&device, &queue);
        let mut sum = vec![[0.0f64; 4]; bw * bh];
        for (i, px) in acc.iter().enumerate() {
            let b = (i / w / B) * bw + (i % w) / B;
            sum[b][3] += px[3] as f64;
            for c in 0..3 {
                sum[b][c] += px[c] as f64 * px[3] as f64;
            }
        }
        sum
    };
    // Afresh.
    let mut fresh = renderer(&device, &queue, &cfg);
    settle(&mut fresh, &cfg, secs);
    let clean = blocks(&mut fresh);
    drop(fresh);
    // As the app reaches it.
    let mut r = renderer(&device, &queue, &near);
    let (r1, p1) = settle(&mut r, &near, 3);
    r.set_overwrite_mode(true);
    frame(&mut r, &cfg);
    r.set_overwrite_mode(false);
    r.reset_iteration_counter_keep_buffer();
    let (r2, p2) = settle(&mut r, &cfg, secs);
    let got = blocks(&mut r);
    println!("{name}: from {from}x closer ({p1} plans, {r1} restarts), then out ({p2} plans, {r2} restarts)");
    let total = |v: &[[f64; 4]]| v.iter().map(|b| b[3]).sum::<f64>();
    let (tg, tc) = (total(&got), total(&clean));
    // The view it came from: the middle `1 / from` of the frame.
    let inside = |x: usize, y: usize| {
        let (cx, cy) = ((x * B + B / 2) as f32 - w as f32 / 2.0, (y * B + B / 2) as f32 - h as f32 / 2.0);
        cx.abs() < w as f32 / 2.0 / from && cy.abs() < h as f32 / 2.0 / from
    };
    for (what, pick) in [("the middle (the view it came from)", true), ("the rest", false)] {
        let (mut g, mut c) = ([0.0f64; 4], [0.0f64; 4]);
        for y in 0..bh {
            for x in 0..bw {
                if inside(x, y) == pick {
                    for k in 0..4 {
                        g[k] += got[y * bw + x][k];
                        c[k] += clean[y * bw + x][k];
                    }
                }
            }
        }
        println!(
            "  {what}: light {:.4} of the fresh picture's; colour ({:.4}, {:.4}, {:.4}) against ({:.4}, {:.4}, {:.4})",
            (g[3] / tg) / (c[3] / tc),
            g[0] / g[3], g[1] / g[3], g[2] / g[3],
            c[0] / c[3], c[1] / c[3], c[2] / c[3]
        );
    }
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("tonemap") });
    r.tonemap_pass(&queue, &mut enc);
    queue.submit(Some(enc.finish()));
    let image = pollster::block_on(r.read_fractal_pixels(&device, &queue, false, [0.0, 0.0, 0.0])).expect("pixels").2;
    let path = format!("output/zoomed-out-{name}.png");
    image::save_buffer(&path, &image, w as u32, h as u32, image::ColorType::Rgba8).expect("written");
    println!("  wrote {path}");
}
