//! The Fractal File Converter's conformance corpus, read by this app.
//!
//! The converter (github.com/calibas/fractal-file-converter) ports this
//! module's `.flame` mapping and reads `.fae`. Its `corpus/` holds real
//! files and, for each, the hub model it reads them as
//! (`corpus/expected/<format>/<file>.json`; its `docs/DESIGN.md`, *One
//! corpus both projects test against*). This test imports the same files
//! with this app's own readers and checks that they agree with those
//! models on everything both hold, so a change on either side that moves
//! a picture fails a test on one side or the other.
//!
//! It reads a checkout of the converter beside this one
//! (`../fractal-file-converter`), or the corpus `FFC_CORPUS` names, and
//! skips when there is neither.
//!
//! The hub's conventions are `.flame`'s: a scale in pixels per unit
//! (here zoom = scale / 200 x `cam_zoom`), degrees, `.flame`'s gamma
//! threshold, `coefs` in `.flame`'s order. Where a `.flame` leaves a
//! setting out the hub has none, and this app's import defaults apply.
//! Numbers are compared within f32 precision: the hub keeps the files'
//! doubles, this app's model f32s.

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::Value;

use crate::config::{FractalConfig, SolidLight};
use crate::scene::palette::PaletteTransform;
use crate::scene::transforms::{Flame, PostSymmetry, PostSymmetryType, Transform, IDENTITY_PLANE_COEFS};

fn corpus_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("FFC_CORPUS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fractal-file-converter/corpus"));
    dir.join("expected").is_dir().then_some(dir)
}

/// Collects the disagreements for one config, each naming where.
struct Check {
    at: String,
    errors: Vec<String>,
}

impl Check {
    fn num(&mut self, what: &str, ours: f64, theirs: f64) {
        let tol = 1e-6_f64.max(2e-6 * ours.abs().max(theirs.abs()));
        if !((ours - theirs).abs() <= tol) {
            self.errors.push(format!("{}: {what}: this app {ours}, the converter {theirs}", self.at));
        }
    }

    fn eq<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, ours: T, theirs: T) {
        if ours != theirs {
            self.errors.push(format!("{}: {what}: this app {ours:?}, the converter {theirs:?}", self.at));
        }
    }

    fn fail(&mut self, what: String) {
        self.errors.push(format!("{}: {what}", self.at));
    }
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

fn nums(v: Option<&Value>) -> Option<Vec<f64>> {
    v?.as_array()?.iter().map(Value::as_f64).collect()
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

#[test]
fn the_converter_corpus_reads_as_the_converter_expects() {
    let Some(dir) = corpus_dir() else {
        eprintln!("skipped: no fractal-file-converter checkout beside this one, and no FFC_CORPUS");
        return;
    };
    let mut errors = Vec::new();
    let mut files = 0;
    for format in ["flame", "fae"] {
        let Ok(entries) = std::fs::read_dir(dir.join("expected").join(format)) else { continue };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let expected: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("reads")).expect("is JSON");
            let source = expected["source"].as_str().expect("names its source").to_string();
            let text = std::fs::read_to_string(dir.join(&source)).expect("the source is in the corpus");
            let configs = if format == "flame" {
                super::parse_flame_xml(&text).map_err(|e| e.to_string())
            } else {
                FractalConfig::from_json_multi(&text).map_err(|e| e.to_string())
            };
            files += 1;
            let configs = match configs {
                Ok(c) => c,
                Err(e) => {
                    errors.push(format!("{source}: does not read here: {e}"));
                    continue;
                }
            };
            let flames = list(&expected["model"], "flames");
            let mut c = Check { at: source.clone(), errors: Vec::new() };
            c.eq("flames", configs.len(), flames.len());
            for (i, (config, hub)) in configs.iter().zip(flames).enumerate() {
                c.at = format!("{source}, flame {}", i + 1);
                compare_config(&mut c, config, hub);
            }
            errors.extend(c.errors);
        }
    }
    assert!(files > 0, "the corpus at {} has no expectations", dir.display());
    assert!(errors.is_empty(), "{} disagreement(s) with the converter:\n{}", errors.len(), errors.join("\n"));
}

