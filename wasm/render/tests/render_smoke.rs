//! Native smoke test: the module's exact code path (parse → device →
//! unified render → destroy) against the script module's committed
//! fixture, on whatever GPU the machine has. Skips cleanly when no
//! adapter exists (CI without a GPU) — presence of pixels is asserted
//! whenever one does.

#[pollster::test]
async fn a_fixture_config_renders_to_nonblank_pixels() {
    let config = include_str!("../../script/tests/fixtures/basic_random_seed7.fae");

    let tile = match fae_render::render_impl(config, 64, 64, Some(500_000), None).await {
        Ok(t) => t,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("render failed: {e}"),
    };

    assert_eq!(tile.width, 64);
    assert_eq!(tile.height, 64);
    assert_eq!(tile.pixels.len(), 64 * 64 * 4);
    assert!(tile.iterations > 0);
    assert!(
        tile.pixels.chunks(4).any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "all pixels black — the render produced nothing"
    );
}

/// Oversized dimensions must come back as an error, not a panic.
///
/// Unchecked, this reached wgpu's validation and PANICKED
/// (`Dimension X value 8193 exceeds the limit of 8192`). In wasm a
/// panic poisons the module: every later call fails and the page has to
/// reload — so one hostile tile request killed the whole session.
#[pollster::test]
async fn oversized_dimensions_return_an_error_rather_than_panicking() {
    let config = include_str!("../../script/tests/fixtures/basic_random_seed7.fae");
    let err = match fae_render::render_impl(config, 100_000, 100_000, Some(1000), None).await {
        Err(e) => e,
        Ok(_) => panic!("a 100000x100000 render was accepted"),
    };
    if err.contains("no GPU adapter") {
        eprintln!("skipped: no adapter");
        return;
    }
    assert!(
        err.contains("exceeds this device's maximum texture dimension"),
        "wrong error: {err}"
    );

    // And the module still works afterwards — the point of not panicking.
    match fae_render::render_impl(config, 32, 32, Some(100_000), None).await {
        Ok(t) => assert_eq!(t.pixels.len(), 32 * 32 * 4),
        Err(e) => panic!("module unusable after a rejected render: {e}"),
    }
}

