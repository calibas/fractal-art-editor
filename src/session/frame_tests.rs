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
    frames.set_timeline(doc.timeline_frame());
    frames.set_moments(doc.moments());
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

/// While edits come in a flame's frames are previews -- each frame's
/// samples alone, the edited view whole, never converged -- and a view
/// edit does not reload the flame; once the edits stop, the samples start
/// over and accumulate to the target.
#[test]
fn edits_draw_previews_then_the_picture() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = flame_doc();
    let mut frames = Frames::new();
    frames.set_target(Target::Iterations(20_000_000));
    let first = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(first.restarted && !first.preview, "the first picture is not an edit's");
    let mut drag = Vec::new();
    for i in 0..5 {
        doc.gesture(&json!({ "type": "pan", "dx": 3.0 + i as f64, "dy": 0.0, "w": W, "h": H }), None).unwrap();
        drag.push(frame(&mut frames, &device, &queue, &mut doc, 1.0e6));
    }
    assert!(drag.iter().all(|f| f.preview && f.restarted && !f.converged && f.progress.is_none()), "every drag frame a preview");
    let one = drag[0].iterations.unwrap();
    assert!(drag.iter().all(|f| f.iterations.unwrap() <= one * 2), "each frame's own samples: {:?}", drag.iter().map(|f| f.iterations).collect::<Vec<_>>());
    std::thread::sleep(std::time::Duration::from_millis((EDIT_WINDOW_MS * 1.5) as u64));
    let settled = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(!settled.preview && settled.restarted, "the edits stopped: the picture starts over");
    let mut last = settled;
    for _ in 0..400 {
        if last.converged {
            break;
        }
        last = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
        assert!(!last.preview && !last.restarted);
    }
    assert!(last.converged && last.iterations.unwrap() >= 20_000_000);
    frames.destroy();
}

/// A lit 3D flame with shadows: the previews skip the shadow map's fit
/// (a readback each frame), and the picture after them takes it again,
/// so it settles to what a session that never moved draws.
#[test]
fn a_shadowed_solid_previews_and_settles_as_if_unmoved() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let fixture = include_str!("../../tests/visual/configs/solid/solid-shadows.fae");
    let settle = |frames: &mut Frames, doc: &mut Doc| {
        let mut last = frame(frames, &device, &queue, doc, 1.0e6);
        for _ in 0..400 {
            if last.converged {
                break;
            }
            last = frame(frames, &device, &queue, doc, 1.0e6);
        }
        assert!(last.converged);
        last
    };
    let mut doc = Doc::from_json(fixture).unwrap();
    let mut frames = Frames::new();
    frames.set_target(Target::Iterations(4_000_000));
    settle(&mut frames, &mut doc);
    let rot = doc.config().camera_rotation_y;
    for d in [0.05, -0.05] {
        doc.set("CameraRotationY", &json!(rot + d)).unwrap();
        let f = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
        assert!(f.preview && f.pixels.chunks(4).any(|p| p[0] > 0 || p[1] > 0 || p[2] > 0), "a preview that draws");
    }
    std::thread::sleep(std::time::Duration::from_millis((EDIT_WINDOW_MS * 1.5) as u64));
    let moved = settle(&mut frames, &mut doc);

    let mut fresh_doc = Doc::from_json(fixture).unwrap();
    fresh_doc.set("CameraRotationY", &json!(rot - 0.05)).unwrap();
    let mut fresh = Frames::new();
    fresh.set_target(Target::Iterations(4_000_000));
    let unmoved = settle(&mut fresh, &mut fresh_doc);
    let lit = |p: &[u8]| p.chunks(4).filter(|p| p[0].max(p[1]).max(p[2]) > 24).count() as f64;
    let (a, b) = (lit(&moved.pixels), lit(&unmoved.pixels));
    assert!(a > 0.0 && (a - b).abs() / b < 0.05, "lit pixels {a} vs {b}");
    frames.destroy();
    fresh.destroy();
}