fn compare_config(c: &mut Check, config: &FractalConfig, hub: &Value) {
    let camera = &hub["camera"];
    let tone = &hub["tone"];
    if let Some(name) = hub["name"].as_str() {
        c.eq("name", config.flame.name.as_str(), name);
    }

    // The view: zoom = scale / 200, times JWildfire's cam_zoom.
    let cam_zoom = num(camera, "zoom").unwrap_or(1.0);
    c.num("zoom", config.zoom as f64, num(hub, "scale").unwrap_or(100.0) / 200.0 * cam_zoom);
    let center = nums(hub.get("center")).unwrap_or(vec![0.0, 0.0]);
    c.num("pan_x", config.pan_x, center[0]);
    c.num("pan_y", config.pan_y, center[1]);
    c.num("rotation", config.rotation as f64, num(hub, "rotate").unwrap_or(0.0).to_radians());
    c.num("camera_rotation_x", config.camera_rotation_x as f64, num(camera, "pitch").unwrap_or(0.0));
    c.num("camera_rotation_y", config.camera_rotation_y as f64, num(camera, "yaw").unwrap_or(0.0));
    c.num("camera_bank", config.camera_bank as f64, num(camera, "bank").unwrap_or(0.0));
    let pos = nums(camera.get("pos"));
    let p = |i: usize| pos.as_ref().map(|p| p[i]);
    c.num("camera_x", config.camera_x as f64, p(0).unwrap_or(0.0));
    c.num("camera_y", config.camera_y as f64, p(1).unwrap_or(0.0));
    c.num("camera_z", config.camera_z as f64, p(2).or(num(camera, "zpos")).unwrap_or(0.0));
    c.num("perspective_strength", config.perspective_strength as f64, num(camera, "perspective").unwrap_or(0.0).abs());
    c.num("dof_blur_strength", config.dof_blur_strength as f64, num(camera, "dof").unwrap_or(0.0));
    let size = nums(hub.get("size")).unwrap_or(vec![1920.0, 1080.0]);
    c.eq("image_size", config.image_size, (size[0] as u32, size[1] as u32));
    c.num("filter_radius", config.filter_radius as f64, num(hub, "filter").unwrap_or(0.0));
    c.eq("preserve_z", config.preserve_z, hub["preserveZ"].as_bool().unwrap_or(false));

    // The tone map; where a .flame says nothing, this app's import defaults.
    c.num("brightness", config.brightness as f64, num(tone, "brightness").unwrap_or(1.0));
    c.num("gamma", config.gamma as f64, num(tone, "gamma").unwrap_or(2.2));
    c.num("vibrancy", config.vibrancy as f64, num(tone, "vibrancy").unwrap_or(1.0));
    c.num("white_level", config.white_level as f64, num(tone, "whiteLevel").unwrap_or(200.0));
    c.num("saturation", config.saturation as f64, num(tone, "saturation").unwrap_or(1.0));
    // In .flame's units, by this app's own export (`gamma_threshold_to_apo`):
    // its 50 or below is .flame's 0.
    c.num(
        "gamma_threshold, in .flame's units",
        super::gamma_threshold_to_apo(config.gamma_threshold) as f64,
        num(tone, "gammaThreshold").unwrap_or(0.0025),
    );
    let bg = nums(tone.get("background")).unwrap_or(vec![0.0; 3]);
    for k in 0..3 {
        c.num(&format!("background_color[{k}]"), config.background_color[k] as f64, bg[k]);
    }
    if let Some(curves) = nums(tone.get("curves")) {
        let data: Vec<f32> = curves.iter().map(|&v| v as f32).collect();
        let want = super::parse_apophysis_curves(&data);
        c.eq("tone curve points", config.tonemap_curve.points.len(), want.points.len());
        for (k, (a, b)) in config.tonemap_curve.points.iter().zip(&want.points).enumerate() {
            c.num(&format!("tone curve point {k} x"), a.x as f64, b.x as f64);
            c.num(&format!("tone curve point {k} y"), a.y as f64, b.y as f64);
        }
    }

    // The palette as the renderer draws it: rotation, squeeze, log and reverse applied.
    let colors = list(&hub["palette"], "colors");
    if !colors.is_empty() {
        let transform = PaletteTransform::from_config(config);
        let n = colors.len();
        let mut wrong = Vec::new();
        for (k, rgb) in colors.iter().enumerate() {
            let want = nums(Some(rgb)).unwrap_or_default();
            let ours = transform.sample_color(&config.palette, k as f32 / (n - 1).max(1) as f32);
            if (0..3).any(|ch| (ours[ch] as f64 - want.get(ch).copied().unwrap_or(f64::NAN)).abs() > 0.5 / 255.0) {
                wrong.push(k);
            }
        }
        if !wrong.is_empty() {
            c.fail(format!("{} of {n} palette colours differ, the first at {}", wrong.len(), wrong[0]));
        }
    }

    let solid = &hub["solid"];
    c.eq("solid rendering on", config.solid_depth_active(), !solid.is_null());
    if !solid.is_null() {
        compare_solid(c, config, solid);
    }

    compare_flame(c, "", &config.flame, hub);
}

