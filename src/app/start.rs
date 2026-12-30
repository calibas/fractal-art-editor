//! The Start panel's requests, and every random picture the app draws
//! (docs/archive/projects/easier-start.md, section 6): the Start panel's buttons,
//! File > Random Flame, the Random Generator.
//!
//! A random flame is a speck, a haze or half out of frame about as often as
//! it is a picture, so each is rendered small, framed and measured
//! (`scene::screening`) and another tried until one is a picture -- or
//! [`TRIES`] were, and the best of them is kept. One after another, off
//! the window's thread (`gpu::background`), before any gallery's previews.

use super::App;
use crate::animation::{Animation, LoopMode, Track, TrackSource};
use crate::config::{ConfigPath, ConfigValue, FractalConfig};
use crate::gpu::background::{self, Landing, Order};
use crate::scene::presets::PresetCategory;
use crate::scene::screening::{busiest, look, settle, Look, View};
use crate::scene::start_flames;
use crate::ui::random_generator::GenerateRequest;
use crate::ui::start::StartAction;
use egui_wgpu::wgpu;

/// How many candidates are looked at for one picture.
const TRIES: u32 = 8;

/// What becomes of what a search finds.
enum Then {
    /// Loaded, one undo step of this name.
    Load(&'static str),
    /// Opened in the Fractal Browser.
    Batch,
}

/// A search for random pictures.
struct Search {
    /// The next candidate.
    next: Box<dyn FnMut() -> Option<FractalConfig>>,
    view: View,
    wanted: usize,
    found: Vec<FractalConfig>,
    /// The best so far of the one being looked for, and how many were tried.
    best: Option<(f32, FractalConfig)>,
    tried: u32,
    then: Then,
}

impl Search {
    fn new(next: Box<dyn FnMut() -> Option<FractalConfig>>, view: View, wanted: usize, then: Then) -> Self {
        Search { next, view, wanted, found: Vec::new(), best: None, tried: 0, then }
    }

    /// A candidate was looked at (`None`: it could not be). Whether the
    /// search is over.
    fn looked_at(&mut self, seen: Option<(FractalConfig, Look)>) -> bool {
        self.tried += 1;
        let mut good = false;
        if let Some((config, look)) = seen {
            good = if PresetCategory::of(&config).is_flame() { look.is_a_picture() } else { look.shows_something() };
            if good || self.best.as_ref().is_none_or(|(rank, _)| look.rank() > *rank) {
                self.best = Some((look.rank(), config));
            }
        }
        if good || self.tried >= TRIES {
            self.found.extend(self.best.take().map(|(_, c)| c));
            self.tried = 0;
            self.wanted = self.wanted.saturating_sub(1);
        }
        self.wanted == 0
    }
}

/// A look at a picture, asked of the GPU.
enum Task {
    Settle(FractalConfig, View),
    Julia(FractalConfig),
    Dive(FractalConfig),
}

/// What a [`Task`] found.
enum Done {
    Settled(Option<(FractalConfig, Look)>),
    /// The changes that show the Julia set.
    Julia(Vec<(ConfigPath, ConfigValue)>),
    /// The changes that put the dive's place in the middle.
    Dive(Vec<(ConfigPath, ConfigValue)>),
}

/// The Start panel's work in progress.
#[derive(Default)]
pub(super) struct Start {
    search: Option<Search>,
    task: Option<Task>,
    /// The look being taken, and the picture it is about where what it finds
    /// changes that picture: another there by then is left alone.
    in_flight: Option<(Option<FractalConfig>, Landing<Done>)>,
}

impl Start {
    fn is_busy(&self) -> bool {
        self.in_flight.is_some() || self.search.is_some() || self.task.is_some()
    }

    /// A new search, instead of what was in hand.
    fn look_for(&mut self, search: Search) {
        *self = Start { search: Some(search), ..Default::default() };
    }