/// A config's own `max_iterations` is attacker-supplied too: one asking
/// for 5e11 ground for 90s and was still going when killed. Both the
/// config's value and the caller's argument are clamped.
#[pollster::test]
async fn a_hostile_iteration_count_is_clamped() {
    let config = include_str!("../../script/tests/fixtures/basic_random_seed7.fae");
    let bomb = config.replacen('{', r#"{"max_iterations": 500000000000,"#, 1);

    let t0 = std::time::Instant::now();
    let tile = match fae_render::render_impl(&bomb, 64, 64, None, None).await {
        Ok(t) => t,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("render failed: {e}"),
    };
    // The clamp bounds the work; it does not land on the number exactly,
    // because the chaos game runs in whole dispatch batches and cannot
    // stop mid-batch. One batch of overshoot is expected — what matters
    // is that 5e11 became ~8e9 rather than running to completion.
    assert!(
        tile.iterations < 9_000_000_000,
        "iterations not clamped: {}",
        tile.iterations
    );
    // Sanity: the clamp has to actually bound the wall clock.
    assert!(
        t0.elapsed().as_secs() < 300,
        "clamped render still took {:?}",
        t0.elapsed()
    );
}

/// `iterations_per_thread` is caller-adjustable (iterations a thread
/// runs per dispatch), and hostile values are clamped rather than
/// turning a single dispatch into a watchdog-length stall.
#[pollster::test]
async fn iterations_per_thread_is_adjustable_and_clamped() {
    let config = include_str!("../../script/tests/fixtures/basic_random_seed7.fae");

    // A longer-dispatch render succeeds and produces pixels.
    let deep = match fae_render::render_impl(config, 48, 48, Some(500_000), Some(1024)).await {
        Ok(t) => t,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("ipt=1024 render failed: {e}"),
    };
    assert!(
        deep.pixels.chunks(4).any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "ipt=1024 render came out entirely black"
    );

    // A hostile depth is clamped to 4096, which bounds a single
    // dispatch: the render must complete in bounded time, not stall a
    // dispatch for u32::MAX iterations.
    let t0 = std::time::Instant::now();
    let clamped = fae_render::render_impl(config, 32, 32, Some(200_000), Some(u32::MAX))
        .await
        .expect("clamped-ipt render failed");
    assert!(clamped.iterations > 0);
    assert!(
        t0.elapsed().as_secs() < 120,
        "hostile ipt was not clamped: render took {:?}",
        t0.elapsed()
    );
}

/// Many tiles in a row on one thread — the shape a gallery scroll has,
/// and the shape that broke.
///
/// The module used to create a device per tile and destroy it. On
/// WebGPU that is the ONLY synchronous reclamation available, because
/// wgpu implements `Drop` for buffers and textures as a no-op there, so
/// a discarded renderer's memory survives until the JS garbage
/// collector runs. A scroll created devices faster than the browser
/// reclaimed them and eventually `requestDevice` itself failed with
/// "Not enough memory left" — reported from the real gallery.
///
/// One device and one renderer are now reused across calls, so this
/// asserts the reuse path works over a run long enough to have failed
/// before: repeated renders, a config change, and a size change (which
/// takes the rebuild branch rather than plain `load_config`).
///
/// It cannot prove memory is flat from inside the process — that needs a
/// browser and about:gpu — but it does prove the reused renderer keeps
/// producing correct, non-blank output rather than blank tiles or an
/// error, which is how the failure presented.
#[pollster::test]
async fn many_renders_in_a_row_reuse_the_device() {
    let config = include_str!("../../script/tests/fixtures/basic_random_seed7.fae");

    // First one doubles as the adapter probe.
    match fae_render::render_impl(config, 48, 48, Some(200_000), None).await {
        Ok(_) => {}
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("first render failed: {e}"),
    }

    // Same size, repeatedly: the pure `load_config` reuse path.
    for i in 0..12 {
        let tile = fae_render::render_impl(config, 48, 48, Some(200_000), None)
            .await
            .unwrap_or_else(|e| panic!("render {i} failed: {e}"));
        assert_eq!(tile.pixels.len(), 48 * 48 * 4, "render {i}");
        assert!(
            tile.pixels.chunks(4).any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
            "render {i} came out entirely black — the symptom of an exhausted device"
        );
    }

    // Size changes take the rebuild branch, which destroys the previous
    // renderer explicitly. Alternating sizes exercises it repeatedly.
    for (i, (w, h)) in [(64u32, 64u32), (48, 48), (32, 96), (48, 48)].iter().enumerate() {
        let tile = fae_render::render_impl(config, *w, *h, Some(200_000), None)
            .await
            .unwrap_or_else(|e| panic!("resize render {i} ({w}x{h}) failed: {e}"));
        assert_eq!(tile.width, *w);
        assert_eq!(tile.height, *h);
        assert_eq!(tile.pixels.len(), (*w as usize) * (*h as usize) * 4);
    }

    // `release()` must leave the module usable, not poisoned — the next
    // call transparently builds a new device.
    fae_render::release_impl();
    let after = fae_render::render_impl(config, 48, 48, Some(200_000), None)
        .await
        .expect("render after release() should rebuild the device");
    assert_eq!(after.pixels.len(), 48 * 48 * 4);
}

/// This module carries EVERY engine, so an escape config renders here
/// rather than reporting a missing engine.
#[pollster::test]
async fn an_escape_config_also_renders() {
    let config = include_str!("../../../tests/visual/configs/escape/mandelbrot-smooth.fae");

    let tile = match fae_render::render_impl(config, 64, 64, Some(500_000), None).await {
        Ok(t) => t,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("escape render failed: {e}"),
    };
    assert!(
        tile.pixels.chunks(4).any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "all pixels black — the escape render produced nothing"
    );
}

/// And a simulation config.
#[pollster::test]
async fn a_simulation_config_also_renders() {
    let config = include_str!("../../../tests/visual/configs/sim/brusselator-turing.fae");

    let tile = match fae_render::render_impl(config, 64, 64, None, None).await {
        Ok(t) => t,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("simulation render failed: {e}"),
    };
    assert_eq!(tile.pixels.len(), 64 * 64 * 4);
    assert!(
        tile.pixels.chunks(4).any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "all pixels black — the simulation render produced nothing"
    );
}

/// A Flame Attractor naming a variation besides `linear`: the case the
/// escape-only module drew blank, since the attractor's analysis refuses
/// a name the registry lacks.
#[pollster::test]
async fn a_flame_attractor_with_a_catalog_variation_renders() {
    let scenes: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/test_configs/ifs-solid-scenes.fae")).expect("the test scenes parse");
    let attractor = scenes
        .as_array()
        .expect("the test scenes are an array")
        .iter()
        .find(|c| {
            c["escape"]["formula"] == "ifs_flame"
                && c["flame"]["transforms"].as_array().is_some_and(|ts| {
                    ts.iter().any(|t| {
                        t["variations"].as_object().is_some_and(|vs| vs.keys().any(|k| k != "linear"))
                    })
                })
        })
        .expect("a Flame Attractor scene names a variation besides linear");

    let tile = match fae_render::render_impl(&attractor.to_string(), 64, 64, None, None).await {
        Ok(t) => t,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("Flame Attractor render failed: {e}"),
    };
    assert!(
        tile.pixels.chunks(4).any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
        "all pixels black — the Flame Attractor drew nothing"
    );
}

/// A simulation is a RUN, not a formula: the same config at two step
/// counts is two different pictures. A broken build would most
/// plausibly lose this (a grid that never steps still renders — as its
/// seed).
#[pollster::test]
async fn the_grid_actually_steps() {
    let base: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/visual/configs/sim/brusselator-turing.fae"
    ))
    .expect("the shipped config parses");

    let at = |steps: u64| {
        let mut c = base.clone();
        c["sim"]["steps"] = serde_json::json!(steps);
        c.to_string()
    };

    let early = match fae_render::render_impl(&at(20), 64, 64, None, None).await {
        Ok(t) => t,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("render failed: {e}"),
    };
    let late = fae_render::render_impl(&at(2000), 64, 64, None, None)
        .await
        .expect("the second render");

    assert_ne!(
        early.pixels, late.pixels,
        "20 steps and 2000 steps gave the same image — the grid is not stepping"
    );
}