/// The IFS: transforms, finals, xaos, solo and post symmetry. The same for a subflame.
fn compare_flame(c: &mut Check, at: &str, flame: &Flame, hub: &Value) {
    compare_transforms(c, &format!("{at}xform"), &flame.transforms, list(hub, "transforms"), &flame.subflames);
    compare_transforms(c, &format!("{at}final"), &flame.final_transforms, list(hub, "finals"), &flame.subflames);

    let rows: Vec<Option<Vec<f64>>> = list(hub, "transforms").iter().map(|t| nums(t.get("chaos"))).collect();
    let n = rows.len();
    match (&flame.xaos, rows.iter().any(Option::is_some)) {
        (None, false) => {}
        (Some(m), true) => {
            for (i, row) in rows.iter().enumerate() {
                for j in 0..n {
                    let want = row.as_ref().and_then(|r| r.get(j).copied()).unwrap_or(1.0);
                    let ours = m.get(i).and_then(|r| r.get(j)).copied().unwrap_or(f32::NAN);
                    c.num(&format!("{at}xaos[{i}][{j}]"), ours as f64, want);
                }
            }
        }
        (ours, _) => c.fail(format!("{at}xaos: this app {}, the converter {}", ours.is_some(), !ours.is_some())),
    }
    c.eq(&format!("{at}solo transform"), flame.solo_transform, num(hub, "solo").map(|v| v as usize));

    let want = match hub.get("postSymmetry") {
        Some(s) => {
            let center = nums(s.get("center")).unwrap_or(vec![0.0, 0.0]);
            PostSymmetry {
                ty: PostSymmetryType::from_xml_token(s["type"].as_str().unwrap_or("NONE")),
                order: num(s, "order").unwrap_or(3.0) as u32,
                center_x: center[0] as f32,
                center_y: center[1] as f32,
                distance: num(s, "distance").unwrap_or(1.25) as f32,
                rotation_deg: num(s, "rotation").unwrap_or(6.0) as f32,
            }
        }
        None => PostSymmetry::default(),
    };
    c.eq(&format!("{at}post symmetry"), &flame.post_symmetry, &want);
}

fn compare_transforms(c: &mut Check, what: &str, ours: &[Transform], theirs: &[Value], subflames: &[Flame]) {
    c.eq(&format!("{what}s"), ours.len(), theirs.len());
    for (k, (t, h)) in ours.iter().zip(theirs).enumerate() {
        compare_transform(c, &format!("{what} {}", k + 1), t, h, subflames);
    }
}

