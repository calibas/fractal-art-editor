//! The 3D engine against copies of its rules worked out on the CPU
//! (docs/projects/simulation-3d.md, section 6).

use super::app_repro_test::{read_rgba32f, repro_device};
use super::lattice;
use crate::config::sim::{SimBoundary, SimConfig, SimGrid, SimInit, SimLattice};
use crate::sim::SimRenderer;
use wgpu::*;

fn config(model: &str, l: SimLattice, d: [u32; 3], boundary: SimBoundary) -> SimConfig {
    let mut cfg = SimConfig::default();
    cfg.model = model.into();
    cfg.grid = SimGrid::new3(d[0], d[1], d[2]);
    cfg.volume.lattice = l;
    cfg.boundary = boundary;
    cfg.seed = 11;
    cfg
}

/// The cells of a run, in order of x, then y, then z.
pub(super) fn cells(device: &Device, queue: &Queue, r: &SimRenderer, cfg: &SimConfig) -> Vec<[f32; 4]> {
    let _ = device.poll(PollType::Wait { submission_index: None, timeout: None });
    let d = cfg.volume_grid().expect("a 3D grid");
    let a = lattice::atlas(d);
    let (w, h) = a.size(d);
    let field = read_rgba32f(device, queue, r.field_texture(), w, h);
    let mut out = Vec::with_capacity((d[0] * d[1] * d[2]) as usize);
    for z in 0..d[2] {
        for y in 0..d[1] {
            for x in 0..d[0] {
                let (i, j) = a.texel(d, [x, y, z]);
                out.push(field[(j * w + i) as usize]);
            }
        }
    }
    out
}

/// A coordinate under a boundary; `None` reads zero.
fn wrap(v: i32, n: i32, b: SimBoundary) -> Option<i32> {
    match b {
        SimBoundary::Periodic => Some(v.rem_euclid(n)),
        SimBoundary::Clamp => Some(v.clamp(0, n - 1)),
        SimBoundary::Zero => (0..n).contains(&v).then_some(v),
        SimBoundary::Mirror => {
            let m = v.rem_euclid(2 * n);
            Some(if m < n { m } else { 2 * n - 1 - m })
        }
    }
}

const BOUNDARIES: [SimBoundary; 4] = [SimBoundary::Periodic, SimBoundary::Clamp, SimBoundary::Zero, SimBoundary::Mirror];

/// The automaton, cell for cell, on every lattice under every boundary:
/// neighbours, edges, and where the slices are stored.
#[test]
fn the_3d_automaton_is_the_rule() {
    let Some((device, queue)) = repro_device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let d = [18u32, 14, 10];
    let n = d.map(|v| v as i32);
    for l in SimLattice::ALL {
        for b in BOUNDARIES {
            for around in [0.0f32, 1.0] {
                let mut cfg = config("automaton_3d", l, d, b);
                cfg.init = SimInit::Noise { amplitude: 1.0 };
                let born = 3.0;
                for (k, v) in [("around", around), ("born_a", born), ("born_b", born + 1.0), ("live_a", 2.0), ("live_b", 6.0), ("live_c", 9.0), ("live_d", 10.0), ("born_c", 27.0), ("born_d", 27.0), ("states", 4.0), ("density", 0.3)] {
                    cfg.model_params.insert(k.into(), v);
                }
                let mut r = SimRenderer::new(&device, &cfg, 32, 32);
                r.seed(&device, &queue, &cfg);
                let mut want: Vec<f32> = cells(&device, &queue, &r, &cfg).iter().map(|c| c[0]).collect();
                let alive = want.iter().filter(|v| **v == 3.0).count();
                assert!(alive > want.len() / 5 && alive < want.len() * 2 / 5, "{l:?}: {alive} of {} alive at the start", want.len());
                for _ in 0..7 {
                    let old = want.clone();
                    let at = |c: [i32; 3]| -> f32 {
                        match (wrap(c[0], n[0], b), wrap(c[1], n[1], b), wrap(c[2], n[2], b)) {
                            (Some(x), Some(y), Some(z)) => old[((z * n[1] + y) * n[0] + x) as usize],
                            _ => 0.0,
                        }
                    };
                    for z in 0..n[2] {
                        for y in 0..n[1] {
                            for x in 0..n[0] {
                                let near: Vec<[i32; 3]> = if around >= 0.5 {
                                    (-1..=1).flat_map(|k| (-1..=1).flat_map(move |j| (-1..=1).map(move |i| [i, j, k]))).filter(|o| *o != [0, 0, 0]).collect()
                                } else {
                                    lattice::neighbours(l, y & 1 == 1, z & 1 == 1)
                                };
                                let count = near.iter().filter(|o| at([x + o[0], y + o[1], z + o[2]]) >= 3.0).count();
                                let s = at([x, y, z]);
                                want[((z * n[1] + y) * n[0] + x) as usize] = if s <= 0.0 {
                                    if (3..=4).contains(&count) { 3.0 } else { 0.0 }
                                } else if s >= 3.0 && ((2..=6).contains(&count) || (9..=10).contains(&count)) {
                                    s
                                } else {
                                    s - 1.0
                                };
                            }
                        }
                    }
                }
                r.run_steps(&device, &queue, &cfg, 7);
                let got: Vec<f32> = cells(&device, &queue, &r, &cfg).iter().map(|c| c[0]).collect();
                let off = got.iter().zip(&want).filter(|(a, b)| a != b).count();
                assert_eq!(off, 0, "{l:?} {b:?} around {around}: {off} of {} cells differ", want.len());
                assert!(got.iter().any(|v| *v > 0.0), "{l:?} {b:?}: everything died");
            }
        }
    }
}