/// An escape edit's frames are the drag preview (a pixel in each 2x2
/// block); once the edits stop, the picture is the one-off render's.
#[test]
fn an_escape_edit_previews_then_settles() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    let mut frames = Frames::new();
    frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    doc.gesture(&json!({ "type": "zoom", "factor": 1.5, "x": 40, "y": 30, "w": W, "h": H }), None).unwrap();
    let edited = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(edited.preview && edited.restarted && !edited.converged);
    std::thread::sleep(std::time::Duration::from_millis((EDIT_WINDOW_MS * 1.5) as u64));
    let mut last = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    for _ in 0..100_000 {
        if last.converged {
            break;
        }
        last = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    }
    assert!(last.converged && !last.preview);
    let still = pollster::block_on(crate::renderer::render::render(&device, &queue, crate::renderer::render::RenderJob::new(doc.config(), W, H), &mut crate::renderer::render::NoProgress))
        .expect("the still")
        .rgba_data;
    assert_eq!(last.pixels, still, "the settled picture is the still");
    frames.destroy();
}

/// `set_source` redraws: an escape session given another formula's
/// source draws that formula, and errors leave the picture as it was.
#[test]
fn a_new_source_redraws() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    let mut frames = Frames::new();
    let settle = |frames: &mut Frames, doc: &mut Doc| {
        let mut last = frame(frames, &device, &queue, doc, 1.0e6);
        for _ in 0..100_000 {
            if last.converged {
                break;
            }
            last = frame(frames, &device, &queue, doc, 1.0e6);
        }
        last
    };
    let before = settle(&mut frames, &mut doc);
    let other = crate::escape::twins::TWINS.iter().find(|(n, _)| *n != doc.config().escape.formula.as_str() && *n == "burning_ship").or_else(|| crate::escape::twins::TWINS.iter().find(|(n, _)| *n != doc.config().escape.formula.as_str())).map(|(_, s)| *s).unwrap();
    assert_eq!(doc.set_source(other).unwrap()["ok"], json!(true));
    std::thread::sleep(std::time::Duration::from_millis((EDIT_WINDOW_MS * 1.5) as u64));
    let after = settle(&mut frames, &mut doc);
    assert!(after.converged && after.pixels != before.pixels, "another formula, another picture");
    let bad = doc.set_source("fn step(s, p, ctx) { s.z = ; s }").unwrap();
    assert_eq!(bad["ok"], json!(false));
    let again = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert_eq!(again.pixels, after.pixels, "the last good version stands");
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

/// Frames to convergence (a generous budget), the last returned.
fn settle(frames: &mut Frames, device: &Device, queue: &Queue, doc: &mut Doc) -> FrameOut {
    let mut last = frame(frames, device, queue, doc, 1.0e6);
    for _ in 0..100_000 {
        if last.converged {
            break;
        }
        last = frame(frames, device, queue, doc, 1.0e6);
    }
    assert!(last.converged, "converged");
    last
}

/// The one-off render of `doc`'s config at the session tests' size.
fn still(device: &Device, queue: &Queue, doc: &Doc) -> Vec<u8> {
    pollster::block_on(crate::renderer::render::render(device, queue, crate::renderer::render::RenderJob::new(doc.config(), W, H), &mut crate::renderer::render::NoProgress))
        .expect("the still")
        .rgba_data
}