    fn ask(&mut self, task: Task) {
        *self = Start { task: Some(task), ..Default::default() };
    }
}

/// The names of the animations the Start panel plays: one of them still as
/// it was made goes when another picture comes.
const DIVE: &str = "Dive";
const TURN: &str = "Turn";

/// Whether what was found in `a` is about `b`: the same fractal, wherever
/// the view has gone since (an animation may be moving it).
fn same_picture(a: &FractalConfig, b: &FractalConfig) -> bool {
    a.render_mode == b.render_mode && a.escape.formula == b.escape.formula
}

fn is_ours(a: &Animation) -> bool {
    (a.name == DIVE || a.name == TURN) && a.tracks.len() == 1
}

impl App {
    /// Do what the Start panel asked for.
    pub(super) fn handle_start_action(&mut self, action: StartAction) {
        let config = self.config_manager.active_config().clone();
        match action {
            StartAction::RandomFlame => self.random_flame(),
            StartAction::RandomAnything => match PresetCategory::ALL[rand::random_range(0..PresetCategory::ALL.len())] {
                PresetCategory::Flame2d | PresetCategory::Flame3d => self.random_flame(),
                category => {
                    let mut next = random_of(category, &self.egui_layer.ctx, &self.palette_library);
                    if category == PresetCategory::Simulation {
                        // Not looked at: a run is seconds, and any seed of
                        // one is a picture.
                        let config = (0..TRIES).find_map(|_| next());
                        self.load_random(config, "history.action.random_fractal");
                    } else {
                        self.start.look_for(Search::new(next, View::Keep, 1, Then::Load("history.action.random_fractal")));
                    }
                }
            },
            StartAction::Mutate => {
                let next = move || start_flames::mutated(&config, rand::random_range(0..1_000_000_000));
                self.start.look_for(Search::new(Box::new(next), View::Keep, 1, Then::Load("history.action.start_mutate")));
            }
            StartAction::JuliaFromHere => self.start.ask(Task::Julia(config)),
            StartAction::Dive => {
                self.end_start_animation();
                self.start.ask(Task::Dive(self.config_manager.active_config().clone()));
            }
            StartAction::Turn => {
                if let Some(a) = turn(&config) {
                    self.play_start_animation(a);
                }
            }
        }
    }

    /// A random flame, looked at: the Start panel's and the File menu's.
    pub(super) fn random_flame(&mut self) {
        let next = || start_flames::random(rand::random());
        self.start.look_for(Search::new(Box::new(next), View::Frame, 1, Then::Load("history.action.random_flame")));
    }

    /// The Random Generator's Generate.
    pub(super) fn handle_generate(&mut self, request: &GenerateRequest) {
        let current = self.config_manager.active_config().palette.clone();
        let next = candidates(request, self.palette_library.palettes().to_vec(), current);
        let (wanted, then) = if request.batch { (request.settings.batch_count, Then::Batch) } else { (1, Then::Load("history.action.random_flame")) };
        let mut search = Search::new(next, View::Frame, wanted, then);
        if request.check {
            self.start.look_for(search);
            return;
        }
        while search.found.len() < search.wanted {
            search.found.extend((search.next)());
        }
        self.finish_search(search);
    }

    fn load_random(&mut self, config: Option<FractalConfig>, history: &str) {
        let Some(config) = config else { return };
        if let Err(e) = self.load_config_with_undo(config, history.to_string(), None) {
            log::error!("Failed to load a random picture: {e}");
        }
    }

    fn finish_search(&mut self, mut search: Search) {
        match search.then {
            Then::Load(history) => self.load_random(search.found.pop(), history),
            Then::Batch if !search.found.is_empty() => {
                for (i, c) in search.found.iter_mut().enumerate() {
                    c.flame.name = format!("Random {}", i + 1);
                }
                self.egui_layer.load_batch_into_fractal_browser(search.found);
                let ctx = &self.egui_layer.ctx;
                self.workspace.open_panel(crate::ui::workspace::PanelType::FractalBrowser, ctx);
            }
            Then::Batch => {}
        }
    }