/// The ceiling is the device's, not the downlevel request's 2048: a
/// render past 2048 a side goes through. (The module asked for the
/// downlevel limits and read its ceiling off the request.)
#[pollster::test]
async fn a_render_past_2048_is_accepted() {
    let config = include_str!("../../script/tests/fixtures/basic_random_seed7.fae");
    match fae_render::render_impl(config, 2100, 8, Some(10_000), None).await {
        Ok(t) => assert_eq!((t.width, t.height), (2100, 8)),
        Err(e) if e.contains("no GPU adapter") => eprintln!("skipped: {e}"),
        Err(e) => panic!("a 2100 px render was refused: {e}"),
    }
}

/// `probe()` reports what it found; `requirements()` needs no GPU.
#[pollster::test]
async fn probe_and_requirements_report_as_json() {
    let req: serde_json::Value = serde_json::from_str(&fae_render::requirements_impl()).expect("requirements JSON");
    assert_eq!(req["api"], "webgpu");
    assert_eq!(req["features"]["optional"][0]["name"], "float32-filterable");
    let report = match fae_render::probe_impl().await {
        Ok(r) => r,
        Err(e) if e.contains("no GPU adapter") => {
            eprintln!("skipped: {e}");
            return;
        }
        Err(e) => panic!("probe failed: {e}"),
    };
    let report: serde_json::Value = serde_json::from_str(&report).expect("probe JSON");
    assert_eq!(report["ok"], true, "{report}");
    assert!(report["max_dimension"].as_u64().unwrap() >= 8192, "{report}");
}