/// A solid in Path Traced, and in Auto, traces once the walk settles,
/// a call a frame (a tight budget: a small frame otherwise fits whole in
/// one call), to the config's samples: the converged frame is the
/// one-off render's still. Auto shows the walk's picture until 8 samples.
#[test]
fn a_path_traced_solid_converges_to_the_still() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    for tier in ["path_traced", "auto"] {
        let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/ifs-solid-tetrahedron-path.fae")).unwrap();
        let mut json: serde_json::Value = serde_json::from_str(&doc.config_json().unwrap()).unwrap();
        json["escape"]["solid_tier"] = json!(tier);
        doc = Doc::from_json(&json.to_string()).unwrap();
        let mut frames = Frames::new();
        let mut seen = Vec::new();
        let mut last = frame(&mut frames, &device, &queue, &mut doc, 0.1);
        for _ in 0..100_000 {
            seen.push((last.samples.unwrap_or(0), last.pixels.clone()));
            if last.converged {
                break;
            }
            last = frame(&mut frames, &device, &queue, &mut doc, 0.1);
        }
        assert!(last.converged && last.samples == Some(16), "{tier}: {:?}", last.samples);
        assert!(seen.iter().any(|(s, _)| (1..16).contains(s)), "{tier}: traced over frames, not in one");
        assert!(last.pixels == still(&device, &queue, &doc), "{tier}: the converged frame is the still");
        if tier == "auto" {
            // Before 8 samples the walk's picture shows, the same frame to frame.
            let early: Vec<&Vec<u8>> = seen.iter().filter(|(s, _)| (1..8).contains(s)).map(|(_, p)| p).collect();
            assert!(early.windows(2).all(|w| w[0] == w[1]), "auto: the lit picture until 8 samples");
        }
        frames.destroy();
    }
}

/// Where the supersample grid is clamped, the session makes up the rest
/// as `render()` does, a jittered render at a time: the settled frame is
/// the still, and until the last render is in, the first settled one
/// shows (not a faded part-mean).
#[test]
fn a_clamped_grid_is_made_up_by_accumulation() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    doc.set("Escape.Supersample", &json!(3)).unwrap();
    // A grid of at most 2x the canvas's pixels: 1x of the 3x asked.
    crate::escape::renderer::RENDER_PX_CAP.with(|c| c.set(Some(u64::from(W * H) * 2)));
    let reference = still(&device, &queue, &doc);
    let mut frames = Frames::new();
    let mut shown = Vec::new();
    let mut last = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    for _ in 0..100_000 {
        shown.push(last.pixels.clone());
        if last.converged {
            break;
        }
        last = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    }
    crate::escape::renderer::RENDER_PX_CAP.with(|c| c.set(None));
    assert!(last.converged);
    assert!(last.pixels == reference, "the settled frame is the still's average");
    // Nine renders: more frames than one, and the ones before the last
    // show one picture, the first settled render.
    assert!(shown.len() >= 9, "{} frames", shown.len());
    let middle = &shown[shown.len() - 4..shown.len() - 1];
    assert!(middle.windows(2).all(|w| w[0] == w[1]), "the first render shows meanwhile");
    assert!(middle[0] != last.pixels, "the average is not the first render");
    frames.destroy();
}

/// How far two RGBA8 pictures are apart: the mean absolute difference a
/// channel, and the share of pixels differing by more than 8 in any.
fn apart(a: &[u8], b: &[u8]) -> (f64, f64) {
    let n = a.len().min(b.len()).max(1);
    let sum: u64 = a.iter().zip(b).map(|(x, y)| u64::from(x.abs_diff(*y))).sum();
    let far = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 8)).count();
    (sum as f64 / n as f64, far as f64 / (n / 4) as f64)
}

/// `json`'s config with `edit` applied to its JSON.
#[cfg(feature = "terrain")]
fn edited(json: &str, edit: impl FnOnce(&mut serde_json::Value)) -> Doc {
    let mut v: serde_json::Value = serde_json::from_str(json).unwrap();
    edit(&mut v);
    Doc::from_json(&v.to_string()).unwrap()
}

/// An escape terrain in a session: its sections and its tier's passes
/// over frames, converging to the picture the desktop still draws -- lit,
/// path traced and Auto (at a target under Auto's 8: it showed the lit
/// tier for ever) -- and a camera gesture starts it over.
#[cfg(feature = "terrain")]
#[test]
fn an_escape_terrain_converges_to_the_still() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let fixture = include_str!("../../tests/visual/configs/escape/terrain-seahorse-lit.fae");
    for tier in ["lit", "path_traced", "auto"] {
        let mut doc = edited(fixture, |v| {
            v["escape"]["terrain"]["tier"] = json!(tier);
            v["escape"]["path"] = json!({ "samples": 4 });
        });
        let mut frames = Frames::new();
        let first = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
        assert!(!first.converged || tier == "lit", "{tier}: more than one frame");
        let last = settle(&mut frames, &device, &queue, &mut doc);
        let (mean, far) = apart(&last.pixels, &still(&device, &queue, &doc));
        assert!(mean == 0.0, "{tier}: the session's terrain is the still: mean {mean}, far {far}");
        if tier != "lit" {
            assert_eq!(last.samples, Some(4));
        }
        // A camera move starts the picture over.
        doc.gesture(&json!({ "type": "turn", "dx": 6.0, "dy": 0.0, "x": 48, "y": 36, "w": W, "h": H }), None).unwrap();
        let moved = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
        assert!(moved.restarted && !moved.converged, "{tier}: the turn restarts");
        frames.destroy();
    }
}