    /// One step of what the Start panel has in hand: call once a frame,
    /// after its picture. Whether there is more to do.
    pub(super) fn advance_start(&mut self) -> bool {
        if let Some(done) = self.start.in_flight.as_ref().and_then(|(_, landing)| landing.take()) {
            let about = self.start.in_flight.take().and_then(|(about, _)| about);
            if about.is_none_or(|c| same_picture(&c, self.config_manager.active_config())) {
                self.start_landed(done.unwrap_or(Done::Settled(None)));
            }
        }
        if self.start.in_flight.is_some() {
            return true;
        }
        // Not on a dead device, nor while a lost one has the previews held
        // back (`gpu::recovery`), nor under an export: it waits.
        let held = crate::gpu::device::lost_pending() || crate::gpu::recovery::previews_held() || self.viewport_frozen;
        if held && self.start.is_busy() {
            crate::ui::start::set_searching(None);
            return false;
        }
        let task = self.start.task.take().or_else(|| {
            let search = self.start.search.as_mut()?;
            // A generator that failed counts as a try, so it cannot go on.
            loop {
                if let Some(c) = (search.next)() {
                    return Some(Task::Settle(c, search.view));
                }
                if search.looked_at(None) {
                    self.start.search = None;
                    return None;
                }
            }
        });
        if let Some(task) = task {
            let about = match &task {
                Task::Settle(..) => None,
                Task::Julia(config) | Task::Dive(config) => Some(config.clone()),
            };
            let ctx = self.egui_layer.ctx.clone();
            let look = async move |device: wgpu::Device, queue: wgpu::Queue| work(&device, &queue, task).await;
            self.start.in_flight = Some((about, background::run(&self.gpu.device, &self.gpu.queue, Order::First, look, move || ctx.request_repaint())));
        }
        let busy = self.start.is_busy();
        crate::ui::start::set_searching(busy.then(|| self.start.search.as_ref().map_or((0, 1), |s| (s.found.len(), s.found.len() + s.wanted))));
        busy
    }

    fn start_landed(&mut self, done: Done) {
        match done {
            Done::Settled(seen) => {
                if self.start.search.as_mut().is_some_and(|s| s.looked_at(seen)) {
                    if let Some(search) = self.start.search.take() {
                        self.finish_search(search);
                    }
                }
            }
            Done::Julia(changes) => {
                self.end_start_animation();
                if let Err(e) = self.config_manager.update_batch(changes, "history.action.start_julia".to_string()) {
                    log::error!("Julia From Here: {e}");
                }
            }
            Done::Dive(changes) => {
                if let Err(e) = self.config_manager.update_batch(changes, "history.action.start_dive".to_string()) {
                    log::error!("Dive: {e}");
                }
                let animation = dive(self.config_manager.active_config());
                self.play_start_animation(animation);
            }
        }
    }

    /// Load and play one of the panel's animations: it is in the Animation
    /// panel, to stop, change or save.
    fn play_start_animation(&mut self, mut animation: Animation) {
        self.end_start_animation();
        animation.bind_to_config(self.config_manager.active_config());
        self.animation_controller.load(animation);
        self.animation_controller.play();
    }