/// A 3D run is its step count: the same cells however it was cut into
/// batches, for every 3D model.
#[test]
fn a_3d_run_does_not_know_its_batches() {
    let Some((device, queue)) = repro_device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    for m in crate::sim::MODELS {
        let Some(v) = m.volume else { continue };
        for l in v.lattices {
            let mut cfg = config(m.name, *l, [40, 40, 32], SimBoundary::Zero);
            cfg.dt = m.default_dt;
            cfg.init = m.presets[0].init.unwrap_or_default();
            for (k, v) in m.presets[0].params {
                cfg.model_params.insert((*k).into(), *v);
            }
            let run = |cuts: &[u32]| {
                let mut r = SimRenderer::new(&device, &cfg, 32, 32);
                r.seed(&device, &queue, &cfg);
                let first = cells(&device, &queue, &r, &cfg);
                for c in cuts {
                    r.run_steps(&device, &queue, &cfg, *c);
                }
                (first, cells(&device, &queue, &r, &cfg))
            };
            let (first, a) = run(&[120]);
            let (_, b) = run(&[1, 50, 69]);
            assert!(a == b, "{} on {l:?}: the cells depend on the batches", m.name);
            assert!(a != first, "{} on {l:?}: nothing moved", m.name);
            assert!(a.iter().flatten().all(|v| v.is_finite()), "{} on {l:?}: not finite", m.name);
            let solid = a.iter().filter(|c| c[v.channel as usize] >= v.level).count();
            println!("{:<22} {l:?}: {solid} of {} solid after 120 steps", m.name, a.len());
        }
    }
}