/// A 3D flame path traced in a session: the lit picture first, then the
/// traced one, to the still but for the samples' own noise; and a light
/// turned down starts the tracing again, not the flame.
#[cfg(feature = "terrain")]
#[test]
fn a_path_traced_flame_converges_to_the_still() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut c = crate::renderer::solid_surface::tests::ball_in_dust();
    c.max_iterations = 60_000_000;
    c.flame_path.samples = 16;
    // A sky, which the tracer alone draws.
    (c.flame_path.sky_gradient, c.flame_path.zenith, c.background_color) = (true, [0.2, 0.4, 0.8], [0.0, 0.3, 0.0]);
    let lit = serde_json::to_string(&c).unwrap();
    c.flame_tier = crate::config::escape::RenderTier::Auto;
    let mut doc = Doc::from_json(&serde_json::to_string(&c).unwrap()).unwrap();
    let mut frames = Frames::new();
    frames.set_target(Target::Iterations(60_000_000));
    let first = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(!first.converged && first.samples.is_none(), "lit first");
    let last = settle(&mut frames, &device, &queue, &mut doc);
    assert_eq!(last.samples, Some(16));
    // By blocks of 12 pixels: the flame's dust is each run's own.
    let blocks = |pixels: &[u8]| -> Vec<f64> {
        let mut sums = vec![0.0; ((W / 12) * (H / 12) * 3) as usize];
        for (i, p) in pixels.chunks(4).enumerate() {
            let (x, y) = (i as u32 % W / 12, i as u32 / W / 12);
            (0..3).for_each(|k| sums[((y * (W / 12) + x) * 3) as usize + k] += f64::from(p[k]) / 144.0);
        }
        sums
    };
    let off = |other: &[u8]| blocks(&last.pixels).iter().zip(blocks(other)).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    let (mean, from_lit) = (off(&still(&device, &queue, &doc)), off(&still(&device, &queue, &Doc::from_json(&lit).unwrap())));
    println!("  the worst block: from the still {mean:.2}, from the lit tier {from_lit:.2}");
    assert!(mean < 10.0 && from_lit > 25.0, "the still: {mean}; lit: {from_lit}");
    doc.set("SolidLight.0.intensity", &json!(0.4)).unwrap();
    let relit = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(!relit.converged && !relit.restarted && relit.iterations == last.iterations, "lit again, the flame kept");
    let dimmer = settle(&mut frames, &device, &queue, &mut doc);
    // The ball, in the middle: the sky keeps its light.
    let ball = |pixels: &[u8]| {
        let mid: Vec<u8> = pixels.chunks(4).enumerate().filter(|(i, _)| (W * 2 / 5..W * 3 / 5).contains(&(*i as u32 % W)) && (H * 2 / 5..H * 3 / 5).contains(&(*i as u32 / W))).flat_map(|(_, p)| p.to_vec()).collect();
        brightness(&mid)
    };
    let (was, is) = (ball(&last.pixels), ball(&dimmer.pixels));
    println!("  the ball: {was:.1}, dimmed {is:.1}");
    assert!(is < 0.9 * was, "and traced: {was}, {is}");
    frames.destroy();
}