/// A name the engines would replace with their default is an error, not
/// the default's picture: an unknown formula, and a carried Rhai formula
/// that does not compile, with its first error and where it is.
#[pollster::test]
async fn a_config_naming_what_cannot_be_drawn_is_refused() {
    let base: serde_json::Value =
        serde_json::from_str(include_str!("../../../tests/visual/configs/escape/mandelbrot-smooth.fae")).unwrap();
    let mut unknown = base.clone();
    unknown["escape"]["formula"] = "no_such_formula".into();
    let err = fae_render::render_impl(&unknown.to_string(), 32, 32, None, None).await.err().expect("refused");
    assert!(err.contains("cannot be drawn") && err.contains("no_such_formula"), "{err}");

    let source = "fn start(pixel, p) { #{ z: complex(0.0, 0.0), c: pixel } }\nfn step(s, p) {\n    s.z = s.z * s.z + nonsense;\n    s\n}\nfn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n";
    let mut broken = base;
    broken["escape"]["formula"] = "custom-broken-for-the-smoke-test".into();
    broken["escape"]["custom_formula"] = serde_json::json!({ "dialect": "rhai", "entry": "", "source": source });
    let err = fae_render::render_impl(&broken.to_string(), 32, 32, None, None).await.err().expect("refused");
    assert!(err.contains("did not compile") && err.contains("3:"), "{err}");
}

/// `compile()` checks a source without a GPU: a clean one with its
/// parameters, a broken one with where it is.
#[test]
fn compile_reports_errors_and_parameters() {
    let ok: serde_json::Value = serde_json::from_str(&fae_render::compile_impl("coloring", include_str!("../../../assets/formulas/twins/colorings/smooth.rhai"))).unwrap();
    assert_eq!(ok["ok"], true, "{ok}");
    assert!(!ok["parameters"].as_array().unwrap().is_empty());
    let broken = "fn start(pixel, p) { #{ z: complex(0.0, 0.0), c: pixel } }\nfn step(s, p) {\n    s.z = s.z * s.z + nonsense;\n    s\n}\nfn escaped(s, p) { s.z.norm_sqr() > 4.0 }\n";
    let bad: serde_json::Value = serde_json::from_str(&fae_render::compile_impl("", broken)).unwrap();
    assert_eq!((bad["ok"].as_bool(), bad["kind"].as_str(), bad["errors"][0]["line"].as_u64()), (Some(false), Some("formula"), Some(3)), "{bad}");
}

