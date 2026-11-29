//! The session's frames, on whatever GPU the machine has (skipped
//! without one).

use super::*;
use crate::config::FractalConfig;
use serde_json::json;
use wgpu::{Device, Queue};

fn device() -> Option<(Device, Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await.ok()?;
        adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("session tests"),
                required_features: crate::gpu::requirements::features(adapter.features(), crate::gpu::requirements::WITHOUT_TIMESTAMPS),
                required_limits: crate::gpu::requirements::limits(&adapter.limits()),
                memory_hints: wgpu::MemoryHints::Performance,
                experimental_features: Default::default(),
                trace: Default::default(),
            })
            .await
            .ok()
    })
}

const W: u32 = 96;
const H: u32 = 72;

fn frame(frames: &mut Frames, device: &Device, queue: &Queue, doc: &mut Doc, budget: f64) -> FrameOut {
    let change = doc.take_change();
    pollster::block_on(frames.frame(device, queue, doc.config(), change, W, H, budget)).expect("a frame")
}

fn flame_doc() -> Doc {
    let presets = crate::resources::presets::load_embedded_presets().expect("presets");
    let cfg = presets.into_iter().find(|c| c.render_mode == crate::scene::transforms::RenderMode::TwoD && !c.flame.transforms.is_empty()).expect("a 2D preset");
    Doc::new(cfg).unwrap()
}

/// A flame keeps accumulating frame on frame to its target, then stands;
/// a view edit starts a new picture; a tone edit keeps the samples.
#[test]
fn a_flame_accumulates_and_restarts_on_an_edit() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = flame_doc();
    let mut frames = Frames::new();
    frames.set_target(Target::Iterations(40_000_000));
    let first = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(first.restarted && !first.converged);
    let mut last = first.iterations.unwrap();
    assert!(last > 0, "the first frame plotted");
    let mut done = None;
    for _ in 0..400 {
        let f = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
        assert!(!f.restarted);
        let n = f.iterations.unwrap();
        assert!(n >= last, "samples only grow: {last} -> {n}");
        last = n;
        if f.converged {
            done = Some(f);
            break;
        }
    }
    let done = done.expect("converged at the target");
    assert!(done.iterations.unwrap() >= 40_000_000);
    assert!(done.pixels.chunks(4).any(|p| p[0] > 0 || p[1] > 0 || p[2] > 0), "drew something");
    // Converged: the picture stands, no GPU work.
    let again = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert_eq!((again.pixels == done.pixels, again.iterations), (true, done.iterations));

    // A tone edit keeps the samples and changes the picture.
    doc.set("Exposure", &json!(doc.config().exposure * 3.0 + 0.5)).unwrap();
    let toned = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(!toned.restarted);
    assert_eq!(toned.iterations, done.iterations);
    assert_ne!(toned.pixels, done.pixels, "the tone map moved");

    // A view edit starts over.
    doc.set("Zoom", &json!(doc.config().zoom * 1.5)).unwrap();
    let moved = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(moved.restarted);
    assert!(moved.iterations.unwrap() < done.iterations.unwrap());
    frames.destroy();
}

/// An escape picture renders a chunk at a time until it is final, and
/// the final frame is exactly what the one-off render draws: the session
/// changes the path, not the picture.
#[test]
fn an_escape_picture_settles_to_the_still() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    let still = pollster::block_on(crate::renderer::render::render(&device, &queue, crate::renderer::render::RenderJob::new(doc.config(), W, H), &mut crate::renderer::render::NoProgress))
        .expect("the still")
        .rgba_data;
    let mut frames = Frames::new();
    let mut last = None;
    for _ in 0..100_000 {
        let f = frame(&mut frames, &device, &queue, &mut doc, 5.0);
        if f.converged {
            last = Some(f);
            break;
        }
    }
    let settled = last.expect("settled");
    assert_eq!(settled.progress, Some(1.0));
    assert!(settled.pixels == still, "the settled frame is the still");
    frames.destroy();
}

/// A simulation steps on frame by frame to its step count, then stands;
/// a reseed starts it over.
#[test]
fn a_simulation_steps_on_to_its_cap() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/sim/brusselator-turing.fae")).unwrap();
    doc.set("Sim.Steps", &json!(300)).unwrap();
    doc.set("Sim.StepsPerFrame", &json!(50)).unwrap();
    let mut frames = Frames::new();
    let mut steps = Vec::new();
    for _ in 0..50 {
        let f = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
        steps.push(f.step.unwrap());
        if f.converged {
            break;
        }
    }
    assert!(steps.windows(2).all(|w| w[1] >= w[0]), "{steps:?}");
    assert_eq!(*steps.last().unwrap(), 300, "{steps:?}");
    assert!(steps.len() > 2, "more than one frame: {steps:?}");
    frames.reseed();
    let f = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(f.step.unwrap() < 300, "started over: {:?}", f.step);
    frames.destroy();
}