/// The browser's `render()` of an escape terrain runs the viewport's
/// passes to the end (its still loops cannot wait there): the same
/// picture as the desktop still.
#[cfg(feature = "terrain")]
#[test]
fn the_progressive_terrain_is_the_still() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/terrain-seahorse-lit.fae")).unwrap();
    let cfg = doc.config();
    let mut renderer = crate::renderer::compute_kernel::FlameRenderer::for_job(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, W, H, cfg);
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    renderer.load_config(&device, &mut enc, &queue, cfg, &cfg.palette, 1024, 20);
    queue.submit(std::iter::once(enc.finish()));
    let mut terrain = crate::escape::footprint::EscapeTerrain::new(&device, W, H);
    pollster::block_on(crate::renderer::render::prepare_escape(terrain.footprint_renderer(), &device, &queue, cfg));
    pollster::block_on(crate::renderer::render::escape_terrain_progressive(
        &mut terrain,
        &device,
        &queue,
        cfg,
        (W, H),
        renderer.escape_palette_view(cfg.escape.palette_map.stepped),
        renderer.palette_generation(),
    ));
    let (_, _, pixels) = pollster::block_on(crate::renderer::render::finish(
        &mut renderer,
        &device,
        &queue,
        cfg,
        (W, H, false),
        None,
        crate::renderer::tail::Picture::Image(terrain.output_view()),
        1.0,
        false,
        None,
        (None, crate::renderer::effect_chain::EffectClock::default()),
        None,
    ))
    .unwrap();
    let (mean, far) = apart(&pixels, &still(&device, &queue, &doc));
    assert!(mean == 0.0, "the progressive terrain is the still: mean {mean}, far {far}");
    terrain.destroy();
    renderer.destroy();
}

/// A simulation's terrain in a session: the ground from the field, its
/// tier over frames, converging once the run is at its cap -- to the
/// desktop still, in each tier.
#[cfg(feature = "terrain")]
#[test]
fn a_simulation_terrain_converges_to_the_still() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    for tier in ["lit", "path_traced", "auto"] {
        let mut doc = edited(include_str!("../../tests/visual/configs/sim/sim-terrain-coral-near.fae"), |v| {
            v["sim"]["steps"] = json!(60);
            v["sim"]["steps_per_frame"] = json!(30);
            v["sim"]["terrain"]["tier"] = json!(tier);
            v["sim"]["terrain"]["path"] = json!({ "samples": 4 });
        });
        let mut frames = Frames::new();
        let last = settle(&mut frames, &device, &queue, &mut doc);
        assert_eq!(last.step, Some(60));
        assert!(last.pixels == still(&device, &queue, &doc), "{tier}: the session's terrain is the still");
        frames.destroy();
    }
}

/// A flame under an animation: while the time moves frame to frame, the
/// frames are previews (as during an edit); at rest the picture converges
/// to the config at that time.
#[test]
fn an_animation_plays_as_previews_and_rests_on_the_still() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = flame_doc();
    let anim = r#"{ "name": "zoom", "duration": 2.0, "loop_mode": "Loop", "tracks": { "Zoom": { "source": { "type": "Keyframes", "keyframes": [
        { "time": 0.0, "value": 1.0, "easing": "Linear" }, { "time": 2.0, "value": 1.6, "easing": "Linear" } ] }, "interpolation": "Linear" } } }"#;
    doc.set_animation(Some(anim), None).unwrap();
    let mut frames = Frames::new();
    frames.set_target(Target::Iterations(4_000_000));
    frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    let mut played = Vec::new();
    for i in 1..6 {
        doc.set_time(f64::from(i) / 30.0).unwrap();
        played.push(frame(&mut frames, &device, &queue, &mut doc, 1.0e6));
    }
    assert!(played.iter().all(|f| f.preview && f.restarted && !f.converged), "playback is previews");
    std::thread::sleep(std::time::Duration::from_millis((EDIT_WINDOW_MS * 1.5) as u64));
    let rest = settle(&mut frames, &device, &queue, &mut doc);
    assert!(!rest.preview);
    let mut job_doc = Doc::new(doc.config().clone()).unwrap();
    let mut alone = Frames::new();
    alone.set_target(Target::Iterations(4_000_000));
    let reference = settle(&mut alone, &device, &queue, &mut job_doc);
    // Not exactly: orbits persist across view edits by design, so the
    // played session's samples are another stream than a cold one's --
    // the same picture, other noise. Much nearer it than the picture at
    // another time.
    let (near, _) = apart(&rest.pixels, &reference.pixels);
    let mut other = flame_doc();
    other.set_animation(Some(anim), None).unwrap();
    other.set_time(1.5).unwrap();
    let mut elsewhere = Frames::new();
    elsewhere.set_target(Target::Iterations(4_000_000));
    let then = settle(&mut elsewhere, &device, &queue, &mut other);
    let (far, _) = apart(&rest.pixels, &then.pixels);
    assert!(near < 3.0 && far > 3.0 * near, "at rest, the config at the time: {near} against {far} at another time");
    elsewhere.destroy();
    frames.destroy();
    alone.destroy();
}