/// A live session through the module: edits by key and gesture, frames
/// until the picture is final, errors (not panics) for what a caller gets
/// wrong, and `free` releasing it while the device stays for the others.
#[pollster::test]
async fn a_session_draws_frames_and_takes_edits() {
    use fae_render::session::SessionCore;
    let config = include_str!("../../../tests/visual/configs/escape/mandelbrot-smooth.fae");
    let session = SessionCore::new(config).expect("a session");
    // Before any frame a gesture needs the canvas's size.
    assert!(session.gesture(r#"{"type":"pan","dx":10,"dy":0}"#).is_err());
    assert!(session.gesture(r#"{"type":"pan","dx":10,"dy":0,"w":64,"h":48}"#).is_ok());
    let set: serde_json::Value = serde_json::from_str(&session.set("Escape.MaxIter", "300").unwrap()).unwrap();
    assert_eq!(set["changed"][0]["value"], 300);
    assert!(session.set("Escape.MaxIter", "not json").is_err());
    assert!(session.set("no_such_key", "1").is_err());

    let mut converged = None;
    for _ in 0..100_000 {
        let f = match session.clone().frame(64, 48, 10.0).await {
            Ok(f) => f,
            Err(e) if e.contains("no GPU adapter") => {
                eprintln!("skipped: {e}");
                session.free();
                return;
            }
            Err(e) => panic!("frame failed: {e}"),
        };
        assert_eq!(f.pixels.len(), 64 * 48 * 4);
        if f.converged {
            converged = Some(f);
            break;
        }
    }
    assert!(converged.is_some(), "the picture settled");
    // Measured against the last frame now.
    assert!(session.gesture(r#"{"type":"zoom","wheel":-120,"x":32,"y":24}"#).is_ok());
    let f = session.clone().frame(64, 48, 10.0).await.unwrap();
    assert!(f.restarted, "the zoom started a new picture");
    // A script being edited: the check's answer; errors change nothing.
    let source = "const INFO = #{ title: \"Edited\" };\nfn start(pixel, p, ctx) { #{ z: complex(0.0, 0.0), c: pixel } }\nfn step(s, p, ctx) { s.z = s.z * s.z + s.c; s }\nfn escaped(s, p, ctx) { s.z.re * s.z.re + s.z.im * s.z.im > 4.0 }\n";
    let ok: serde_json::Value = serde_json::from_str(&session.set_source(source).unwrap()).unwrap();
    assert_eq!(ok["ok"], true, "{ok}");
    let bad: serde_json::Value = serde_json::from_str(&session.set_source("fn step(s, p, ctx) { s.z = ; s }").unwrap()).unwrap();
    assert_eq!(bad["ok"], false, "{bad}");
    assert!(session.clone().frame(64, 48, 10.0).await.unwrap().restarted, "the new source drawn");

    // A second session on the same device; freeing the first leaves it.
    let other = SessionCore::new(config).unwrap();
    other.clone().frame(32, 32, 10.0).await.unwrap();
    session.free();
    assert!(session.set("Escape.MaxIter", "200").is_err(), "a freed session refuses");
    assert!(session.clone().frame(64, 48, 10.0).await.is_err());
    // `release()` keeps the device while a session lives.
    fae_render::release_impl();
    other.clone().frame(32, 32, 10.0).await.expect("the device outlived release()");
    other.free();
}

/// A terrain draws as a terrain, not its flat picture: the module carries
/// `terrain` (2026-11-29). An escape terrain and a simulation's, through
/// `render()` and a live session.
#[pollster::test]
async fn a_terrain_draws_as_a_terrain() {
    use fae_render::session::SessionCore;
    for (name, config) in [
        ("escape", include_str!("../../../tests/visual/configs/escape/terrain-seahorse-lit.fae")),
        ("simulation", include_str!("../../../tests/visual/configs/sim/sim-terrain-coral-near.fae")),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(config).unwrap();
        let block = if name == "escape" { "escape" } else { "sim" };
        if name == "simulation" {
            v["sim"]["steps"] = serde_json::json!(40);
        }
        let terrain = v.to_string();
        let tile = match fae_render::render_impl(&terrain, 64, 48, None, None).await {
            Ok(t) => t,
            Err(e) if e.contains("no GPU adapter") => {
                eprintln!("skipped: {e}");
                return;
            }
            Err(e) => panic!("{name} terrain render failed: {e}"),
        };
        v[block]["terrain"]["enabled"] = serde_json::json!(false);
        let flat = fae_render::render_impl(&v.to_string(), 64, 48, None, None).await.expect("the flat picture");
        assert!(tile.pixels != flat.pixels, "{name}: the terrain, not the flat picture");

        let session = SessionCore::new(&terrain).expect("a session");
        let mut done = false;
        for _ in 0..100_000 {
            let f = session.clone().frame(64, 48, 10.0).await.expect("a frame");
            if f.converged {
                done = true;
                break;
            }
        }
        assert!(done, "{name}: the session's terrain converged");
        session.free();
    }
}

/// An animation without a session or a GPU: its description, and its
/// config at a time.
#[test]
fn an_animations_info_and_config_at_a_time() {
    let base = include_str!("../../../tests/visual/configs/escape/mandelbrot-smooth.fae");
    let anim = r#"{ "name": "dive", "duration": 4.0, "loop_mode": "PingPong", "tracks": { "Escape.ZoomLog2": { "source": { "type": "Keyframes", "keyframes": [
        { "time": 0.0, "value": 0.0, "easing": "Linear" }, { "time": 4.0, "value": 8.0, "easing": "Linear" } ] }, "interpolation": "Linear" } } }"#;
    let info: serde_json::Value = serde_json::from_str(&fae_render::animation_info_impl(anim).unwrap()).unwrap();
    assert_eq!(info["duration"], 4.0);
    assert_eq!(info["loop_mode"], "pingpong");
    assert_eq!(info["tracks"][0]["kind"], "keyframes");
    let at: serde_json::Value = serde_json::from_str(&fae_render::animation_config_impl(anim, Some(base), 1.0).unwrap()).unwrap();
    let zoom = at["config"]["escape"]["zoom_log2"].as_f64().unwrap();
    assert!((zoom - 2.0).abs() < 1e-5, "{}", at["config"]["escape"]);
    assert!(fae_render::animation_config_impl(anim, None, 1.0).is_err(), "no base embedded, none given");
    assert!(fae_render::animation_info_impl("not json").is_err());
}