/// Steps a frame is the run's speed: once the step cost is known (a few
/// frames, from a few steps up), every frame runs exactly that many --
/// the session's budget used to decide instead, and an edit did nothing.
/// (A generous budget: the ceiling is the pacer's tests', and GPU tests
/// running beside this one make its frames' times noise.)
#[test]
fn a_simulation_runs_its_steps_a_frame() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/sim/brusselator-turing.fae")).unwrap();
    doc.set("Sim.Steps", &json!(0)).unwrap();
    doc.set("Sim.StepsPerFrame", &json!(24)).unwrap();
    let mut frames = Frames::new();
    let runs: Vec<u32> = (0..12).map(|_| frame(&mut frames, &device, &queue, &mut doc, 1.0e6).steps_run.unwrap()).collect();
    assert!(runs[0] <= 24 && runs[1..].iter().all(|&r| r > 0), "{runs:?}");
    assert!(runs[8..].iter().all(|&r| r == 24), "honoured: {runs:?}");
    doc.set("Sim.StepsPerFrame", &json!(40)).unwrap();
    let runs: Vec<u32> = (0..4).map(|_| frame(&mut frames, &device, &queue, &mut doc, 1.0e6).steps_run.unwrap()).collect();
    assert_eq!(runs, [40, 40, 40, 40], "uncapped (0), a new speed at once");
    frames.destroy();
}

/// Paused, a run takes no steps but still shows an edit; let go at its
/// cap, it goes on past it until the cap is changed.
#[test]
fn a_paused_simulation_holds_and_goes_past_its_cap_when_let_go() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/sim/brusselator-turing.fae")).unwrap();
    doc.set("Sim.Steps", &json!(60)).unwrap();
    doc.set("Sim.StepsPerFrame", &json!(20)).unwrap();
    let mut frames = Frames::new();
    let first = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    frames.set_paused(true);
    let held = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(held.paused && held.converged && held.steps_run == Some(0), "{:?}", (held.paused, held.converged, held.steps_run));
    assert_eq!(held.step, first.step);
    // An edit while held shows, without a step.
    doc.set("Exposure", &json!(doc.config().exposure * 2.0 + 0.5)).unwrap();
    let edited = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert_eq!((edited.step, edited.steps_run), (first.step, Some(0)));
    assert!(edited.pixels != held.pixels, "the edit shows");
    // Let go: on to the cap, where it stops.
    frames.set_paused(false);
    let mut last = edited;
    for _ in 0..40 {
        last = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
        if last.converged {
            break;
        }
    }
    assert_eq!((last.step, last.converged, last.paused), (Some(60), true, false));
    // Let go at the cap: past it.
    frames.set_paused(true);
    frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    frames.set_paused(false);
    let past = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(past.step.unwrap() > 60 && !past.converged && past.progress.is_none(), "{:?}", past.step);
    // A new cap stops it again.
    doc.set("Sim.Steps", &json!(past.step.unwrap())).unwrap();
    let stopped = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(stopped.converged && stopped.steps_run == Some(0), "{:?}", (stopped.step, stopped.steps_run));
    frames.destroy();
}

/// The work a frame does follows the budget: a generous one grows it, a
/// tight one shrinks it.
#[test]
fn a_frames_work_follows_the_budget() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = flame_doc();
    // Never converged here: the config's cap far off.
    doc.set("MaxIterations", &json!(1_000_000_000_000_000u64)).unwrap();
    let mut frames = Frames::new();
    frames.set_target(Target::Iterations(u64::MAX / 4));
    let mut per_frame = |frames: &mut Frames, doc: &mut Doc, budget: f64| {
        let a = frame(frames, &device, &queue, doc, budget).iterations.unwrap();
        let b = frame(frames, &device, &queue, doc, budget).iterations.unwrap();
        b - a
    };
    frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    for _ in 0..10 {
        per_frame(&mut frames, &mut doc, 1.0e6);
    }
    let generous = per_frame(&mut frames, &mut doc, 1.0e6);
    for _ in 0..10 {
        per_frame(&mut frames, &mut doc, 0.001);
    }
    let tight = per_frame(&mut frames, &mut doc, 0.001);
    assert!(generous > tight * 4, "generous {generous}, tight {tight}");
    frames.destroy();
}

/// Sessions on one device are independent: freeing one leaves the other
/// drawing, and a freed one draws again from scratch.
#[test]
fn freeing_a_session_leaves_the_others() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut a_doc = flame_doc();
    let mut b_doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    let (mut a, mut b) = (Frames::new(), Frames::new());
    frame(&mut a, &device, &queue, &mut a_doc, 10.0);
    frame(&mut b, &device, &queue, &mut b_doc, 10.0);
    a.destroy();
    let f = frame(&mut b, &device, &queue, &mut b_doc, 10.0);
    assert!(!f.restarted, "the other session goes on");
    let g = frame(&mut a, &device, &queue, &mut a_doc, 10.0);
    assert!(g.restarted, "a freed session starts over");
    a.destroy();
    b.destroy();
    let _ = FractalConfig::default();
}