/// A simulation under an animation's step track: the count at the time is
/// a target, walked to over frames; back before it, the run starts again
/// from the seed -- and lands where a run straight to that count does.
#[test]
fn a_simulation_follows_its_step_track() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let fixture = include_str!("../../tests/visual/configs/sim/brusselator-turing.fae");
    let anim = r#"{ "name": "run", "duration": 2.0, "loop_mode": "Once", "tracks": { "Sim.Steps": { "source": { "type": "Keyframes", "keyframes": [
        { "time": 0.0, "value": 0.0, "easing": "Linear" }, { "time": 2.0, "value": 200.0, "easing": "Linear" } ] }, "interpolation": "Linear" } } }"#;
    let mut doc = Doc::from_json(fixture).unwrap();
    doc.set_animation(Some(anim), None).unwrap();
    assert!(doc.timeline_frame().unwrap().steps_follow_time);
    let mut frames = Frames::new();
    doc.set_time(1.0).unwrap();
    let ahead = settle(&mut frames, &device, &queue, &mut doc);
    assert_eq!(ahead.step, Some(100));
    doc.set_time(0.5).unwrap();
    let back = settle(&mut frames, &device, &queue, &mut doc);
    assert_eq!(back.step, Some(50), "back: from the seed again");
    let mut cold = Doc::from_json(fixture).unwrap();
    cold.set("Sim.Steps", &json!(50)).unwrap();
    let mut alone = Frames::new();
    let straight = settle(&mut alone, &device, &queue, &mut cold);
    assert!(back.pixels == straight.pixels, "the run back is the run straight there");
    frames.destroy();
    alone.destroy();
}

/// Under an animation the effect clock is the moment's, as the app's
/// viewport: a small step plays on (a temporal effect's history carries),
/// the same moment re-reads it, a jump starts a new one.
#[test]
fn the_effect_clock_follows_the_animation() {
    let mut frames = Frames::new();
    let at = |frames: &mut Frames, t: f64| {
        frames.set_timeline(Some(TimelineFrame { time: t, steps_follow_time: false }));
        frames.clock()
    };
    let a = at(&mut frames, 0.0);
    let b = at(&mut frames, 1.0 / 30.0);
    let same = at(&mut frames, 1.0 / 30.0);
    let jump = at(&mut frames, 1.5);
    assert_eq!((b.epoch, b.frame), (a.epoch, a.frame + 1), "played on");
    assert_eq!((same.epoch, same.frame), (b.epoch, b.frame), "the same moment");
    assert_ne!(jump.epoch, b.epoch, "a jump starts over");
}