    /// Stop and drop a Dive or a Turn the panel started, the picture staying
    /// where it is: its track is about the picture that was there.
    pub(super) fn end_start_animation(&mut self) {
        if !self.animation_controller.animation.as_ref().is_some_and(is_ours) {
            return;
        }
        self.animation_controller.stop();
        self.animation_controller.animation = None;
        if self.render_mode.is_animating() {
            self.config_manager.set_animation_mode(false);
            // The load or change that ends it is the undo step.
            let _ = self.render_mode.exit_animation(self.config_manager.active_config());
        }
    }
}

/// The Random Generator's flames, one after another: from its seed when it
/// has one, each with a palette of the library's (a batch, the picture's own
/// unless its settings say random).
fn candidates(request: &GenerateRequest, palettes: Vec<crate::scene::palette::Palette>, current: crate::scene::palette::Palette) -> Box<dyn FnMut() -> Option<FractalConfig>> {
    use rand::{Rng, SeedableRng};
    let settings = request.settings.clone();
    let mut rng = rand::rngs::StdRng::seed_from_u64(settings.seed.unwrap_or_else(rand::random));
    let own = request.batch && !settings.random_palette;
    Box::new(move || {
        let made = crate::scene::randomize::generate_with(&settings, &mut rng);
        let mut config = FractalConfig::default();
        config.flame = made.flame;
        config.render_mode = made.render_mode;
        config.perspective_strength = made.perspective_strength;
        config.palette = match palettes.len() {
            n if n > 0 && !own => palettes[rng.random_range(0..n)].clone(),
            _ => current.clone(),
        };
        Some(config)
    })
}

/// Random pictures of a kind the Catalog has pictures of, one after another:
/// a preset, or a built-in as its entry shows it. Often in another palette
/// that suits it, and a simulation from another seed. `None` for an entry
/// that has no picture (a run too long to show).
fn random_of(category: PresetCategory, ctx: &egui::Context, library: &crate::scene::palette::PaletteLibrary) -> Box<dyn FnMut() -> Option<FractalConfig>> {
    use crate::inventory::Kind;
    let kinds: &[Kind] = match category {
        PresetCategory::EscapeTime => &[Kind::Formula, Kind::EscapePreset],
        PresetCategory::Solid => &[Kind::Solid],
        _ => &[Kind::SimPreset],
    };
    let builtins: Vec<_> = crate::inventory::scan(library, crate::inventory::Online::default())
        .into_iter()
        .filter(|e| kinds.contains(&e.kind) && e.origin == crate::provenance::Origin::Builtin && !matches!(e.key, crate::inventory::EntryKey::File { .. }))
        .collect();
    let presets: Vec<_> = crate::scene::presets::global_preset_library().presets().iter().filter(|c| PresetCategory::of(c) == category).cloned().collect();
    let palettes = library.palettes().to_vec();
    let ctx = ctx.clone();
    Box::new(move || {
        // As many of the presets, which somebody framed, as of the rest.
        let config = if builtins.is_empty() || rand::random_bool(0.5) {
            presets.get(rand::random_range(0..presets.len().max(1))).cloned()
        } else {
            crate::ui::inventory_preview::picture_of(&builtins[rand::random_range(0..builtins.len())], &ctx)
        };
        let mut config = config.filter(|c| PresetCategory::of(c) == category)?;
        if rand::random_bool(0.6) {
            if let Some(p) = crate::ui::start::another_palette(&palettes, &config, rand::random()) {
                config.palette = p.clone();
            }
        }
        if category == PresetCategory::Simulation {
            config.sim.pick_seed(u64::from(rand::random::<u32>()));
        }
        Some(config)
    })
}

// ------------------------------------------------------- looking at a picture

/// The pictures looked at to find a place: the square a preview is.
const SIDE: f32 = crate::renderer::PREVIEW_SIZE as f32;
/// Past this zoom a picture is not looked at to find a place in it: it can
/// take seconds, and the user has put the view where it is.
const DEEP: f64 = 40.0;

async fn work(device: &wgpu::Device, queue: &wgpu::Queue, task: Task) -> Done {
    use crate::gpu::recovery;
    let (Task::Settle(config, _) | Task::Julia(config) | Task::Dive(config)) = &task;
    // In flight while it renders, and counted if the device is lost under
    // it, as a preview is.
    let flight = recovery::start_preview(config);
    let stopped = flight.is_none();
    let done = match task {
        Task::Settle(config, view) => Done::Settled(if stopped { None } else { Some(settle(device, queue, config, view).await) }),
        Task::Julia(config) => Done::Julia(julia(device, queue, &config, !stopped).await),
        Task::Dive(config) => Done::Dive(place_to_dive(device, queue, &config, !stopped).await),
    };
    if let Some(flight) = flight {
        flight.finish(true);
    }
    done
}

/// The escape plane's view with the point `at` of its picture (in widths
/// from the centre) in the middle.
fn centred(config: &FractalConfig, at: [f32; 2]) -> FractalConfig {
    let mut out = config.clone();
    let edit = crate::camera::gesture::escape_pan_plane(&config.escape, [-at[0] * SIDE, -at[1] * SIDE], [SIDE, SIDE]);
    for (path, value) in edit.changes {
        let _ = crate::config::apply(&mut out, crate::config::EditingTarget::Main, &path, value);
    }
    out
}

async fn preview(device: &wgpu::Device, queue: &wgpu::Queue, config: &FractalConfig) -> image::RgbaImage {
    crate::renderer::render_preview_async(device, queue, config).await
}

/// A Julia set's view: the whole of most.
const JULIA_ZOOM: f64 = 0.2;

/// The changes that show the Julia set of a place in the picture: of the
/// busiest ones, on the set's edge, the one whose Julia set has the most to
/// it. Unlooked at, the middle's.
async fn julia(device: &wgpu::Device, queue: &wgpu::Queue, config: &FractalConfig, looking: bool) -> Vec<(ConfigPath, ConfigValue)> {
    let mut spots = vec![];
    if looking && config.escape.zoom_log2 < DEEP {
        spots = busiest(&preview(device, queue, config).await, 5);
    }
    if spots.is_empty() {
        spots.push([0.0, 0.0]);
    }
    let one = spots.len() == 1;
    let mut best: Option<(f32, FractalConfig)> = None;
    for at in spots {
        let mut c = centred(config, at);
        let (re, im) = c.escape.center_f64();
        let e = &mut c.escape;
        (e.julia, e.julia_re, e.julia_im) = (true, re as f32, im as f32);
        (e.center_re, e.center_im, e.zoom_log2) = ("0".into(), "0".into(), JULIA_ZOOM);
        let rank = if one { 0.0 } else { look(&preview(device, queue, &c).await).rank() };
        if best.as_ref().is_none_or(|(r, _)| rank > *r) {
            best = Some((rank, c));
        }
    }
    let e = &best.expect("a place at least").1.escape;
    vec![
        (ConfigPath::EscapeJulia, true.into()),
        (ConfigPath::EscapeJuliaRe, e.julia_re.into()),
        (ConfigPath::EscapeJuliaIm, e.julia_im.into()),
        (ConfigPath::EscapeCenterRe, ConfigValue::String(e.center_re.clone())),
        (ConfigPath::EscapeCenterIm, ConfigValue::String(e.center_im.clone())),
        (ConfigPath::EscapeZoomLog2, ConfigValue::Double(e.zoom_log2)),
    ]
}

/// How far a dive goes: 2^10, a thousand times.
const DIVE_DEPTH: f64 = 10.0;
/// The looks taken on the way down, each closer by the same step.
const DIVE_LOOKS: u32 = 5;

/// The changes that put a place worth diving at in the middle: the busiest
/// of the picture, then the busiest of what is there closer up, down to
/// where the dive ends -- so it ends on something.
async fn place_to_dive(device: &wgpu::Device, queue: &wgpu::Queue, config: &FractalConfig, looking: bool) -> Vec<(ConfigPath, ConfigValue)> {
    let mut c = config.clone();
    let depth = dive_depth(config);
    if looking && config.escape.zoom_log2 < DEEP {
        for _ in 0..DIVE_LOOKS {
            if let Some(at) = busiest(&preview(device, queue, &c).await, 1).first() {
                c = centred(&c, *at);
            }
            c.escape.zoom_log2 += depth / f64::from(DIVE_LOOKS);
        }
    }
    vec![(ConfigPath::EscapeCenterRe, ConfigValue::String(c.escape.center_re)), (ConfigPath::EscapeCenterIm, ConfigValue::String(c.escape.center_im))]
}

/// How far down this picture's dive goes: to where the formula stops
/// resolving, if that is nearer.
fn dive_depth(config: &FractalConfig) -> f64 {
    let room = match crate::escape::EscapeRenderer::usable_depth(&config.escape) {
        crate::escape::UsableDepth::Perturbed => f64::INFINITY,
        crate::escape::UsableDepth::Direct(limit) => limit - config.escape.zoom_log2,
    };
    DIVE_DEPTH.min(room).max(1.0)
}

/// An animation of one track between two values.
fn moving(name: &str, path: ConfigPath, from: f64, to: f64, seconds: f64, easing: crate::animation::EasingFunction, loop_mode: LoopMode) -> Animation {
    let key = |time: f64, value: f64| crate::animation::Keyframe { time, value: serde_json::json!(value), easing };
    let mut a = Animation::new(name.to_string(), seconds);
    a.loop_mode = loop_mode;
    a.tracks.push(Track::new(path.to_string_key(), TrackSource::Keyframes { keyframes: vec![key(0.0, from), key(seconds, to)] }));
    a
}

/// Down to [`dive_depth`] and back up, for ever.
fn dive(config: &FractalConfig) -> Animation {
    let from = config.escape.zoom_log2 * std::f64::consts::LOG10_2;
    let to = from + dive_depth(config) * std::f64::consts::LOG10_2;
    moving(DIVE, ConfigPath::EscapeZoomLog10, from, to, 14.0, crate::animation::EasingFunction::EaseInOutSine, LoopMode::PingPong)
}

/// Once round a 3D view, for ever: the camera's yaw.
fn turn(config: &FractalConfig) -> Option<Animation> {
    use crate::camera::gesture::{view_kind, ViewKind};
    let (path, from) = match view_kind(config) {
        ViewKind::Flame3d => (ConfigPath::CameraRotationY, f64::from(config.camera_rotation_y)),
        ViewKind::Solid | ViewKind::EscapeTerrain => (ConfigPath::EscapeCamYaw, f64::from(config.escape.cam_yaw)),
        ViewKind::SimTerrain => (ConfigPath::SimTerrainCamYaw, f64::from(config.sim.terrain.cam_yaw)),
        _ => return None,
    };
    Some(moving(TURN, path, from, from + std::f64::consts::TAU, 16.0, crate::animation::EasingFunction::Linear, LoopMode::Loop))
}

#[cfg(all(test, not(target_arch = "wasm32"), feature = "terrain"))]
mod inspection {
    use super::*;

