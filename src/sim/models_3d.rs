//! The three-dimensional models (docs/projects/simulation-3d.md, section
//! 2.7). Registered in `super::MODELS` after the flat ones.
//!
//! What a 3D model is given beside the flat contract (`sim::lattice`,
//! `assembler::in_3d`): `sim_c3`, the cell this invocation is;
//! `sim_read3(c)`, a cell's state with the boundary applied on every axis;
//! `SIM_NEAR` and `sim_near3(c, k)`, a cell's neighbours on the lattice in
//! force; `sim_place(c)`, where a cell is, neighbours one unit apart. An
//! agent's record is its cell and one number (`sim_agent_cell`,
//! `sim_agent_at`).
//!
//! Every growth model keeps what is solid in `.x` and the step a cell grew
//! at in `.z`, so the `age` coloring draws its rings.

use super::{AgentDef, ModelDef, ModelFeature, PresetVolume, SimPreset, StateKind, VolumeDef};
use crate::config::sim::{SimBoundary, SimInit, SimLattice, VolumeCut, VolumeStyle};
use crate::params::{ParamDef, Spec};

/// Gray-Scott in a volume: [`super::models::GRAY_SCOTT`]'s reaction with
/// the 19-point Laplacian.
///
/// The weights are scaled to Sims' flat kernel's strength -- its second
/// moment, 0.6 an axis -- so a (feed, kill) pair means the same rates in
/// both: faces 0.1, edges 0.05, isotropic to fourth order. Its most
/// negative mode is -1.6, as the flat kernel's, so the time step's bound
/// is the same too.
///
/// Channels: `.x` = A, `.y` = B, `.z` = the step the cell last changed.
pub static GRAY_SCOTT_3D: ModelDef = ModelDef {
    name: "gray_scott_3d",
    state: StateKind::Continuous,
    display_name: "Gray–Scott 3D",
    description: "Two chemicals spread and react through a block: spots become balls, stripes become sheets and tubes.",
    features: &[],
    parameters: &[
        ParamDef::new("feed", "Feed rate (F)", "How fast fresh A flows in. Together with the kill rate, this picks the pattern.", Spec::float(0.03, 0.0, 0.1)),
        ParamDef::new("kill", "Kill rate (k)", "How fast B is removed. Together with the feed rate, this picks the pattern.", Spec::float(0.063, 0.0, 0.08)),
        ParamDef::new("diffusion_a", "Diffusion A", "How fast A spreads. The pattern grows larger as it rises.", Spec::float(1.0, 0.0, 2.0)),
        ParamDef::new("diffusion_b", "Diffusion B", "How fast B spreads. It has to be slower than A, or the pattern fades.", Spec::float(0.5, 0.0, 2.0)),
    ],
    presets: &[
        SimPreset {
            name: "worms",
            display_name: "Worms",
            params: &[("feed", 0.03), ("kill", 0.063), ("diffusion_a", 1.0), ("diffusion_b", 0.5)],
            steps: 4000,
            dt: None,
            boundary: SimBoundary::Periodic,
            init: Some(SimInit::Blobs { count: 8, radius: 8 }),
            coloring: Some("channel"),
            coloring_params: &[("channel", 0.0), ("scale", 2.0), ("offset", -0.4), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Smooth, level: 0.2, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "labyrinth",
            display_name: "Labyrinth",
            params: &[("feed", 0.037), ("kill", 0.06), ("diffusion_a", 1.0), ("diffusion_b", 0.5)],
            steps: 4000,
            dt: None,
            boundary: SimBoundary::Periodic,
            init: Some(SimInit::Blobs { count: 8, radius: 8 }),
            coloring: Some("channel"),
            coloring_params: &[("channel", 0.0), ("scale", 2.0), ("offset", -0.4), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Smooth, level: 0.2, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "sponge",
            display_name: "Sponge",
            params: &[("feed", 0.039), ("kill", 0.058), ("diffusion_a", 1.0), ("diffusion_b", 0.5)],
            steps: 4000,
            dt: None,
            boundary: SimBoundary::Periodic,
            init: Some(SimInit::Blobs { count: 8, radius: 8 }),
            coloring: Some("channel"),
            coloring_params: &[("channel", 0.0), ("scale", 2.0), ("offset", -0.4), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Smooth, level: 0.2, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "sheets",
            display_name: "Sheets",
            params: &[("feed", 0.058), ("kill", 0.063), ("diffusion_a", 1.0), ("diffusion_b", 0.5)],
            steps: 4000,
            dt: None,
            boundary: SimBoundary::Periodic,
            init: Some(SimInit::Blobs { count: 8, radius: 8 }),
            coloring: Some("channel"),
            coloring_params: &[("channel", 0.0), ("scale", 2.0), ("offset", -0.4), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Smooth, level: 0.2, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "bubbles",
            display_name: "Bubbles",
            params: &[("feed", 0.014), ("kill", 0.05), ("diffusion_a", 1.0), ("diffusion_b", 0.5)],
            steps: 4000,
            dt: None,
            boundary: SimBoundary::Periodic,
            init: Some(SimInit::Blobs { count: 8, radius: 8 }),
            coloring: Some("channel"),
            coloring_params: &[("channel", 0.0), ("scale", 2.0), ("offset", -0.4), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Smooth, level: 0.2, cut: VolumeCut::Off }),
        },
    ],
    wgsl: r#"
fn sim_step(s: vec4<f32>, p: vec2<i32>) -> vec4<f32> {
    let c = sim_c3;
    var faces = sim_read3(c + vec3<i32>(1, 0, 0)).xy + sim_read3(c + vec3<i32>(-1, 0, 0)).xy;
    faces = faces + sim_read3(c + vec3<i32>(0, 1, 0)).xy + sim_read3(c + vec3<i32>(0, -1, 0)).xy;
    faces = faces + sim_read3(c + vec3<i32>(0, 0, 1)).xy + sim_read3(c + vec3<i32>(0, 0, -1)).xy;
    var edges = vec2<f32>(0.0, 0.0);
    for (var i = -1; i <= 1; i = i + 2) {
        for (var j = -1; j <= 1; j = j + 2) {
            edges = edges
                + sim_read3(c + vec3<i32>(i, j, 0)).xy
                + sim_read3(c + vec3<i32>(i, 0, j)).xy
                + sim_read3(c + vec3<i32>(0, i, j)).xy;
        }
    }
    let lap = 0.1 * faces + 0.05 * edges - 1.2 * s.xy;
    let f = mparam(0u);
    let k = mparam(1u);
    let dt = sim_dt();
    let abb = s.x * s.y * s.y;
    let na = clamp(s.x + (mparam(2u) * lap.x - abb + f * (1.0 - s.x)) * dt, 0.0, 1.0);
    let nb = clamp(s.y + (mparam(3u) * lap.y + abb - (k + f) * s.y) * dt, 0.0, 1.0);
    let age = select(s.z, f32(sim_step_index()), abs(nb - s.y) > 1.0e-4);
    return vec4<f32>(na, nb, age, 0.0);
}
"#,
    wgsl_seed: r#"
fn sim_seed(inside: f32, noise: f32, p: vec2<i32>) -> vec4<f32> {
    return vec4<f32>(1.0 - 0.5 * inside, 0.5 * inside, 0.0, 0.0);
}
"#,
    default_steps: 6000,
    passes: 1,
    repeat: None,
    measure: None,
    agents: None,
    kernel: None,
    dt_bound: None,
    diffusion: &["diffusion_a", "diffusion_b"],
    max_dt: 1.25,
    default_dt: 1.0,
    volume: Some(VolumeDef { lattices: &[SimLattice::Cubic], grid: [96; 3], style: VolumeStyle::Smooth, channel: 1, level: 0.2 }),
};

/// A cellular automaton in a block: a cell is born and stays alive by how
/// many of its neighbours are alive, and one that dies fades through the
/// remaining states before its place is free.
///
/// The counts are ranges, two for each of birth and survival: the rules
/// people trade for these automata are nearly all of that shape.
///
/// Channels: `.x` = the state, `states - 1` alive, counting down to 0,
/// empty; `.y` = the neighbours it was born with; `.z` = the step it was
/// born at.
pub static AUTOMATON_3D: ModelDef = ModelDef {
    name: "automaton_3d",
    state: StateKind::Discrete,
    display_name: "Cellular Automaton 3D",
    description: "Cells are born and survive by how many neighbors are alive, in a block of them.",
    features: &[ModelFeature::NeverStills, ModelFeature::NoTimeStep],
    parameters: &[
        ParamDef::new("around", "Neighbors", "Which cells count: the ones that touch by a face, or all 26 around a cube.", Spec::choice(1, &["Touching", "All 26 (cubic)"])),
        ParamDef::new("born_a", "Born from", "An empty cell with at least this many living neighbors comes alive.", Spec::int(5, 0, 27)),
        ParamDef::new("born_b", "Born to", "The most neighbors a cell is born with.", Spec::int(7, 0, 27)),
        ParamDef::new("born_c", "Or from", "A second range a cell is born in. 27 turns it off.", Spec::int(12, 0, 27)),
        ParamDef::new("born_d", "Or to", "The end of the second range.", Spec::int(13, 0, 27)),
        ParamDef::new("live_a", "Survives from", "A living cell with at least this many living neighbors stays alive.", Spec::int(9, 0, 27)),
        ParamDef::new("live_b", "Survives to", "The most neighbors a living cell bears.", Spec::int(26, 0, 27)),
        ParamDef::new("live_c", "Or from", "A second range a cell survives in. 27 turns it off.", Spec::int(27, 0, 27)),
        ParamDef::new("live_d", "Or to", "The end of the second range.", Spec::int(27, 0, 27)),
        ParamDef::new("states", "States", "2 and a dying cell is gone at once; more and it fades through them first.", Spec::int(5, 2, 50)),
        ParamDef::new("density", "Starting density", "How many of the cells in the starting shape are alive.", Spec::float(0.5, 0.0, 1.0)),
    ],
    presets: &[
        SimPreset {
            name: "twelvefold",
            display_name: "Twelvefold",
            params: &[("around", 0.0), ("born_a", 1.0), ("born_b", 1.0), ("born_c", 27.0), ("born_d", 27.0), ("live_a", 0.0), ("live_b", 12.0), ("live_c", 27.0), ("live_d", 27.0), ("states", 2.0), ("density", 1.0)],
            steps: 52,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 26.0), ("invert", 0.0), ("wrap", 1.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Fcc, grid: [128, 128, 128], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "octahedron",
            display_name: "Octahedron",
            params: &[("around", 0.0), ("born_a", 1.0), ("born_b", 1.0), ("born_c", 3.0), ("born_d", 3.0), ("live_a", 0.0), ("live_b", 6.0), ("live_c", 27.0), ("live_d", 27.0), ("states", 2.0), ("density", 1.0)],
            steps: 60,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 40.0), ("invert", 0.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [128, 128, 128], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "bipyramid",
            display_name: "Bipyramid",
            params: &[("around", 0.0), ("born_a", 1.0), ("born_b", 1.0), ("born_c", 27.0), ("born_d", 27.0), ("live_a", 0.0), ("live_b", 8.0), ("live_c", 27.0), ("live_d", 27.0), ("states", 2.0), ("density", 1.0)],
            steps: 60,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 60.0), ("invert", 0.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hexagonal, grid: [128, 128, 128], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "close_packed",
            display_name: "Close-Packed",
            params: &[("around", 0.0), ("born_a", 1.0), ("born_b", 1.0), ("born_c", 4.0), ("born_d", 4.0), ("live_a", 0.0), ("live_b", 12.0), ("live_c", 27.0), ("live_d", 27.0), ("states", 2.0), ("density", 1.0)],
            steps: 50,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 70.0), ("invert", 0.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hcp, grid: [128, 128, 128], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "clouds",
            display_name: "Clouds",
            params: &[("around", 1.0), ("born_a", 13.0), ("born_b", 14.0), ("born_c", 17.0), ("born_d", 19.0), ("live_a", 13.0), ("live_b", 26.0), ("live_c", 27.0), ("live_d", 27.0), ("states", 2.0), ("density", 0.495)],
            steps: 40,
            dt: None,
            boundary: SimBoundary::Periodic,
            init: Some(SimInit::Noise { amplitude: 1.0 }),
            coloring: Some("age"),
            coloring_params: &[("window", 40.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "amoeba",
            display_name: "Amoeba",
            params: &[("around", 1.0), ("born_a", 5.0), ("born_b", 7.0), ("born_c", 12.0), ("born_d", 13.0), ("live_a", 9.0), ("live_b", 26.0), ("live_c", 27.0), ("live_d", 27.0), ("states", 5.0), ("density", 0.5)],
            steps: 70,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Blob { radius: 10 }),
            coloring: Some("channel"),
            coloring_params: &[("channel", 1.0), ("scale", 0.06), ("offset", -0.2), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "pyroclastic",
            display_name: "Pyroclastic",
            params: &[("around", 1.0), ("born_a", 6.0), ("born_b", 8.0), ("born_c", 27.0), ("born_d", 27.0), ("live_a", 4.0), ("live_b", 7.0), ("live_c", 27.0), ("live_d", 27.0), ("states", 10.0), ("density", 0.5)],
            steps: 80,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Blob { radius: 6 }),
            coloring: Some("channel"),
            coloring_params: &[("channel", 0.0), ("scale", 0.09), ("offset", 0.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [96, 96, 96], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
    ],
    wgsl: r#"
fn ca3_within(n: i32, i: u32) -> bool {
    return (n >= i32(mparam(i)) && n <= i32(mparam(i + 1u))) || (n >= i32(mparam(i + 2u)) && n <= i32(mparam(i + 3u)));
}
fn sim_step(s: vec4<f32>, p: vec2<i32>) -> vec4<f32> {
    let top = f32(i32(mparam(9u)) - 1);
    var n = 0;
    if (mparam(0u) >= 0.5) {
        for (var z = -1; z <= 1; z = z + 1) {
            for (var y = -1; y <= 1; y = y + 1) {
                for (var x = -1; x <= 1; x = x + 1) {
                    if (x == 0 && y == 0 && z == 0) {
                        continue;
                    }
                    n = n + select(0, 1, sim_read3(sim_c3 + vec3<i32>(x, y, z)).x >= top);
                }
            }
        }
    } else {
        for (var k = 0; k < SIM_NEAR; k = k + 1) {
            n = n + select(0, 1, sim_read3(sim_near3(sim_c3, k)).x >= top);
        }
    }
    if (s.x <= 0.0) {
        if (ca3_within(n, 1u)) {
            return vec4<f32>(top, f32(n), f32(sim_step_index()), 0.0);
        }
        return s;
    }
    if (s.x >= top && ca3_within(n, 5u)) {
        return s;
    }
    return vec4<f32>(s.x - 1.0, s.yzw);
}
"#,
    wgsl_seed: r#"
fn sim_seed(inside: f32, noise: f32, p: vec2<i32>) -> vec4<f32> {
    let on = inside > 0.0 && noise < mparam(10u);
    return vec4<f32>(select(0.0, f32(i32(mparam(9u)) - 1), on), 0.0, 0.0, 0.0);
}
"#,
    default_steps: 60,
    passes: 1,
    repeat: None,
    measure: None,
    agents: None,
    kernel: None,
    dt_bound: None,
    diffusion: &[],
    max_dt: 1.0,
    default_dt: 1.0,
    volume: Some(VolumeDef {
        lattices: &[SimLattice::Cubic, SimLattice::Hexagonal, SimLattice::Fcc, SimLattice::Hcp],
        grid: [128; 3],
        style: VolumeStyle::Cells,
        channel: 0,
        level: 0.5,
    }),
};

/// Crystal deposition: atoms wander in from outside, and one that touches
/// the crystal hops along its surface a number of times, each hop allowed
/// with a chance that falls with the neighbours it would leave, before it
/// stays. Many hops and a low chance to leave give facets and terraces;
/// none give DLA.
///
/// The model of Aarão Reis, di Caprio, Alves and Carrasco
/// (arXiv 2610.20361), as `output/deposit-1` wrote it: theirs is one atom
/// at a time, this one has as many at once as the crystal's surface has
/// room for (`crowd`), the parallel variant `dla` uses.
///
/// Channels: `.x` = the distance from the start, plus one, where solid (so
/// the field's range gives the crystal's size); `.y` = the neighbours it
/// settled against; `.z` = the step it came.
pub static CRYSTAL_DEPOSITION: ModelDef = ModelDef {
    name: "crystal_deposition",
    state: StateKind::Agents,
    display_name: "Crystal Deposition",
    description: "Atoms wander in, touch the crystal, hop along its surface and settle: facets, terraces or dust.",
    features: &[
        ModelFeature::NeedsRng,
        ModelFeature::NeedsAgents,
        ModelFeature::NeedsMinMax,
        ModelFeature::NeverStills,
        ModelFeature::NoTimeStep,
    ],
    parameters: &[
        ParamDef::new("start", "Start", "What the crystal grows from: one atom in the middle, or the whole floor.", Spec::choice(0, &["An atom", "A floor"])),
        ParamDef::new("hops", "Hops", "How many times each atom may hop along the surface before it stays. 0 grows feathery dust, thousands grow flat faces.", Spec::float(2000.0, 0.0, 20_000.0).free()),
        ParamDef::new("stay", "Hop chance", "The chance of each hop, for every neighbor past the first that it would leave. Low values hold atoms in corners.", Spec::float(0.1, 0.0001, 1.0)),
        ParamDef::new("crowd", "Crowding", "How many atoms move at once, for each place on the surface. Less is truer and slower.", Spec::float(0.05, 0.0005, 1.0)),
        ParamDef::new("quick", "Hops a step", "How many of its hops an atom makes in one step. More is faster, up to what the graphics card bears.", Spec::int(300, 1, 1000)),
    ],
    presets: &[
        SimPreset {
            name: "terraces",
            display_name: "Terraced Cube",
            params: &[("start", 0.0), ("hops", 2000.0), ("stay", 0.05), ("crowd", 0.1), ("quick", 1000.0)],
            steps: 2000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("channel"),
            coloring_params: &[("channel", 1.0), ("scale", 0.2), ("offset", -0.05), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [64, 64, 64], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "rings",
            display_name: "Growth Rings",
            params: &[("start", 0.0), ("hops", 2000.0), ("stay", 0.05), ("crowd", 0.1), ("quick", 1000.0)],
            steps: 2000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 300.0), ("invert", 0.0), ("wrap", 1.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [64, 64, 64], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Corner }),
        },
        SimPreset {
            name: "octahedron",
            display_name: "Octahedron",
            params: &[("start", 0.0), ("hops", 10000.0), ("stay", 0.1), ("crowd", 0.05), ("quick", 1000.0)],
            steps: 14000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("channel"),
            coloring_params: &[("channel", 1.0), ("scale", 0.11), ("offset", -0.25), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Fcc, grid: [80, 80, 80], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "forest",
            display_name: "Crystal Forest",
            params: &[("start", 1.0), ("hops", 1000.0), ("stay", 0.1), ("crowd", 0.03), ("quick", 500.0)],
            steps: 6000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 6000.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Fcc, grid: [100, 100, 80], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "block",
            display_name: "Hexagonal Block",
            params: &[("start", 0.0), ("hops", 10000.0), ("stay", 0.2), ("crowd", 0.05), ("quick", 1000.0)],
            steps: 9000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("channel"),
            coloring_params: &[("channel", 1.0), ("scale", 0.11), ("offset", -0.25), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hcp, grid: [80, 92, 96], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "plate",
            display_name: "Plate",
            params: &[("start", 0.0), ("hops", 2000.0), ("stay", 0.05), ("crowd", 0.05), ("quick", 1000.0)],
            steps: 4000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("channel"),
            coloring_params: &[("channel", 1.0), ("scale", 0.16), ("offset", 0.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hexagonal, grid: [80, 92, 80], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "clusters",
            display_name: "Clusters",
            params: &[("start", 0.0), ("hops", 300.0), ("stay", 0.1), ("crowd", 0.05), ("quick", 300.0)],
            steps: 5000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 5000.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Fcc, grid: [112, 112, 112], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "dust",
            display_name: "Dust",
            params: &[("start", 0.0), ("hops", 0.0), ("stay", 0.1), ("crowd", 0.3), ("quick", 100.0)],
            steps: 1000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Center),
            coloring: Some("age"),
            coloring_params: &[("window", 3000.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Cubic, grid: [128, 128, 128], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
    ],
    wgsl: r#"
fn sim_step(s: vec4<f32>, p: vec2<i32>) -> vec4<f32> {
    let come = sim_take_deposit(p);
    if (s.x > 0.0 || come <= 0.0) {
        return s;
    }
    return vec4<f32>(dep_far(sim_c3) + 1.0, f32(dep_against(sim_c3)), f32(sim_step_index()), 0.0);
}
// Sideways the floor's block goes on round; a crystal's ends at its sides.
fn dep_wrap(c: vec3<i32>) -> vec3<i32> {
    if (mparam(0u) < 0.5) {
        return c;
    }
    let d = sim_dim3().xy;
    let q = c.xy - d * (c.xy / d);
    return vec3<i32>(select(q, q + d, q < vec2<i32>(0, 0)), c.z);
}
fn dep_solid(c: vec3<i32>) -> bool {
    let q = dep_wrap(c);
    if (any(q < vec3<i32>(0, 0, 0)) || any(q >= sim_dim3())) {
        return false;
    }
    return sim_load3(q).x > 0.0;
}
fn dep_against(c: vec3<i32>) -> i32 {
    var n = 0;
    for (var k = 0; k < SIM_NEAR; k = k + 1) {
        n = n + select(0, 1, dep_solid(sim_near3(c, k)));
    }
    return n;
}
fn dep_far(c: vec3<i32>) -> f32 {
    let at = sim_place(c);
    if (mparam(0u) >= 0.5) {
        return at.z;
    }
    return distance(at, sim_place(sim_middle3()));
}
"#,
    wgsl_seed: r#"
fn sim_seed(inside: f32, noise: f32, p: vec2<i32>) -> vec4<f32> {
    let floor_on = mparam(0u) >= 0.5;
    let on = select(all(sim_c3 == sim_middle3()), sim_c3.z == 0, floor_on);
    return vec4<f32>(select(0.0, 1.0, on), 0.0, 0.0, 0.0);
}
"#,
    default_steps: 4000,
    passes: 1,
    repeat: None,
    measure: None,
    agents: Some(AgentDef {
        count: |p, [w, h, d]| {
            // What the largest crystal the block holds has room for: a
            // ball's surface, or the floor.
            let side = w.min(h).min(d) as f64;
            let round = if p.get("start") >= 0.5 { w as f64 * h as f64 } else { std::f64::consts::PI * side * side };
            ((round * f64::from(p.get("crowd"))) as u32).clamp(4, super::MAX_AGENTS)
        },
        passes: 1,
        wgsl: r#"
// Sideways the floor's block goes on round; a crystal's ends at its sides.
fn dep_wrap(c: vec3<i32>) -> vec3<i32> {
    if (mparam(0u) < 0.5) {
        return c;
    }
    let d = sim_dim3().xy;
    let q = c.xy - d * (c.xy / d);
    return vec3<i32>(select(q, q + d, q < vec2<i32>(0, 0)), c.z);
}
fn dep_solid(c: vec3<i32>) -> bool {
    let q = dep_wrap(c);
    if (any(q < vec3<i32>(0, 0, 0)) || any(q >= sim_dim3())) {
        return false;
    }
    return sim_load3(q).x > 0.0;
}
fn dep_against(c: vec3<i32>) -> i32 {
    var n = 0;
    for (var k = 0; k < SIM_NEAR; k = k + 1) {
        n = n + select(0, 1, dep_solid(sim_near3(c, k)));
    }
    return n;
}
fn dep_far(c: vec3<i32>) -> f32 {
    let at = sim_place(c);
    if (mparam(0u) >= 0.5) {
        return at.z;
    }
    return distance(at, sim_place(sim_middle3()));
}
const DEP_TAU: f32 = 6.28318530718;
// Where an atom may hop: the places it touches, and where the lattice has
// two faces to a corner, the ones past an edge too -- an atom that could
// not turn a corner would never leave the face it landed on.
fn dep_ways() -> i32 {
    if (SIM_NEAR == 6) { return 18; }
    if (SIM_NEAR == 8) { return 20; }
    return SIM_NEAR;
}
fn dep_way(c: vec3<i32>, k: i32) -> vec3<i32> {
    if (k < SIM_NEAR) {
        return sim_near3(c, k);
    }
    // Its own layer's neighbours, moved a layer up or down; then, of a
    // square's, the corners of the layer.
    let sides = SIM_NEAR - 2;
    let j = k - SIM_NEAR;
    if (j < 2 * sides) {
        return sim_near3(c, j % sides) + vec3<i32>(0, 0, select(-1, 1, j < sides));
    }
    let n = j - 2 * sides;
    return sim_near3(sim_near3(c, n), (n + 1) % sides);
}
// A walk is thousands of draws, each turning on the ones before: one that
// rounds the other way on another machine grows another crystal there. So
// what decides a move is in whole numbers, or in products of a few bits;
// a length, whose root's last digit is anyone's, is cut to a whole one,
// off the values a grid's lengths come near.
fn dep_whole(v: f32) -> f32 {
    return floor(v + 0.37);
}
// The crystal's size, in space.
fn dep_size() -> f32 {
    return dep_whole(max(sim_minmax().y - 1.0, 0.0));
}
// How far from the middle a ball stays inside the block.
fn dep_half() -> f32 {
    let m = sim_place(sim_middle3());
    let top = sim_place(sim_dim3() - vec3<i32>(1, 1, 1));
    return min(min(min(m.x, m.y), m.z), min(min(top.x - m.x, top.y - m.y), top.z - m.z));
}
fn dep_height() -> f32 {
    return sim_place(vec3<i32>(0, 0, sim_dim3().z - 1)).z;
}
// A draw's 24 bits.
fn dep_bits(i: u32, salt: u32) -> i32 {
    return i32(agent_rand(i, salt) * 16777216.0);
}
// A way to go, any as likely as another: a place in whole numbers between
// `least` and 127 from the middle, drawn from the cube about it until one
// is there.
fn dep_ball(i: u32, salt: u32, least: i32) -> vec3<f32> {
    for (var t = 0u; t < 96u; t = t + 1u) {
        let b = dep_bits(i, salt + t);
        let v = 2 * vec3<i32>(b % 128, (b / 128) % 128, (b / 16384) % 128) - vec3<i32>(127, 127, 127);
        let far = v.x * v.x + v.y * v.y + v.z * v.z;
        if (far >= least * least && far <= 16129) {
            return vec3<f32>(v);
        }
    }
    return vec3<f32>(127.0, 1.0, 1.0);
}
fn dep_launch(i: u32, salt: u32) -> SimAgent {
    let d = sim_dim3();
    let out = dep_size() + 5.0;
    if (mparam(0u) >= 0.5) {
        let x = i32(floor(agent_rand(i, salt) * f32(d.x)));
        let y = i32(floor(agent_rand(i, salt + 20u) * f32(d.y)));
        let z = sim_settle(vec3<f32>(0.0, 0.0, min(out + 4.0, dep_height() - 1.0))).z;
        return sim_agent_at(vec3<i32>(x, y, z), 0.0);
    }
    // From the distance to a fifteenth past it.
    let r = floor(min(out * 1.0625, dep_half() - 1.0));
    return sim_agent_at(sim_settle(sim_place(sim_middle3()) + dep_ball(i, 2000u + 100u * salt, 119) * r / 128.0), 0.0);
}
fn sim_agent_seed(i: u32) -> SimAgent {
    return dep_launch(i, 1u);
}
// One move through open space: a long one when the crystal is far.
fn dep_wander(c: vec3<i32>, i: u32, k: u32, away: f32) -> vec3<i32> {
    if (away > 12.0) {
        return sim_settle(sim_place(c) + dep_ball(i, 4000u + 100u * k, 100) * (away - 6.0) / 128.0);
    }
    let n = min(i32(floor(agent_rand(i, 100u + k) * f32(SIM_NEAR))), SIM_NEAR - 1);
    return dep_wrap(sim_near3(c, n));
}
// The chance to leave so many neighbours. Multiplied out: the last digits
// of pow() are each compiler's own, and atoms tried this often would grow
// another crystal on another machine.
fn dep_stay(near: i32) -> f32 {
    var chance = 1.0;
    for (var j = 1; j < near; j = j + 1) {
        chance = chance * mparam(2u);
    }
    return chance;
}
fn sim_agent(a: SimAgent, i: u32) -> SimAgent {
    let size = dep_size();
    let on_floor = mparam(0u) >= 0.5;
    var room = 0.5 * DEP_TAU * 4.0 * (size + 1.0) * (size + 1.0);
    var edge = floor(dep_half()) - 3.0;
    var reach = min(2.0 * size + 16.0, 1.6 * edge);
    if (on_floor) {
        let d = sim_dim3();
        room = f32(d.x * d.y);
        edge = dep_height() - 5.0;
        reach = min(size + 40.0, edge + 4.0);
    }
    // As many at once as the surface has room for; the rest wait outside.
    if (f32(i) >= max(mparam(3u) * room, 1.0)) {
        return dep_launch(i, 2u);
    }
    // Grown to the block's side: it stops there.
    if (size > edge) {
        return a;
    }
    var c = sim_agent_cell(a);
    if (dep_solid(c)) {
        return dep_launch(i, 3u);
    }
    if (a.state <= 0.0) {
        for (var k = 0u; k < 80u; k = k + 1u) {
            if (dep_against(c) > 0) {
                return sim_agent_at(c, max(mparam(1u), 0.0) + 1.0);
            }
            let r = dep_whole(dep_far(c));
            if (r > reach) {
                return dep_launch(i, 4u);
            }
            // Over a floor no long moves: sideways they could pass through.
            c = dep_wander(c, i, k, select(r - size, 0.0, on_floor));
        }
        return sim_agent_at(c, 0.0);
    }
    var left = a.state;
    var near = dep_against(c);
    let quick = u32(mparam(4u));
    for (var k = 0u; k < 1000u; k = k + 1u) {
        if (k >= quick || left <= 1.0) {
            break;
        }
        left = left - 1.0;
        // One draw: the way, and what is left of it for the chance.
        let q = dep_bits(i, 400u + k) * dep_ways();
        let n = q / 16777216;
        if (near > 1 && f32(q % 16777216) / 16777216.0 >= dep_stay(near)) {
            continue;
        }
        let to = dep_wrap(dep_way(c, n));
        if (any(to < vec3<i32>(0, 0, 0)) || any(to >= sim_dim3()) || dep_solid(to)) {
            continue;
        }
        let m = dep_against(to);
        if (m > 0) {
            c = to;
            near = m;
        }
    }
    if (left <= 1.0) {
        agent_deposit3(c, 1.0);
        return dep_launch(i, 5u);
    }
    return sim_agent_at(c, left);
}
"#,
    }),
    kernel: None,
    dt_bound: None,
    diffusion: &[],
    max_dt: 1.0,
    default_dt: 1.0,
    volume: Some(VolumeDef {
        lattices: &[SimLattice::Fcc, SimLattice::Hcp, SimLattice::Cubic, SimLattice::Hexagonal],
        grid: [128; 3],
        style: VolumeStyle::Cells,
        channel: 0,
        level: 0.5,
    }),
};

/// The snow crystal of Gravner and Griffeath's three-dimensional model
/// ("Modeling snow crystal growth III: three-dimensional snowfakes",
/// arXiv 0711.4020): water vapor spreads through hexagonal prisms of air,
/// freezes onto the crystal's edge, and joins it where enough has
/// gathered -- how much is enough depending on how many neighbours the
/// place has in its layer and above or below it. Flat plates, hollow
/// columns, needles and stars come from those thresholds.
///
/// Passes: the vapor within each layer; the vapor between layers; then the
/// drift, the freezing, the joining and the melting.
///
/// Channels: `.x` = 1 in the crystal; `.y` = the ice gathered at a place;
/// `.z` = the step it joined; `.w` = the vapor.
pub static SNOW_CRYSTAL_3D: ModelDef = ModelDef {
    name: "snow_crystal_3d",
    state: StateKind::Discrete,
    display_name: "Snow Crystal 3D",
    description: "Vapor freezes onto a growing crystal: stars, plates, columns and needles.",
    features: &[ModelFeature::NeverStills, ModelFeature::NoTimeStep],
    parameters: &[
        ParamDef::new("vapor", "Vapor", "How much water vapor there is to start with. More grows faster and plainer.", Spec::float(0.1, 0.0, 1.0)),
        ParamDef::new("drift", "Drift", "How much the vapor falls past the crystal, which makes its top and bottom differ.", Spec::float(0.0, 0.0, 0.1)),
        ParamDef::new("kappa", "Held as vapor", "The share of the vapor at the crystal's edge that does not freeze there.", Spec::float(0.1, 0.0, 1.0)),
        ParamDef::new("mu", "Melting", "The share of the gathered ice that turns back into vapor each step. More rounds the small features off.", Spec::float(0.001, 0.0, 0.1)),
        ParamDef::new("b01", "Ice for a new layer", "How much ice a place needs with only the crystal above or below it. High keeps the crystal thin.", Spec::float(2.5, 0.0, 10.0)),
        ParamDef::new("b10", "Ice for a tip", "With one or two neighbors in its layer. High makes smooth-edged plates, low makes branches.", Spec::float(2.0, 0.0, 10.0)),
        ParamDef::new("b11", "Ice for a step", "With one neighbor in its layer and one above or below.", Spec::float(2.0, 0.0, 10.0)),
        ParamDef::new("b30", "Ice for a notch", "With three or more neighbors in its layer.", Spec::float(1.0, 0.0, 10.0)),
        ParamDef::new("b21", "Ice for a corner", "With two neighbors in its layer and one above or below.", Spec::float(1.0, 0.0, 10.0)),
        ParamDef::new("b31", "Ice for a hollow", "With three or more neighbors in its layer and one above or below.", Spec::float(1.0, 0.0, 10.0)),
    ],
    presets: &[
        SimPreset {
            name: "star",
            display_name: "Star",
            params: &[("vapor", 0.1), ("drift", 0.0), ("kappa", 0.05), ("mu", 0.001), ("b01", 3.0), ("b10", 1.5), ("b11", 1.5), ("b30", 1.0), ("b21", 1.0), ("b31", 1.0)],
            steps: 4400,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Blob { radius: 2 }),
            coloring: Some("age"),
            coloring_params: &[("window", 4400.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hexagonal, grid: [144, 166, 32], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "sectored_plate",
            display_name: "Sectored Plate",
            params: &[("vapor", 0.1), ("drift", 0.0), ("kappa", 0.1), ("mu", 0.001), ("b01", 2.5), ("b10", 2.0), ("b11", 2.0), ("b30", 1.0), ("b21", 1.0), ("b31", 1.0)],
            steps: 6000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Blob { radius: 2 }),
            coloring: Some("age"),
            coloring_params: &[("window", 6000.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hexagonal, grid: [128, 148, 32], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "fern",
            display_name: "Fern",
            params: &[("vapor", 0.15), ("drift", 0.0), ("kappa", 0.1), ("mu", 0.003), ("b01", 2.0), ("b10", 1.3), ("b11", 1.3), ("b30", 0.9), ("b21", 0.9), ("b31", 0.9)],
            steps: 2600,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Blob { radius: 2 }),
            coloring: Some("age"),
            coloring_params: &[("window", 2600.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hexagonal, grid: [160, 184, 40], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "capped_column",
            display_name: "Capped Column",
            params: &[("vapor", 0.1), ("drift", 0.0), ("kappa", 0.1), ("mu", 0.001), ("b01", 1.0), ("b10", 3.0), ("b11", 1.5), ("b30", 1.5), ("b21", 1.0), ("b31", 1.0)],
            steps: 5000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Blob { radius: 2 }),
            coloring: Some("age"),
            coloring_params: &[("window", 5000.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hexagonal, grid: [112, 130, 112], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
        SimPreset {
            name: "spool",
            display_name: "Spool",
            params: &[("vapor", 0.1), ("drift", 0.0), ("kappa", 0.1), ("mu", 0.001), ("b01", 1.0), ("b10", 2.0), ("b11", 1.4), ("b30", 2.4), ("b21", 1.2), ("b31", 1.0)],
            steps: 5000,
            dt: None,
            boundary: SimBoundary::Zero,
            init: Some(SimInit::Blob { radius: 2 }),
            coloring: Some("age"),
            coloring_params: &[("window", 5000.0), ("invert", 1.0), ("wrap", 0.0)],
            matte: None,
            warp: None,
            volume: Some(PresetVolume { lattice: SimLattice::Hexagonal, grid: [96, 112, 128], style: VolumeStyle::Cells, level: 0.5, cut: VolumeCut::Off }),
        },
    ],
    wgsl: r#"
// The vapor beyond the block: as much as there was, when the block's edge
// is open.
fn snow_read(c: vec3<i32>, own: f32) -> f32 {
    if (sim_outside3(c)) {
        return mparam(0u);
    }
    let s = sim_read3(c);
    return select(s.w, own, s.x > 0.5);
}
fn sim_step(s: vec4<f32>, p: vec2<i32>) -> vec4<f32> {
    if (s.x > 0.5) {
        return s;
    }
    var sum = s.w;
    for (var k = 0; k < 6; k = k + 1) {
        sum = sum + snow_read(sim_near3(sim_c3, k), s.w);
    }
    return vec4<f32>(s.xyz, sum / 7.0);
}
fn sim_step2(s: vec4<f32>, p: vec2<i32>) -> vec4<f32> {
    if (s.x > 0.5) {
        return s;
    }
    let up = snow_read(sim_c3 + vec3<i32>(0, 0, 1), s.w);
    let down = snow_read(sim_c3 - vec3<i32>(0, 0, 1), s.w);
    return vec4<f32>(s.xyz, 4.0 / 7.0 * s.w + 3.0 / 14.0 * (up + down));
}
fn sim_step3(s: vec4<f32>, p: vec2<i32>) -> vec4<f32> {
    if (s.x > 0.5) {
        return s;
    }
    let above = sim_read3(sim_c3 + vec3<i32>(0, 0, 1));
    let below = sim_read3(sim_c3 - vec3<i32>(0, 0, 1));
    let fall = mparam(1u);
    var vapor = s.w;
    if (fall > 0.0) {
        let fresh = snow_read(sim_c3 + vec3<i32>(0, 0, 1), 0.0);
        vapor = (1.0 - fall * (1.0 - below.x)) * s.w + fall * fresh;
    }
    var side = 0;
    for (var k = 0; k < 6; k = k + 1) {
        side = side + select(0, 1, sim_read3(sim_near3(sim_c3, k)).x > 0.5);
    }
    let level = above.x > 0.5 || below.x > 0.5;
    if (side == 0 && !level) {
        return vec4<f32>(s.xyz, vapor);
    }
    let ice = s.y + (1.0 - mparam(2u)) * vapor;
    vapor = mparam(2u) * vapor;
    var need = mparam(5u);
    if (level) {
        need = mparam(4u);
        if (side == 1) { need = mparam(6u); }
        else if (side == 2) { need = mparam(8u); }
        else if (side >= 3) { need = mparam(9u); }
    } else if (side >= 3) {
        need = mparam(7u);
    }
    if (ice >= need || (side >= 4 && level)) {
        return vec4<f32>(1.0, ice, f32(sim_step_index()), 0.0);
    }
    let melt = mparam(3u) * ice;
    return vec4<f32>(0.0, ice - melt, 0.0, vapor + melt);
}
"#,
    wgsl_seed: r#"
fn sim_seed(inside: f32, noise: f32, p: vec2<i32>) -> vec4<f32> {
    let on = inside > 0.5 && sim_c3.z == sim_middle3().z;
    return select(vec4<f32>(0.0, 0.0, 0.0, mparam(0u)), vec4<f32>(1.0, 1.0, 0.0, 0.0), on);
}
"#,
    default_steps: 6000,
    passes: 3,
    repeat: None,
    measure: None,
    agents: None,
    kernel: None,
    dt_bound: None,
    diffusion: &[],
    max_dt: 1.0,
    default_dt: 1.0,
    volume: Some(VolumeDef { lattices: &[SimLattice::Hexagonal], grid: [128, 148, 32], style: VolumeStyle::Cells, channel: 0, level: 0.5 }),
};