/// An escape animation blurred at rest: the picture is the mean over the
/// shutter, as the one-off render draws it with the same moments; sharp
/// with motion blur off.
#[test]
fn an_escape_picture_blurs_at_rest() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let anim = r#"{ "name": "dive", "duration": 2.0, "loop_mode": "Once",
        "motion_blur": { "enabled": true, "shutter": 0.5, "samples": 4 },
        "tracks": { "Escape.Rotation": { "source": { "type": "Keyframes", "keyframes": [
        { "time": 0.0, "value": 0.0, "easing": "Linear" }, { "time": 2.0, "value": 3.0, "easing": "Linear" } ] }, "interpolation": "Linear" } } }"#;
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    doc.set_animation(Some(anim), None).unwrap();
    doc.set_time(1.0).unwrap();
    assert_eq!(doc.moments().len(), 4);
    let mut frames = Frames::new();
    let blurred = settle(&mut frames, &device, &queue, &mut doc);
    let moments = doc.moments();
    let reference = pollster::block_on(crate::renderer::render::render(
        &device,
        &queue,
        crate::renderer::render::RenderJob::new(doc.config(), W, H).with_moments(&moments),
        &mut crate::renderer::render::NoProgress,
    ))
    .unwrap()
    .rgba_data;
    assert!(blurred.pixels == reference, "the mean over the shutter, as render() draws it");
    doc.set_motion_blur(false).unwrap();
    assert!(doc.moments().is_empty());
    let sharp = settle(&mut frames, &device, &queue, &mut doc);
    assert!(sharp.pixels == still(&device, &queue, &doc) && sharp.pixels != blurred.pixels, "off: the sharp still");
    frames.destroy();
}

/// A flame animation blurred at rest: the dispatches go round the moments
/// into one accumulation, as `render()` does -- nearer the one-off blurred
/// render than the sharp picture is.
#[test]
fn a_flame_blurs_at_rest() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let anim = r#"{ "name": "spin", "duration": 2.0, "loop_mode": "Once",
        "motion_blur": { "enabled": true, "shutter": 0.4, "samples": 4 },
        "tracks": { "Rotation": { "source": { "type": "Keyframes", "keyframes": [
        { "time": 0.0, "value": 0.0, "easing": "Linear" }, { "time": 2.0, "value": 2.0, "easing": "Linear" } ] }, "interpolation": "Linear" } } }"#;
    let mut doc = flame_doc();
    doc.set_animation(Some(anim), None).unwrap();
    doc.set_time(1.0).unwrap();
    let mut frames = Frames::new();
    frames.set_target(Target::Iterations(8_000_000));
    let blurred = settle(&mut frames, &device, &queue, &mut doc);
    doc.set_motion_blur(false).unwrap();
    let sharp = settle(&mut frames, &device, &queue, &mut doc);
    doc.set_motion_blur(true).unwrap();
    let moments = doc.moments();
    let reference = pollster::block_on(crate::renderer::render::render(
        &device,
        &queue,
        crate::renderer::render::RenderJob::new(doc.config(), W, H).with_iterations(8_000_000).with_moments(&moments),
        &mut crate::renderer::render::NoProgress,
    ))
    .unwrap()
    .rgba_data;
    let (near, _) = apart(&blurred.pixels, &reference);
    let (far, _) = apart(&sharp.pixels, &reference);
    assert!(near < far, "blurred: {near} from render()'s blur, the sharp picture {far}");
    frames.destroy();
}

/// The mean of a picture's colour channels.
fn brightness(pixels: &[u8]) -> f64 {
    let (sum, n) = pixels.chunks(4).fold((0u64, 0u64), |(s, n), p| (s + u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]), n + 3));
    sum as f64 / n.max(1) as f64
}

/// A flame zoomed and left to rest is as bright as a session started at
/// the new view: the tone map's `area` (pixels per world unit) follows the
/// view, not the view the flame was last loaded at -- once it held the
/// load's, and a later reload (a quality change) moved the brightness.
#[test]
fn a_zoomed_flame_is_as_bright_as_one_started_there() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let target = Target::Iterations(6_000_000);
    let mut doc = flame_doc();
    let mut frames = Frames::new();
    frames.set_target(target);
    settle(&mut frames, &device, &queue, &mut doc);
    doc.gesture(&json!({ "type": "zoom", "factor": 0.4, "x": W / 2, "y": H / 2, "w": W, "h": H }), None).unwrap();
    let zoomed = settle(&mut frames, &device, &queue, &mut doc);

    let mut cold = Doc::new(doc.config().clone()).unwrap();
    let mut fresh = Frames::new();
    fresh.set_target(target);
    let started = settle(&mut fresh, &device, &queue, &mut cold);
    let (a, b) = (brightness(&zoomed.pixels), brightness(&started.pixels));
    assert!((a - b).abs() <= 0.05 * b.max(1.0), "zoomed {a:.2}, started at the view {b:.2}");
    frames.destroy();
    fresh.destroy();
}

