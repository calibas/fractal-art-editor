//! **How a plan follows the view** (docs/projects/plan-reuse.md): the app's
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
}

/// The app's loop on `cfg` for up to `hold`, or until planning has been
/// idle a second: frames drawn as the app draws them, the picture
/// restarted where a plan is applied.
pub(crate) fn follow(device: &wgpu::Device, queue: &wgpu::Queue, r: &mut FlameRenderer, cfg: &FractalConfig, what: &'static str, at_least: Duration, hold: Duration) -> Move {
    let t0 = Instant::now();
    let mut m = Move { what, lit: None, last_plan: None, idle: None, applied: 0, restarts: 0, frames_before_last: 0, frames: 0, slowest_ms: 0.0, state: String::new() };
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
        r.compute_pass(
            &mut enc, queue, device, 64, 256, 0, cfg.zoom, cfg.pan_x as f32, cfg.pan_y as f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, cfg.speed_factor, false,
            false,
        );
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
    m
}

fn show(name: &str, moves: &[Move]) {
    let s = |x: Option<f64>| x.map_or("    -".to_string(), |v| format!("{v:5.2}"));
    println!("{name}");
    println!("  move                 lit at  last plan  idle at  plans  restarts  frames lost / drawn  slowest frame  state");
    for m in moves {
        println!(
            "  {:<19}  {}s     {}s   {}s  {:>5}  {:>8}  {:>11} / {:<5}  {:>9.1} ms  {}",
            m.what,
            s(m.lit),
            s(m.last_plan),
            s(m.idle),
            m.applied,
            m.restarts,
            m.frames_before_last,
            m.frames,
            m.slowest_ms,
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
    for (name, cfg) in cases {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        let mut r = renderer(&device, &queue, &cfg);
        let out: Vec<Move> = moves(&cfg).into_iter().map(|(what, c, at_least)| follow(&device, &queue, &mut r, &c, what, at_least, Duration::from_secs(60))).collect();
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
    let now = r.applied_plan_radius().expect("a plan");
    assert!(now < 1.2 * tight_radius, "left alone, the view was not given its tight plan: {now:e} against {tight_radius:e}");
    assert!(r.plan_covers_view(&moved));
}

/// Longer than the renderer waits before tightening.
const TIGHTEN_WAIT: Duration = Duration::from_secs(5);