/// Every shader of the block's renderer, on every lattice, in both styles,
/// with and without placed lights.
#[test]
fn the_volume_shaders_validate() {
    use crate::config::sim::VolumeStyle;
    use crate::sim::volume::{assemble_path, assemble_relight, assemble_walk};
    let check = |src: &str, what: &str| {
        let module = wgpu::naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{what}: {}", e.emit_to_string(src)));
        wgpu::naga::valid::Validator::new(wgpu::naga::valid::ValidationFlags::all(), wgpu::naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{what}: {}", e.emit_to_string(src)));
        use crate::variations::shader_lint;
        assert!(shader_lint::self_operations(src).is_empty(), "{what}: {:?}", shader_lint::self_operations(src));
        assert!(shader_lint::mixed_operators(src).is_empty(), "{what}: {:?}", shader_lint::mixed_operators(src));
    };
    for l in SimLattice::ALL {
        for (label, src) in crate::sim::volume::assemble_make(l) {
            check(&src, &format!("{label} {l:?}"));
        }
        for style in [VolumeStyle::Cells, VolumeStyle::Smooth] {
            for placed in [false, true] {
                check(&assemble_walk(l, style, placed), &format!("walk {l:?} {style:?} {placed}"));
                check(&assemble_relight(l, style, placed), &format!("relight {l:?} {style:?} {placed}"));
                check(&assemble_path(l, style, placed), &format!("path {l:?} {style:?} {placed}"));
            }
        }
    }
}

/// The walk's surfaces against the nearest solid cell worked out one by
/// one, each the space its faces bound, on every lattice, whole and cut:
/// where a ray meets it, and the face it meets.
#[test]
fn the_cells_are_met_where_they_are() {
    use crate::config::sim::VolumeCut;
    use crate::config::FractalConfig;
    use crate::escape::terrain_tiers::TierSurface;
    use crate::sim::terrain::sim_terrain_view;
    use crate::sim::volume::{VolumeRenderer, VolumeShape};
    let Some((device, queue)) = repro_device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let d = [22u32, 20, 18];
    let (w, h) = (60u32, 40u32);
    let view_of = |l: SimLattice, cut: VolumeCut| {
        let mut c = FractalConfig::default();
        c.render_mode = crate::scene::transforms::RenderMode::Simulation;
        c.sim = config("automaton_3d", l, d, SimBoundary::Zero);
        c.sim.volume.cut = cut;
        c.sim.volume.cut_at = 0.1;
        c.sim.terrain.cam_pitch = 0.5;
        c.sim.terrain.cam_yaw = 0.8;
        c.sim.terrain.cam_distance = 1.7;
        (c.sim.terrain.target_x, c.sim.terrain.target_y, c.sim.terrain.target_lift) = (0.5, 0.5, 0.0);
        sim_terrain_view(&c, 0, 0, [0.0, 0.0])
    };
    for (l, walls) in SimLattice::ALL.into_iter().flat_map(|l| [(l, false), (l, true)]) {
        // A few clumps in empty space, so bricks are skipped and met.
        let mut solid = vec![false; (d[0] * d[1] * d[2]) as usize];
        let at = |c: [i64; 3]| ((c[2] * d[1] as i64 + c[1]) * d[0] as i64 + c[0]) as usize;
        let mut rng = 12345u32;
        let mut next = |n: u32| {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (rng >> 16) % n
        };
        for _ in 0..90 {
            let c = [next(d[0]) as i64, next(d[1]) as i64, next(d[2]) as i64];
            solid[at(c)] = true;
            let near = lattice::neighbours(l, c[1] & 1 == 1, c[2] & 1 == 1);
            let o = near[next(near.len() as u32) as usize];
            let q = [0, 1, 2].map(|a| c[a] + o[a] as i64);
            if (0..3).all(|a| q[a] >= 0 && q[a] < d[a] as i64) {
                solid[at(q)] = true;
            }
        }
        // Or three walls behind an empty corner, each facing the camera where
        // the space skipped with the bricks of 8 before it ends.
        if walls {
            let forward = view_of(l, VolumeCut::Off).camera.forward;
            for (i, s) in solid.iter_mut().enumerate() {
                let c = [i as u32 % d[0], i as u32 / d[0] % d[1], i as u32 / (d[0] * d[1])];
                *s = (0..3).any(|a| if forward[a] < 0.0 { c[a] <= 6 } else { c[a] >= 9 });
            }
        }
        let shape = VolumeShape { grid: d, lattice: l, style: crate::config::sim::VolumeStyle::Cells, softness: 0.0 };
        let mut r = VolumeRenderer::new(&device, w, h);
        r.begin(&device, shape);
        let bytes: Vec<u8> = solid.iter().flat_map(|s| [200, 150, 100, if *s { 255u8 } else { 0 }]).collect();
        queue.write_texture(
            r.cells_texture().as_image_copy(),
            &bytes,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(d[0] * 4), rows_per_image: Some(d[1]) },
            Extent3d { width: d[0], height: d[1], depth_or_array_layers: d[2] },
        );
        r.finish(&device, &queue);
        for cut in VolumeCut::ALL {
            let view = view_of(l, cut);
            r.render(&device, &queue, &view);
            let raw = crate::escape::terrain::gpu_tests::read_buffer(&device, &queue, r.geometry_buffer(), (w * h * 16) as u64);
            let words: &[u32] = bytemuck::cast_slice(&raw);
            let cam = &view.camera;
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let (mut hits, mut off, mut turned, mut worst) = (0, 0, 0, 0.0f64);
            for py in 0..h {
                for px in 0..w {
                    let tan = (cam.fov as f64 * 0.5).tan();
                    let u = ((px as f64 + 0.5) / w as f64 - 0.5) * (w as f64 / h as f64) * 2.0 * tan;
                    let v = ((py as f64 + 0.5) / h as f64 - 0.5) * 2.0 * tan;
                    let mut dir = [0, 1, 2].map(|a| cam.forward[a] + cam.right[a] * u - cam.up[a] * v);
                    let len = dot(dir, dir).sqrt();
                    dir = dir.map(|a| a / len);
                    // What the cut takes of the ray.
                    let mut cn = [0.0; 3];
                    let (mut ca, mut cb) = if view.cut.is_empty() { (1e31, -1e31) } else { (-1e30, 1e30) };
                    for m in &view.cut {
                        let n = [m[0] as f64, m[1] as f64, m[2] as f64];
                        let (a, b) = (dot(cam.eye, n) - m[3] as f64, dot(dir, n));
                        if b > 0.0 {
                            ca = f64::max(ca, -a / b)
                        } else if -a / b < cb {
                            (cb, cn) = (-a / b, n)
                        }
                    }
                    if ca >= cb {
                        (ca, cb) = (1e31, -1e31);
                    }
                    let (mut best, mut face) = (f64::INFINITY, [0.0; 3]);
                    for z in 0..d[2] as i64 {
                        for y in 0..d[1] as i64 {
                            for x in 0..d[0] as i64 {
                                if !solid[at([x, y, z])] {
                                    continue;
                                }
                                let p = lattice::place(l, [x, y, z]);
                                let rel = [0, 1, 2].map(|a| cam.eye[a] - p[a]);
                                let (mut t0, mut t1, mut tn) = (f64::NEG_INFINITY, f64::INFINITY, [0.0; 3]);
                                for o in lattice::neighbours(l, y & 1 == 1, z & 1 == 1) {
                                    let q = lattice::place(l, [x + o[0] as i64, y + o[1] as i64, z + o[2] as i64]);
                                    let n = [0, 1, 2].map(|a| q[a] - p[a]);
                                    let (a, b) = (0.5 - dot(rel, n), dot(dir, n));
                                    if b > 0.0 { t1 = t1.min(a / b) } else if b < 0.0 { if a / b > t0 { (t0, tn) = (a / b, n) } } else if a < 0.0 { t1 = f64::NEG_INFINITY }
                                }
                                if t0 >= t1 {
                                    continue;
                                }
                                let met = if t0 < ca || t0 >= cb {
                                    (t0, tn)
                                } else if t1 > cb {
                                    (cb, cn)
                                } else {
                                    continue;
                                };
                                if met.0 < best {
                                    (best, face) = met;
                                }
                            }
                        }
                    }
                    let got = f32::from_bits(words[((py * w + px) * 4 + 3) as usize]) as f64;
                    hits += u32::from(best.is_finite());
                    if best.is_finite() != (got > 0.0) {
                        off += 1;
                    } else if best.is_finite() {
                        worst = worst.max((best - got).abs());
                        off += u32::from((best - got).abs() > 1e-2);
                        let word = words[((py * w + px) * 4) as usize];
                        let half = |w: u32| half::f16::from_bits(w as u16).to_f64();
                        let n = [half(word), half(word >> 16), half(words[((py * w + px) * 4 + 1) as usize])];
                        turned += u32::from(dot(n, face) < 0.999);
                    }
                }
            }
            println!("{l:?} walls {walls} {cut:?}: {hits} hits, {off} off, {turned} turned, worst {worst:.2e}");
            assert!(hits > 60, "{l:?} walls {walls} {cut:?}: {hits} hits");
            // A ray along an edge may fall to either side of it.
            assert!(off <= 2, "{l:?} walls {walls} {cut:?}: {off} of {} pixels differ", w * h);
            assert!(turned <= 4, "{l:?} walls {walls} {cut:?}: {turned} of {hits} hits report another face");
        }
        r.destroy();
    }
}