fn compare_transform(c: &mut Check, at: &str, t: &Transform, h: &Value, subflames: &[Flame]) {
    // `coefs` in .flame's order: a c b d e f.
    let coefs = nums(h.get("coefs")).unwrap_or(vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    for (name, ours, theirs) in [("a", t.a, coefs[0]), ("c", t.c, coefs[1]), ("b", t.b, coefs[2]), ("d", t.d, coefs[3]), ("e", t.e, coefs[4]), ("f", t.f, coefs[5])] {
        c.num(&format!("{at} {name}"), ours as f64, theirs);
    }
    c.num(&format!("{at} weight"), t.weight as f64, num(h, "weight").unwrap_or(1.0));
    c.num(&format!("{at} color"), t.color as f64, num(h, "color").unwrap_or(0.0));
    // `.flame`'s symmetry is this app's colour speed, as its import reads it.
    c.num(&format!("{at} color_speed"), t.color_speed as f64, num(h, "symmetry").or(num(h, "colorSpeed")).unwrap_or(0.0));
    c.num(&format!("{at} opacity"), t.opacity as f64, num(h, "opacity").unwrap_or(1.0));
    c.num(&format!("{at} direct_color"), t.direct_color as f64, num(h, "directColor").unwrap_or(1.0));
    match nums(h.get("post")) {
        Some(p) => {
            c.eq(&format!("{at} post affine"), t.post_affine_enabled, true);
            for (name, ours, theirs) in [("post_a", t.post_a, p[0]), ("post_c", t.post_c, p[1]), ("post_b", t.post_b, p[2]), ("post_d", t.post_d, p[3]), ("post_e", t.post_e, p[4]), ("post_f", t.post_f, p[5])] {
                c.num(&format!("{at} {name}"), ours as f64, theirs);
            }
        }
        None => c.eq(&format!("{at} post affine"), t.post_affine_enabled, false),
    }
    let planes = h.get("planes");
    for (key, ours) in [("yz", t.yz_coefs), ("zx", t.zx_coefs), ("yzPost", t.yz_post_coefs), ("zxPost", t.zx_post_coefs)] {
        let want = nums(planes.and_then(|p| p.get(key))).unwrap_or(IDENTITY_PLANE_COEFS.iter().map(|&v| v as f64).collect());
        for i in 0..6 {
            c.num(&format!("{at} {key}[{i}]"), ours[i] as f64, want[i]);
        }
    }

    // Variations by name, a name and its alias added, as this app holds
    // them; a weight of 0 is no variation (this app's `.flame` import
    // leaves those out).
    let registry = crate::variations::global_registry();
    let mut theirs: HashMap<String, (f64, Vec<&Value>, Option<i64>)> = HashMap::new();
    for v in list(h, "variations") {
        if v["known"].as_bool() != Some(true) {
            continue;
        }
        let name = v["name"].as_str().unwrap_or_default().to_string();
        let e = theirs.entry(name).or_insert((0.0, Vec::new(), None));
        e.0 += num(v, "weight").unwrap_or(0.0);
        e.1.push(v);
        // The phase, as JWildfire's fx_priority or as the hub's stage (a
        // Chaotica chain's, Fractorium's `pre_` / `post_` prefix), which
        // this app holds as a priority.
        if e.2.is_none() {
            e.2 = v["priority"].as_i64().or(match v["stage"].as_str() {
                Some("pre") => Some(-1),
                Some("post") => Some(1),
                _ => None,
            });
        }
    }
    let mut names: Vec<String> = t.variations.iter().filter(|(_, w)| **w != 0.0).map(|(n, _)| n.clone()).collect();
    names.extend(theirs.iter().filter(|(_, e)| e.0 != 0.0).map(|(n, _)| n.clone()));
    names.sort();
    names.dedup();
    for name in &names {
        let (weight, entries, priority) = theirs.get(name).cloned().unwrap_or((0.0, Vec::new(), None));
        c.num(&format!("{at} {name}"), t.variations.get(name).copied().unwrap_or(0.0) as f64, weight);
        for v in entries {
            for (p, value) in v["params"].as_object().into_iter().flatten() {
                if name == "subflame_wf" && p == "subflame_id" {
                    continue;
                }
                match t.variation_params.get(&format!("{name}.{p}")) {
                    Some(ours) => c.num(&format!("{at} {name}.{p}"), *ours as f64, value.as_f64().unwrap_or(f64::NAN)),
                    None => c.fail(format!("{at} {name}.{p}: this app has none, the converter {value}")),
                }
            }
        }
        // Held only where it overrides the variation's own phase.
        let natural = registry.get(name).map(|i| i.phase.natural_priority()).unwrap_or(0);
        let want = priority.map(|p| p as i32).filter(|&p| p != natural);
        c.eq(&format!("{at} {name} priority"), t.variation_priorities.get(name).copied(), want);
    }
    drop(registry);

    if let Some(sub) = h.get("subflame") {
        let id = t.get_variation_param("subflame_wf", "subflame_id").unwrap_or(0.0) as usize;
        match subflames.get(id) {
            Some(f) => compare_flame(c, &format!("{at} subflame "), f, sub),
            None => c.fail(format!("{at}: the converter has a subflame, this app's subflame {id} is missing")),
        }
    }
}

/// The solid, by this app's own import of JWildfire's block
/// (`solid_shading_from_sld`) made from the hub's: what the two agree on
/// is what both hold, the first material, ambient occlusion, the lights
/// that light and the one shadow strength.
fn compare_solid(c: &mut Check, config: &FractalConfig, solid: &Value) {
    let mut a: HashMap<String, String> = HashMap::new();
    let mut put = |k: &str, v: String| {
        a.insert(format!("sld_render_{k}"), v);
    };
    put("enabled", "1".into());
    put("ao_enabled", if solid["ao"].as_bool() == Some(true) { "1" } else { "0" }.into());
    for (k, field) in [("ao_intensity", "aoIntensity"), ("material_ambient0", "ambient"), ("material_diffuse0", "diffuse"), ("material_phong0", "phong"), ("material_phong_size0", "phongSize")] {
        if let Some(v) = num(solid, field) {
            put(k, v.to_string());
        }
    }
    if let Some(s) = solid["shadowType"].as_str() {
        put("shadow_type", s.into());
    }
    let lights = list(solid, "lights");
    put("ligtht_count", lights.len().to_string());
    for (i, l) in lights.iter().enumerate() {
        for (k, field) in [("azimuth", "azimuth"), ("altitude", "altitude"), ("intensity", "intensity"), ("shadow_intensity", "shadowIntensity")] {
            if let Some(v) = num(l, field) {
                put(&format!("light_{k}{i}"), v.to_string());
            }
        }
        let color = nums(l.get("color")).unwrap_or(vec![1.0; 3]);
        for (k, v) in ["red", "green", "blue"].iter().zip(color) {
            put(&format!("light_{k}{i}"), v.to_string());
        }
        put(&format!("light_shadows{i}"), if l["shadows"].as_bool() == Some(true) { "1" } else { "0" }.into());
    }
    let Some((_, want)) = super::solid_shading_from_sld(&a) else {
        c.fail("solid: this app's import does not read the converter's solid".into());
        return;
    };
    let sh = &config.solid_shading;
    for (name, ours, theirs) in [
        ("ambient", sh.ambient, want.ambient),
        ("diffuse", sh.diffuse, want.diffuse),
        ("specular", sh.specular, want.specular),
        ("shininess", sh.shininess, want.shininess),
        ("ssao_strength", sh.ssao_strength, want.ssao_strength),
        ("shadow_strength", sh.shadow_strength, want.shadow_strength),
    ] {
        c.num(&format!("solid {name}"), ours as f64, theirs as f64);
    }
    let lit = |l: &&SolidLight| l.enabled && l.intensity > 0.0;
    let ours: Vec<&SolidLight> = sh.lights.iter().filter(lit).collect();
    let theirs: Vec<&SolidLight> = want.lights.iter().filter(lit).collect();
    c.eq("solid lights that light", ours.len(), theirs.len());
    for (i, (o, t)) in ours.iter().zip(&theirs).enumerate() {
        c.num(&format!("solid light {i} azimuth"), o.azimuth as f64, t.azimuth as f64);
        c.num(&format!("solid light {i} elevation"), o.elevation as f64, t.elevation as f64);
        c.num(&format!("solid light {i} intensity"), o.intensity as f64, t.intensity as f64);
        for k in 0..3 {
            c.num(&format!("solid light {i} color[{k}]"), o.color[k] as f64, t.color[k] as f64);
        }
    }
}