/// Long dispatches slice the same picture: a flame at 4096 iterations a
/// thread, previews and all, converges to its target as bright as at 256
/// (the samples counted, the pacer's work in iterations); clamped to
/// 64-16384.
#[test]
fn iterations_per_thread_slices_the_same_picture() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let target = Target::Iterations(6_000_000);
    let mut pictures = Vec::new();
    for ipt in [256, 4096] {
        let mut doc = flame_doc();
        let mut frames = Frames::new();
        frames.set_target(target);
        frames.set_iterations_per_thread(ipt);
        let out = settle(&mut frames, &device, &queue, &mut doc);
        assert!(out.iterations.unwrap() >= 6_000_000);
        pictures.push(brightness(&out.pixels));
        frames.destroy();
    }
    let (a, b) = (pictures[0], pictures[1]);
    assert!((a - b).abs() <= 0.05 * a.max(1.0), "256: {a:.2}, 4096: {b:.2}");
    let mut frames = Frames::new();
    frames.set_iterations_per_thread(1);
    assert_eq!(frames.iterations_per_thread(), 64);
    frames.set_iterations_per_thread(100_000);
    assert_eq!(frames.iterations_per_thread(), 16384);
}

/// A simulation runs on its config's grid whatever the canvas
/// (docs/archive/projects/sim-grid.md): a session's picture of a 40x30 grid on a
/// 96x72 canvas -- another size and shape -- is the one-off render's of the
/// same config, and a grid edit starts the run over on the new grid.
#[test]
fn a_simulation_runs_on_its_grid_not_the_canvas() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/sim/brusselator-turing.fae")).unwrap();
    doc.set("Sim.GridWidth", &json!(40)).unwrap();
    doc.set("Sim.GridHeight", &json!(30)).unwrap();
    doc.set("Sim.Steps", &json!(120)).unwrap();
    let mut frames = Frames::new();
    let out = settle(&mut frames, &device, &queue, &mut doc);
    assert_eq!(out.step, Some(120));
    assert!(out.pixels == still(&device, &queue, &doc), "the session's run is render()'s");
    doc.set("Sim.GridWidth", &json!(48)).unwrap();
    let f = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(f.step.unwrap() < 120, "a new grid starts over: {:?}", f.step);
    let out = settle(&mut frames, &device, &queue, &mut doc);
    assert!(out.pixels == still(&device, &queue, &doc), "and runs on it");
    frames.destroy();
}

/// An escape picture's previews walk without antialiasing, as the app's
/// governor drops it first while the picture moves -- so a deep,
/// antialiased view's drag frames finish instead of leaving the old view
/// in most of the frame -- and the config's comes back at rest, where the
/// picture is `render()`'s.
#[test]
fn escape_previews_drop_the_antialiasing() {
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let mut doc = Doc::from_json(include_str!("../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    doc.set("Escape.Supersample", &json!(3)).unwrap();
    let mut frames = Frames::new();
    settle(&mut frames, &device, &queue, &mut doc);
    assert_eq!(frames.escape_supersample(), Some(3), "at rest, the config's");
    doc.gesture(&json!({ "type": "pan", "dx": 6.0, "dy": 0.0, "w": W, "h": H }), None).unwrap();
    let dragged = frame(&mut frames, &device, &queue, &mut doc, 1.0e6);
    assert!(dragged.preview);
    assert_eq!(frames.escape_supersample(), Some(1), "a preview walks without it");
    std::thread::sleep(std::time::Duration::from_millis((EDIT_WINDOW_MS * 1.5) as u64));
    let rested = settle(&mut frames, &device, &queue, &mut doc);
    assert_eq!(frames.escape_supersample(), Some(3), "back at rest");
    assert!(rested.pixels == still(&device, &queue, &doc), "the settled picture is the still");
    frames.destroy();
}