/// The solid cells of a block as the renderer is given them.
fn solid_cells(device: &Device, queue: &Queue, tex: &Texture, d: [u32; 3]) -> Vec<bool> {
    let row = (d[0] * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&BufferDescriptor { label: None, size: u64::from(row * d[1] * d[2]), usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        TexelCopyBufferInfo { buffer: &buf, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(d[1]) } },
        Extent3d { width: d[0], height: d[1], depth_or_array_layers: d[2] },
    );
    queue.submit([enc.finish()]);
    buf.slice(..).map_async(MapMode::Read, |r| r.expect("mapped"));
    let _ = device.poll(PollType::Wait { submission_index: None, timeout: None });
    let bytes = buf.slice(..).get_mapped_range();
    (0..d[2])
        .flat_map(|z| (0..d[1]).flat_map(move |y| (0..d[0]).map(move |x| (z * d[1] + y) * row + x * 4 + 3)))
        .map(|i| bytes[i as usize] > 127)
        .collect()
}

/// Each layer of a stack is the flat run stopped at its step -- while it
/// fills, scrolled past full, and stopped full -- and above the newest
/// there is nothing. Taken in batches of any size.
#[test]
fn a_stacks_layers_are_the_runs_steps() {
    use crate::sim::volume::{VolumeRenderer, VolumeShape};
    let Some((device, queue)) = repro_device() else {
        eprintln!("no GPU adapter; skipping");
        return;
    };
    let palette = super::app_repro_test::test_palette(&device, &queue);
    for (every, scroll, steps) in [(1u32, true, 5u32), (3, true, 50), (2, false, 40), (1, true, 8)] {
        let mut cfg = SimConfig::default();
        cfg.model = "cyclic_ca".into();
        cfg.grid = SimGrid { width: 40, height: 26, depth: 1 };
        cfg.init = SimInit::Noise { amplitude: 1.0 };
        cfg.seed = 5;
        let flat = cfg.clone();
        (cfg.stack.enabled, cfg.stack.every, cfg.stack.layers, cfg.stack.scroll) = (true, every, 8, scroll);
        let level = 4.5;
        cfg.volume.level = level;
        let d = cfg.stack_grid().expect("a stack");
        assert_eq!(d, [40, 26, 8]);
        let mut r = SimRenderer::new(&device, &cfg, 32, 32);
        r.seed(&device, &queue, &cfg);
        let mut left = steps;
        for n in [1, 4, 2, 33].into_iter().cycle() {
            if left == 0 {
                break;
            }
            r.run_steps(&device, &queue, &cfg, n.min(left));
            left -= n.min(left);
        }
        r.color(&device, &queue, &cfg, &palette);
        let mut v = VolumeRenderer::new(&device, 32, 32);
        r.volume_cells(&device, &queue, &cfg, &palette, v.begin(&device, VolumeShape { grid: d, lattice: SimLattice::Cubic, style: crate::config::sim::VolumeStyle::Cells, softness: 0.0 }));
        let got = solid_cells(&device, &queue, v.cells_texture(), d);
        let newest = if scroll { steps / every } else { (steps / every).min(7) };
        let first = newest.saturating_sub(7);
        let mut f = SimRenderer::new(&device, &flat, 32, 32);
        f.seed(&device, &queue, &flat);
        f.run_steps(&device, &queue, &flat, first * every);
        let mut solid = 0;
        for z in 0..8u32 {
            let layer = &got[(z * 40 * 26) as usize..][..40 * 26];
            if first + z > newest {
                assert!(layer.iter().all(|s| !s), "every {every}, {steps} steps: layer {z} is above the newest");
                continue;
            }
            if z > 0 {
                f.run_steps(&device, &queue, &flat, every);
            }
            let _ = device.poll(PollType::Wait { submission_index: None, timeout: None });
            let field = read_rgba32f(&device, &queue, f.field_texture(), 40, 26);
            for y in 0..26usize {
                for x in 0..40usize {
                    let want = field[(25 - y) * 40 + x][0] >= level;
                    solid += u32::from(want);
                    assert_eq!(layer[y * 40 + x], want, "every {every}, scroll {scroll}, {steps} steps: layer {z} at {x}, {y}");
                }
            }
        }
        println!("every {every}, scroll {scroll}, {steps} steps: layers from step {}, {solid} solid", first * every);
        assert!(solid > 500, "{solid} solid");
    }
}