    /// What Random Anything draws from, measured, into `output/start/any/`:
    /// `KIND=EscapeTime|Solid N=60`.
    #[test]
    #[ignore = "inspection; needs a GPU"]
    fn screen_random_pictures() {
        let (device, queue) = crate::escape::terrain::gpu_tests::device().expect("gpu");
        let dir = std::path::Path::new("output/start/any");
        std::fs::create_dir_all(dir).unwrap();
        let library = crate::scene::palette::PaletteLibrary::new();
        let kind = std::env::var("KIND").unwrap_or_else(|_| "EscapeTime".into());
        let category = PresetCategory::ALL.into_iter().find(|c| format!("{c:?}") == kind).expect("KIND");
        let mut next = random_of(category, &egui::Context::default(), &library);
        for i in 0..std::env::var("N").map_or(60, |n| n.parse().unwrap()) {
            let Some(c) = next() else { continue };
            println!("NEXT {i:03} {} coloring {} zoom {} iterations {}", c.escape.formula, c.escape.coloring, c.escape.zoom_log2, c.escape.max_iter);
            let t = std::time::Instant::now();
            let image = crate::renderer::render_preview(&device, &queue, &c);
            let l = look(&image);
            println!("LOOK {i:03} {:.3} {:.3} {:.3} {} {} ms {}", l.lit, l.contrast, l.detail, l.shows_something(), t.elapsed().as_millis(), c.flame.name);
            image.save(dir.join(format!("{kind}-{i:03}.png"))).unwrap();
        }
    }
}