/// 3D pictures to look at: `SIM3D="a.json;b.json"`, each a config's parts
/// over a preset's -- `{"preset": ["model", "preset"], "size": [w, h],
/// "stacked": true, "sim": {...}, ...}` -- written beside it as a PNG.
#[test]
#[ignore = "inspection; needs a GPU and SIM3D"]
fn render_volumes_for_inspection() {
    use crate::config::FractalConfig;
    fn merge(into: &mut serde_json::Value, from: &serde_json::Value) {
        match (into, from) {
            (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
                for (k, v) in b {
                    merge(a.entry(k.clone()).or_insert(serde_json::Value::Null), v);
                }
            }
            (a, b) => *a = b.clone(),
        }
    }
    let (device, queue) = repro_device().expect("gpu");
    for path in std::env::var("SIM3D").unwrap_or_default().split(';').filter(|p| !p.is_empty()) {
        let over: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).expect("read")).expect("json");
        let mut c = FractalConfig::default();
        c.render_mode = crate::scene::transforms::RenderMode::Simulation;
        let name = over["preset"][0].as_str().expect("a model");
        let m = crate::sim::MODELS.iter().find(|m| m.name == name).expect("a model");
        let pre = over["preset"][1].as_str().map(|p| m.presets.iter().find(|q| q.name == p).expect("a preset"));
        let mut set = |p: crate::config::ConfigPath, v: crate::config::ConfigValue| {
            let _ = crate::config::apply(&mut c, crate::config::EditingTarget::Main, &p, v);
        };
        set(crate::config::ConfigPath::SimModel, m.name.to_string().into());
        if let Some(pre) = pre {
            for (k, v) in crate::ui::sim_panel::preset_changes(m, pre, crate::ui::sim_panel::LayerSlot::Flat) {
                set(k, v);
            }
        }
        if over["stacked"].as_bool() == Some(true) {
            for (k, v) in crate::ui::sim_panel::view3d_changes(&c.sim.clone(), false, true) {
                let _ = crate::config::apply(&mut c, crate::config::EditingTarget::Main, &k, v);
            }
        }
        for (k, v) in crate::config::mode::look_3d(&FractalConfig::default(), &c.clone()) {
            let _ = crate::config::apply(&mut c, crate::config::EditingTarget::Main, &k, v);
        }
        let mut v = serde_json::to_value(&c).expect("json");
        let (size, parts) = (over["size"].clone(), over.as_object().expect("an object"));
        for (k, part) in parts.iter().filter(|(k, _)| !matches!(k.as_str(), "preset" | "size" | "stacked")) {
            merge(&mut v[k], part);
        }
        let c = FractalConfig::from_json(&v.to_string()).expect("a config");
        let (w, h) = (size[0].as_u64().unwrap_or(800) as u32, size[1].as_u64().unwrap_or(600) as u32);
        let t0 = std::time::Instant::now();
        let out = pollster::block_on(crate::renderer::render(&device, &queue, crate::renderer::RenderJob::new(&c, w, h), &mut crate::renderer::NoProgress)).expect("render");
        let png = path.replace(".json", ".png");
        image::save_buffer(&png, &out.rgba_data, out.width, out.height, image::ColorType::Rgba8).expect("write");
        println!("{png}: {} steps, {:.1} s", c.sim.steps, t0.elapsed().as_secs_f64());
    }
}
