//! The Catalog's previews (docs/archive/projects/catalog.md, *Phase 6*): a picture
//! of what an entry is, made by building the config that shows it and
//! rendering it with the gallery's machinery (`renderer::render_preview`),
//! lazily -- what the info pane and the grid ask for this frame, one a
//! frame -- and kept in the shared `ThumbnailCache`.
//!
//! A config per kind, through what Use does (a scratch `ConfigManager`
//! and `inventory::use_entry`), so a preview is what choosing the entry
//! would show:
//!
//! - a variation: its image of the plane (decision 2) -- four transforms
//!   that fill a square evenly, coloured by quadrant, and the variation
//!   alone as the final transform;
//! - an effect: a reference fractal before and after;
//! - a formula, field or solid: its default view; a colouring: the
//!   default formula drawn with it;
//! - a simulation model or colouring: its first layer, run to a capped
//!   step count;
//! - a generator: its run at seed 1; a modifier: the reference fractal,
//!   modified at seed 1.
//!
//! The key is the configs' hash with the entry's version, so an update or
//! an edit makes a new preview.
//!
//! What the server has a picture of is downloaded instead
//! ([`super::server_previews`], found by the same key): a simulation's
//! preview is up to 40 s of a phone's GPU.
//!
//! One set of previews serves the Catalog and every picker ([`with`]): its
//! frame begins in the UI's frame, before any panel draws
//! ([`begin_frame`]), and the app makes one a frame of what was asked.

use crate::config::{ConfigManager, FractalConfig};
use crate::inventory::{Entry, EntryKey, Family, Kind};
use std::collections::{HashMap, HashSet};

/// The registry names registered only to draw a preview (a file of the
/// user's or an example, not a plug-in): the pickers do not offer them.
/// The record an entry previews by: its file's, compiled
/// (`inventory::plugin_of`), for a Rhai file of a kind a list uses.
fn plugin_for(e: &Entry) -> Option<crate::storage::library::Plugin> {
    super::inventory::plugin_of(e)
}

/// What a preview renders, and the key its pictures are kept under.
#[derive(Clone)]
pub struct Preview {
    /// One config; an effect's two (before, after).
    pub configs: Vec<FractalConfig>,
    pub key: String,
    /// The key is the picture's own key in the cache: a preset's, as the
    /// presets' gallery cached it (`ThumbnailCache::config_hash`), so the
    /// pictures made before are found.
    pub raw: bool,
    /// The key the server's picture of each config goes by
    /// (`ui::server_previews`): the last is this preview's own (an
    /// effect's picture there is its "after"); one before it, the
    /// reference fractal, is a preset's, by its config.
    sources: Vec<String>,
}

impl Preview {
    /// Picture `i`'s key in the thumbnail cache.
    fn image(&self, i: usize) -> String {
        if self.raw { self.key.clone() } else { image_key(&self.key, i) }
    }
}

/// How far a simulation's preview runs at most. A preview runs its
/// preset's measured steps (the picture is the run at that count), but
/// on desktop a preview renders on the UI's thread: two presets measure
/// 200,000 and 2,000,000 steps, and every other first preset 24,000 or
/// fewer.
const SIM_STEPS: u32 = 25_000;
/// A simulation preview's grid side, in cells (the picture is the
/// preview's size, the grid resolved down to it).
const SIM_GRID: u32 = 512;

/// The models that sum a wide disc round every cell: a step costs 2 to 22 ms
/// on [`SIM_GRID`] (the rest, 0.04 to 3), so previewing one took 4 to 45 s.
/// Their bands are formed after a few hundred steps, and
/// show the better for a smaller grid.
const WIDE_MODELS: [&str; 2] = ["lattice4", "turing"];
/// Their steps and grid. At most 3 s.
const WIDE_STEPS: u32 = 500;
const WIDE_GRID: u32 = 256;

/// A simulation of more steps than this has no preview: at [`SIM_STEPS`] it is
/// still a flat field (the Rössler lattice's two million).
const SIM_TOO_LONG: u32 = 1_000_000;

/// A variation's preview's zoom: the frame about 4.4 units wide, so the
/// square it starts from fills half of it and most variations land within
/// it (the far-flung ones show their core).
const VARIATION_ZOOM: f32 = 0.9;
/// A colouring variation's zoom, closer: what it draws is often a unit
/// square of its own (the GLSL generators), whose pattern the wider frame
/// averages away.
const COLOUR_ZOOM: f32 = 1.8;

/// The families whose entries have previews (the grid's toggle).
pub fn has_previews(family: Family) -> bool {
    matches!(family, Family::Fractals | Family::Variations | Family::Effects | Family::Escape | Family::Solids | Family::Simulation | Family::Scripts)
}

/// The reference fractal an effect is shown on and a modifier modifies:
/// the first preset, a flame.
fn reference() -> FractalConfig {
    crate::scene::presets::global_preset_library()
        .presets()
        .iter()
        .find(|p| p.render_mode == crate::scene::transforms::RenderMode::TwoD && !p.flame.transforms.is_empty())
        .cloned()
        .unwrap_or_default()
}

/// A variation's image of the plane: four transforms, each a quarter of
/// the square [-1, 1]^2 with its own colour, so the chaos game fills the
/// square evenly; the variation alone as the final transform.
fn plane(name: &str, three_d: bool, ctx: &egui::Context) -> Option<FractalConfig> {
    use crate::scene::transforms::{RenderMode, Transform};
    use crate::variations::{definition::Feature, VariationPhase};
    let (pre_post, colours) = {
        let reg = crate::variations::global_registry();
        let v = reg.get(name)?;
        (matches!(v.phase, VariationPhase::Pre | VariationPhase::Post), v.has_feature(Feature::WritesColor) || v.has_feature(Feature::WritesRgb))
    };
    let mut config = FractalConfig::default();
    config.render_mode = if three_d { RenderMode::ThreeD } else { RenderMode::TwoD };
    config.flame.transforms.clear();
    for (i, (e, f)) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].into_iter().enumerate() {
        let mut t = Transform::new();
        t.a = 0.5;
        t.b = 0.0;
        t.c = 0.0;
        t.d = 0.5;
        t.e = e;
        t.f = f;
        t.weight = 1.0;
        t.color = i as f32 / 3.0;
        t.color_speed = 0.0;
        if !colours {
            t.set_variation("linear", 1.0);
            // The final applies to the transforms that attach it.
            t.final_attachments = vec![0];
        }
        config.flame.transforms.push(t);
    }
    if !colours {
        let mut fin = Transform::new();
        // A pre or post variation moves the point around the normal ones:
        // alone, nothing would carry it through.
        if pre_post {
            fin.set_variation("linear", 1.0);
        }
        config.flame.final_transforms = vec![fin];
    }
    config.zoom = VARIATION_ZOOM;
    config.palette = plane_palette();
    if colours {
        // A variation's own colours, dense on its square: their hue kept
        // where they are bright, not clipped to white.
        config.highlight_mode = crate::scene::tonemap::HighlightMode::MaxNorm;
        config.zoom = COLOUR_ZOOM;
    }
    let _ = ctx;
    let mut cm = ConfigManager::new(config);
    if colours {
        // A final's colour writes are discarded (colour is settled before
        // the final chain), so a variation that colours -- direct colour,
        // the GLSL generators -- runs in the quarters themselves: the
        // square, filled and coloured by it.
        for i in 0..4 {
            super::transforms::add_variation(&mut cm, crate::config::TransformRef::Normal(i), name).ok()?;
        }
    } else {
        super::transforms::add_variation(&mut cm, crate::config::TransformRef::Final(0), name).ok()?;
    }
    Some(cm.active_config().clone())
}

/// The palette of the previews of formulas, solids, simulations and their
/// colorings. Fire suited none of them: red slabs, and a hard line where an
/// escape-time picture runs through it again.
///
/// - Escape-time: what choosing a formula gives.
/// - A lit 3D surface: Teal and Orange (the Duotone pack's), whose dark end
///   is light enough to show the shape on black.
/// - A simulation: Harbor Night (the Perceptual pack's), dark to light. Not
///   a seamless one: many models color by a value from 0 to 1, whose two
///   ends would be one color (Rule 90 and Ising came out blank).
///
/// By their colors, not looked up in the packs, so that a preview's key is
/// the same on every machine, whatever packs are on.
fn engine_palette(config: &FractalConfig) -> crate::scene::palette::Palette {
    use crate::scene::palette::{ColorStop, Palette};
    let made = |stops: &[(f32, [u8; 3])]| {
        Palette::new("Catalog preview", stops.iter().map(|&(position, c)| ColorStop { position, color: c.map(|v| v as f32 / 255.0) }).collect())
    };
    if config.render_mode == crate::scene::transforms::RenderMode::Simulation {
        made(&[
            (0.0, [0x08, 0x05, 0x1c]),
            (0.125, [0x1f, 0x1b, 0x4d]),
            (0.25, [0x38, 0x35, 0x85]),
            (0.375, [0x23, 0x59, 0x9d]),
            (0.5, [0x00, 0x7c, 0xa7]),
            (0.625, [0x00, 0xa0, 0xb1]),
            (0.75, [0x04, 0xc5, 0xb5]),
            (0.875, [0x85, 0xe0, 0x92]),
            (1.0, [0xeb, 0xed, 0x6d]),
        ])
    } else if crate::config::mode::surface_3d(config) {
        made(&[
            (0.0, [0x06, 0x30, 0x3a]),
            (0.2, [0x1a, 0x8a, 0x94]),
            (0.38, [0x9f, 0xd4, 0xcc]),
            (0.5, [0xff, 0xe2, 0xb8]),
            (0.68, [0xff, 0x8a, 0x2a]),
            (0.86, [0x7a, 0x2e, 0x10]),
            (1.0, [0x06, 0x30, 0x3a]),
        ])
    } else {
        Palette::escape_default()
    }
}

/// The variations' palette: Fire without its black end, which on the black
/// background hid whatever was drawn at that end -- dark red, orange,
/// yellow, cream, evenly spaced, one a quarter of the square (the ends of a
/// seamless palette would make two quarters one color).
fn plane_palette() -> crate::scene::palette::Palette {
    let mut fire = crate::scene::palette::Palette::fire();
    fire.stops.retain(|s| s.color.iter().any(|c| *c > 0.05));
    let n = fire.stops.len().max(2) - 1;
    for (i, s) in fire.stops.iter_mut().enumerate() {
        s.position = i as f32 / n as f32;
    }
    fire.name = "Catalog preview".to_string();
    fire.built_in = false;
    fire
}

/// The camera's pitch for a z-only variation's preview, radians: enough to
/// see its relief over the plane.
const DEPTH_PITCH: f32 = -0.9;

/// The config the Flame Attractor `name` is previewed on: it draws the
/// config's flame, and a default config has none (its previews were
/// blank). In 2D the Sierpinski Gasket preset, a Flame Attractor framed
/// already; in 3D the Sierpinski tetrahedron the solid's tests draw (four
/// half-scale `linear3D` maps), which a flat flame has no volume for.
fn attractor_config(name: &str) -> Option<FractalConfig> {
    if name != "ifs_flame_3d" {
        let mut c = crate::resources::presets::load_embedded_presets().ok()?.into_iter().find(|c| c.flame.name == "Sierpinski Gasket")?;
        // The preset's relief is its own look, not the thing previewed.
        c.escape.shading = Default::default();
        return Some(c);
    }
    let mut c = FractalConfig::default();
    c.flame.name = "Sierpinski Tetrahedron".into();
    c.flame.transforms = [(0.0, 0.0, 0.0, 0.08), (1.0, 1.0, 0.0, 0.36), (1.0, 0.0, 1.0, 0.64), (0.0, 1.0, 1.0, 0.92)]
        .into_iter()
        .map(|(e, f, g, color)| {
            let mut t = crate::scene::transforms::Transform::new();
            t.variations.clear();
            t.set_variation("linear3D", 0.5);
            (t.e, t.f, t.g, t.color) = (e, f, g, color);
            t
        })
        .collect();
    c.flame.final_transforms.clear();
    c.escape.cam_pitch = -0.15;
    c.escape.cam_yaw = 2.6;
    Some(c)
}

fn is_attractor(name: &str) -> bool {
    name.starts_with("ifs_flame")
}

/// The config that shows `e`, through what Use does; `None` for a kind
/// with no picture of its own.
fn configs(e: &Entry, ctx: &egui::Context, palettes: &[crate::scene::palette::Palette]) -> Option<Vec<FractalConfig>> {
    let gpu = matches!(e.kind, Kind::Variation | Kind::Effect | Kind::Formula | Kind::Coloring | Kind::Field | Kind::FieldColoring | Kind::Solid | Kind::SolidColoring | Kind::SimModel | Kind::SimColoring);
    let plugin = if gpu { plugin_for(e) } else { None };
    let usable = e.installed && (matches!(e.key, EntryKey::Registered(..) | EntryKey::Recipe(..)) || plugin.is_some());
    match e.kind {
        Kind::Variation if usable => {
            let name = plugin.as_ref().map(|p| p.key.clone()).or_else(|| super::inventory::applied_name(e))?;
            // A 3D variation in 3D: drawn flat, a z-only one (`Depth3D`)
            // put every point at the origin and a full 3D one lost what
            // it does -- their previews were blank.
            use crate::variations::VariationCategory as C;
            let category = crate::variations::global_registry().get(&name).map(|v| v.category);
            let three_d = matches!(category, Some(C::Only3D | C::Full3D | C::Depth3D));
            let mut config = plane(&name, three_d, ctx)?;
            if category == Some(C::Depth3D) {
                // Its z alone moves: x and y carried through beside it,
                // and the camera tilted to see the relief.
                if let Some(fin) = config.flame.final_transforms.first_mut() {
                    fin.variations.entry("linear".into()).or_insert(1.0);
                }
                config.camera_rotation_x = DEPTH_PITCH;
            }
            Some(vec![config])
        }
        Kind::Effect if usable => {
            let before = reference();
            let mut cm = ConfigManager::new(before.clone());
            super::inventory::use_entry_with(e, plugin, ctx, &mut cm);
            let after = cm.active_config().clone();
            (after.color_effects.len() != before.color_effects.len() || after.density_effects.len() != before.density_effects.len()).then(|| vec![before, after])
        }
        Kind::Formula | Kind::Coloring | Kind::Field | Kind::FieldColoring | Kind::Solid | Kind::SolidColoring | Kind::SimModel | Kind::SimColoring | Kind::EscapePreset | Kind::SimPreset if usable => {
            let mut cm = ConfigManager::new(FractalConfig::default());
            // A colouring draws something: the default formula, field or
            // solid first (a built-in's pick does this itself; a file's
            // plug-in path takes what the config has).
            match e.kind {
                Kind::Coloring => {
                    if let Some(f) = crate::escape::FORMULAS.first() {
                        super::escape_panel::choose_formula(&mut cm, f);
                    }
                    // The colouring's own defaults: the formula's preset
                    // tuned its colouring's parameters (`scale` 0.03 for
                    // the Mandelbrot's), which another colouring with a
                    // parameter of that name would read.
                    let mut config = cm.active_config().clone();
                    config.escape.coloring_params.clear();
                    cm = ConfigManager::new(config);
                }
                Kind::FieldColoring => {
                    if let Some(f) = crate::escape::fields::FIELDS.first() {
                        super::escape_panel::choose_field(&mut cm, f);
                    }
                }
                // A colouring on the model and preset that name it (a
                // preset names the colouring it is to be seen through):
                // Gray-Scott's spots were the wrong picture for most.
                Kind::SimColoring => {
                    let name = plugin.as_ref().map(|p| p.key.clone()).or_else(|| super::inventory::applied_name(e)).unwrap_or_default();
                    if let Some((m, pre)) = super::sim_panel::preset_for_coloring(&name) {
                        super::sim_panel::choose_first_layer_model(&mut cm, m);
                        super::sim_panel::apply_first_layer_preset(&mut cm, m, pre);
                    }
                }
                Kind::SolidColoring => {
                    // A solid it draws: a built-in solid where it colours
                    // one, else the Flame Attractor (Measure reads the
                    // flame's density) on the attractor's flame.
                    let name = super::inventory::applied_name(e).unwrap_or_default();
                    let coloring = crate::escape::ifs::IFS_COLORINGS.iter().find(|c| c.name == name);
                    let applies = |d: &&&crate::escape::ifs::IfsDef| coloring.is_none_or(|c| crate::escape::ifs::coloring_applies(d, c));
                    let solid = crate::escape::ifs::IFS_DEFS.iter().filter(|d| !is_attractor(d.name)).find(applies).or_else(|| {
                        crate::escape::ifs::IFS_DEFS.iter().filter(|d| is_attractor(d.name)).find(applies)
                    });
                    if let Some(d) = solid {
                        if is_attractor(d.name) {
                            cm = ConfigManager::new(attractor_config(d.name)?);
                        }
                        super::escape_panel::choose_solid(&mut cm, d);
                    }
                }
                Kind::Solid if super::inventory::applied_name(e).is_some_and(|n| is_attractor(&n)) => {
                    cm = ConfigManager::new(attractor_config(&super::inventory::applied_name(e).unwrap_or_default())?);
                }
                _ => {}
            }
            super::inventory::use_entry_with(e, plugin, ctx, &mut cm);
            // A model at its first preset: its parameters, time step,
            // boundary, initial field, steps and colouring -- one default
            // field and colouring drew nothing for most models.
            if e.kind == Kind::SimModel {
                let model = crate::sim::model_or_default(&cm.active_config().sim.model);
                if let Some(pre) = model.presets.first() {
                    super::sim_panel::apply_first_layer_preset(&mut cm, model, pre);
                }
            }
            let mut config = cm.active_config().clone();
            if config.render_mode == crate::scene::transforms::RenderMode::Simulation {
                let sim = &config.sim;
                if sim.steps > SIM_TOO_LONG {
                    return None;
                }
                let wide = WIDE_MODELS.contains(&sim.model.as_str()) || sim.layers.iter().any(|l| WIDE_MODELS.contains(&l.model.as_str()));
                // The grid the presets were measured at the scale of: on
                // the preview's own 256 cells SmoothLife's gliders die.
                let (steps, grid) = if wide { (WIDE_STEPS, WIDE_GRID) } else { (SIM_STEPS, SIM_GRID) };
                config.sim.steps = config.sim.steps.min(steps);
                config.sim.grid = crate::config::sim::SimGrid { width: grid, height: grid };
            }
            config.palette = engine_palette(&config);
            Some(vec![config])
        }
        Kind::Generator | Kind::Modifier => {
            let EntryKey::File { store: crate::storage::library::Store::Scripts, file, shipped } = &e.key else { return None };
            let text = match shipped {
                true => crate::script::library::EMBEDDED.iter().find(|(n, _)| n == file).map(|(_, s)| s.to_string()),
                false => crate::storage::manage::load(crate::storage::library::Store::Scripts, file),
            }?;
            let untrusted = !shipped && e.link.as_ref().is_some_and(|l| l.from_others);
            let base = if e.kind == Kind::Modifier { reference() } else { FractalConfig::default() };
            let mut host = crate::script::ScriptHost::with_palettes(palettes.to_vec());
            if untrusted {
                host = host.with_untrusted_entry();
            }
            let outcome = host.run(&text, &base, 1, HashMap::new()).ok()?;
            Some(vec![outcome.config])
        }
        _ => None,
    }
}

/// The preview of `e`, or `None` for an entry with none.
pub fn preview(e: &Entry, ctx: &egui::Context, palettes: &[crate::scene::palette::Palette]) -> Option<Preview> {
    // A preset is its own picture.
    if let EntryKey::Preset(name) = &e.key {
        let config = crate::inventory::preset(name)?;
        let key = crate::storage::thumbnail_cache::ThumbnailCache::config_hash(&config);
        return Some(Preview { configs: vec![config], sources: vec![key.clone()], key, raw: true });
    }
    let configs = configs(e, ctx, palettes)?;
    let mut sources: Vec<String> = configs.iter().map(crate::storage::thumbnail_cache::ThumbnailCache::config_hash).collect();
    let key = hash16(&format!("catalog-preview-1{}{}", sources.concat(), e.version.as_deref().unwrap_or("")));
    if let Some(last) = sources.last_mut() {
        *last = key.clone();
    }
    Some(Preview { configs, key, raw: false, sources })
}

fn hash16(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// One picture's key in the cache: the preview's, and which of its
/// configs.
fn image_key(key: &str, i: usize) -> String {
    hash16(&format!("{key}/{i}"))
}

/// Where a preview stands.
pub enum Shown {
    /// The entry has no picture of its own.
    None,
    /// Being made.
    Pending,
    /// Its pictures (an effect's two).
    Ready(Vec<egui::TextureHandle>),
}

thread_local! {
    /// The previews, the Catalog's and the pickers' (the UI is one thread).
    static SHARED: std::cell::RefCell<Previews> = std::cell::RefCell::new(Previews::default());
}

/// The shared previews, for one call (not re-entered: building a preview
/// draws no picker).
pub fn with<R>(f: impl FnOnce(&mut Previews) -> R) -> R {
    SHARED.with(|p| f(&mut p.borrow_mut()))
}

/// A new frame for the shared previews: called once a frame before any
/// panel draws.
pub fn begin_frame(ctx: &egui::Context) {
    with(|p| p.begin_frame(ctx));
}

/// The preview of `e` from the shared previews, asking for it when it is
/// not made.
pub fn want(e: &Entry, ctx: &egui::Context, palettes: &[crate::scene::palette::Palette]) -> Shown {
    with(|p| p.want(e, ctx, palettes))
}

/// The previews asked for, made and shown.
#[derive(Default)]
pub struct Previews {
    /// Each entry's preview, built once (an entry without one: `None`).
    built: HashMap<(EntryKey, Option<String>), Option<Preview>>,
    textures: HashMap<String, Vec<egui::TextureHandle>>,
    /// Asked for this frame and not made: rendered first-asked first.
    wanted: Vec<Preview>,
    failed: HashSet<String>,
    /// The server's pictures, tried before rendering.
    server: super::server_previews::ServerPreviews,
    /// How many previews were asked for this frame (made or not).
    asked: usize,
    /// The textures showing a quarantined preview's placeholder
    /// (`gpu::recovery`), dropped -- so made again -- when previews are let
    /// out of quarantine (`releases_seen` behind `recovery::releases`).
    placeholders: HashSet<String>,
    releases_seen: u32,
    #[cfg(target_arch = "wasm32")]
    in_flight: Option<String>,
    /// Made on the web: the key, its pictures, whether one is a placeholder.
    #[cfg(target_arch = "wasm32")]
    landed: std::rc::Rc<std::cell::RefCell<Vec<(String, Vec<image::RgbaImage>, bool)>>>,
}

/// Keep a picture in the shared thumbnail cache (not a test's: on disk,
/// the cache is the user's).
fn save(key: &str, image: &image::RgbaImage) {
    if cfg!(test) {
        return;
    }
    if let Err(e) = crate::storage::thumbnail_cache::shared_thumbnail_cache().save(key, image) {
        log::info!("catalog preview not cached: {e}");
    }
}

fn upload(ctx: &egui::Context, key: &str, images: &[image::RgbaImage]) -> Vec<egui::TextureHandle> {
    images
        .iter()
        .enumerate()
        .map(|(i, img)| {
            let color = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
            ctx.load_texture(format!("catalog_preview_{key}_{i}"), color, egui::TextureOptions::LINEAR)
        })
        .collect()
}

impl Previews {
    /// A new frame: what was asked for last frame is asked again by what
    /// is still on screen.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        self.wanted.clear();
        self.asked = 0;
        self.server.poll(ctx.input(|i| i.time));
        let releases = crate::gpu::recovery::releases();
        if releases != self.releases_seen {
            self.releases_seen = releases;
            for key in self.placeholders.drain() {
                self.textures.remove(&key);
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let landed: Vec<_> = self.landed.borrow_mut().drain(..).collect();
            for (key, images, placeholder) in landed {
                if self.in_flight.as_deref() == Some(key.as_str()) {
                    self.in_flight = None;
                }
                if placeholder {
                    self.placeholders.insert(key.clone());
                }
                let textures = upload(ctx, &key, &images);
                self.textures.insert(key, textures);
            }
        }
    }

    /// The quarantined configs behind `e`'s preview, when it shows a
    /// placeholder.
    fn stopped_keys(&self, e: &Entry) -> Vec<String> {
        let id = (e.key.clone(), e.version.clone());
        let Some(Some(p)) = self.built.get(&id) else { return Vec::new() };
        if !self.placeholders.contains(&p.key) {
            return Vec::new();
        }
        p.configs
            .iter()
            .map(crate::gpu::recovery::preview_key)
            .filter(|k| crate::gpu::recovery::is_quarantined(k))
            .collect()
    }

    /// How many previews were asked for this frame, made or not.
    #[cfg(test)]
    pub fn asked(&self) -> usize {
        self.asked
    }

    /// The preview of `e` as it stands, asking for it when it is not made.
    pub fn want(&mut self, e: &Entry, ctx: &egui::Context, palettes: &[crate::scene::palette::Palette]) -> Shown {
        self.asked += 1;
        let id = (e.key.clone(), e.version.clone());
        // A file not compiled yet: compiled before the next frame (never
        // inside a draw, `inventory::compile_requested`); not "no preview".
        if !self.built.contains_key(&id) && super::inventory::compile_pending(e) {
            ctx.request_repaint();
            return Shown::Pending;
        }
        if !self.built.contains_key(&id) {
            let p = preview(e, ctx, palettes);
            self.built.insert(id.clone(), p);
        }
        let Some(p) = self.built.get(&id).cloned().flatten() else { return Shown::None };
        self.want_preview(p, ctx)
    }

    /// `p` as it stands, asking for it when it is not made.
    fn want_preview(&mut self, p: Preview, ctx: &egui::Context) -> Shown {
        if let Some(t) = self.textures.get(&p.key) {
            return Shown::Ready(t.clone());
        }
        if self.failed.contains(&p.key) {
            return Shown::None;
        }
        // Made before (this run or another): from the cache.
        let mut cache = crate::storage::thumbnail_cache::shared_thumbnail_cache();
        let cached: Option<Vec<image::RgbaImage>> = (0..p.configs.len()).map(|i| cache.load(&p.image(i))).collect();
        drop(cache);
        if let Some(images) = cached {
            let t = upload(ctx, &p.key, &images);
            self.textures.insert(p.key.clone(), t.clone());
            return Shown::Ready(t);
        }
        // On the server: downloaded, not rendered.
        use super::server_previews::Found;
        let found: Vec<Found> = p.sources.iter().map(|s| self.server.ask(s, ctx)).collect();
        if found.contains(&Found::Waiting) {
            // A landing wakes the UI itself; this is for the time limits.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            return Shown::Pending;
        }
        if !found.contains(&Found::No) {
            let images: Vec<image::RgbaImage> = self.downloaded(&p).into_iter().flatten().collect();
            if images.len() == p.configs.len() {
                for (i, img) in images.iter().enumerate() {
                    save(&p.image(i), img);
                }
                let t = upload(ctx, &p.key, &images);
                self.textures.insert(p.key.clone(), t.clone());
                return Shown::Ready(t);
            }
        }
        if !self.wanted.iter().any(|w| w.key == p.key) {
            self.wanted.push(p);
        }
        ctx.request_repaint();
        Shown::Pending
    }

    /// `p`'s pictures the server gave, `None` for one to render. The
    /// reference fractal's is kept: every effect's preview starts with it.
    fn downloaded(&mut self, p: &Preview) -> Vec<Option<image::RgbaImage>> {
        let last = p.sources.len().saturating_sub(1);
        p.sources.iter().enumerate().map(|(i, s)| self.server.picture(s, i < last)).collect()
    }

    /// Desktop: make the first preview asked for (one a frame, after the
    /// UI). Gives whether one was made.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn generate_one<F>(&mut self, ctx: &egui::Context, render: F) -> bool
    where
        F: Fn(&FractalConfig) -> Option<image::RgbaImage>,
    {
        let Some(p) = self.wanted.first().cloned() else { return false };
        self.wanted.remove(0);
        // `None`: quarantined after a lost device (`gpu::recovery`): its
        // placeholder is shown and never cached, so trying it again renders.
        let made: Vec<Option<image::RgbaImage>> = self.downloaded(&p).into_iter().zip(&p.configs).map(|(d, c)| d.or_else(|| render(c))).collect();
        for (i, img) in made.iter().enumerate() {
            if let Some(img) = img {
                save(&p.image(i), img);
            }
        }
        if made.iter().any(Option::is_none) {
            self.placeholders.insert(p.key.clone());
        }
        let images: Vec<image::RgbaImage> = made.into_iter().map(|m| m.unwrap_or_else(|| crate::gpu::recovery::placeholder(crate::renderer::PREVIEW_SIZE))).collect();
        let t = upload(ctx, &p.key, &images);
        self.textures.insert(p.key, t);
        true
    }

    /// The web: start the first preview asked for, one at a time.
    #[cfg(target_arch = "wasm32")]
    pub fn start_next(&mut self, device: &egui_wgpu::wgpu::Device, queue: &egui_wgpu::wgpu::Queue, ctx: &egui::Context) {
        if self.in_flight.is_some() {
            return;
        }
        let Some(p) = self.wanted.first().cloned() else { return };
        self.in_flight = Some(p.key.clone());
        let downloaded = self.downloaded(&p);
        let (device, queue, ctx, landed) = (device.clone(), queue.clone(), ctx.clone(), self.landed.clone());
        wasm_bindgen_futures::spawn_local(async move {
            use crate::gpu::recovery;
            let mut images = Vec::new();
            let mut placeholder = false;
            for (c, downloaded) in p.configs.iter().zip(downloaded) {
                if let Some(image) = downloaded {
                    images.push(image);
                    continue;
                }
                // Quarantined after a lost device: the placeholder. In
                // flight while it renders, so a reload after a loss finds it.
                let key = recovery::preview_key(c);
                if recovery::is_quarantined(&key) {
                    images.push(recovery::placeholder(crate::renderer::PREVIEW_SIZE));
                    placeholder = true;
                    continue;
                }
                recovery::begin_preview(&key, &c.flame.name);
                images.push(crate::renderer::render_preview_async(&device, &queue, c).await);
                recovery::end_preview();
            }
            landed.borrow_mut().push((p.key, images, placeholder));
            ctx.request_repaint();
        });
    }
}

/// Under a preview the GPU stopped while drawing (`gpu::recovery`): why
/// it is a crossed tile, and Try Again (it is drawn once more).
pub fn stopped_note(ui: &mut egui::Ui, e: &Entry) {
    let keys = with(|p| p.stopped_keys(e));
    if keys.is_empty() {
        return;
    }
    ui.weak(t!("gpu_recovery.stopped_preview_tip"));
    if ui.button(t!("gpu_recovery.try_again")).clicked() {
        for k in &keys {
            crate::gpu::recovery::release(k);
        }
    }
}

/// An entry's preview in the info pane: its pictures (an effect's before
/// and after, captioned), a spinner while it is made.
pub fn show(ui: &mut egui::Ui, shown: &Shown) {
    match shown {
        Shown::None => {}
        Shown::Pending => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak(t!("catalog.preview_making"));
            });
        }
        Shown::Ready(textures) => {
            // Exactly the width there is, with the row's own spacing: a
            // guessed gap 2 points short made an effect's pair 2 points too
            // wide, the pane grew to hold it, the pictures grew with the
            // pane -- every frame, up to 256 each, shifting the list under
            // the pointer. Never wider than the room, so never a minimum.
            let n = textures.len().max(1) as f32;
            let spacing = ui.spacing().item_spacing.x;
            let side = ((ui.available_width() - spacing * (n - 1.0)) / n).floor().clamp(1.0, 256.0);
            ui.horizontal(|ui| {
                for (i, t) in textures.iter().enumerate() {
                    ui.vertical(|ui| {
                        ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(side, side)));
                        if textures.len() == 2 {
                            ui.weak(if i == 0 { t!("catalog.preview_before") } else { t!("catalog.preview_after") });
                        }
                    });
                }
            });
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// An effect's two pictures fit the width they are given, frame after
    /// frame (reported: the Catalog's info pane grew while an effect was
    /// pointed at, shifting the list).
    #[test]
    fn two_pictures_fit_their_pane_and_it_keeps_its_width() {
        let ctx = egui::Context::default();
        let texture = ctx.load_texture("t", egui::ColorImage::new([4, 4], vec![egui::Color32::WHITE; 16]), egui::TextureOptions::LINEAR);
        let shown = Shown::Ready(vec![texture.clone(), texture]);
        let mut widths = Vec::new();
        for _ in 0..6 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0))), ..Default::default() };
            let _ = ctx.run_ui(input, |ui| {
                let r = egui::Panel::right("pane_test").resizable(true).default_size(280.0).min_size(200.0).show_inside(ui, |ui| show(ui, &shown));
                widths.push(r.response.rect.width());
            });
        }
        assert!(widths.windows(2).all(|w| w[0] == w[1]), "the pane keeps its width: {widths:?}");
        assert!(widths[0] <= 281.0, "its default: {widths:?}");
    }

    fn entry(kind: Kind, name: &str) -> Entry {
        crate::inventory::scan(&crate::scene::palette::global_palette_library().read().unwrap().clone(), crate::inventory::Online::default())
            .into_iter()
            .find(|e| e.kind == kind && e.key == EntryKey::Registered(kind, name.to_string()))
            .unwrap_or_else(|| panic!("no {kind:?} {name}"))
    }

    /// A preview the server has is shown without rendering, an effect's
    /// "before" being the reference preset's own picture there; with one of
    /// the two missing, that one alone is rendered.
    #[test]
    fn a_preview_on_the_server_is_not_rendered() {
        use crate::ui::server_previews::ServerPreviews;
        let ctx = egui::Context::default();
        let names: Vec<String> = crate::effects::global_effect_registry().all().take(2).map(|i| i.name.clone()).collect();
        let (a, b) = (entry(Kind::Effect, &names[0]), entry(Kind::Effect, &names[1]));
        let (pa, pb) = (preview(&a, &ctx, &[]).unwrap(), preview(&b, &ctx, &[]).unwrap());
        assert_eq!(pa.sources[1], pa.key);
        assert_eq!(pa.sources[0], pb.sources[0], "one reference");
        let preset = crate::scene::presets::global_preset_library().presets().iter().any(|c| crate::storage::thumbnail_cache::ThumbnailCache::config_hash(c) == pa.sources[0]);
        assert!(preset, "a preset's own key");

        // Keys the user's cache cannot hold.
        let keyed = |mut p: Preview, key: &str| {
            p.key = key.to_string();
            p.sources[1] = key.to_string();
            p
        };
        let (pa, pb) = (keyed(pa, "test-a"), keyed(pb, "test-b"));
        let colour = |r: u8| image::RgbaImage::from_pixel(8, 8, image::Rgba([r, 0, 0, 255]));
        let mut previews = Previews { server: ServerPreviews::with_index(&[]), ..Default::default() };
        previews.server.land(&pa.sources[0], colour(1));
        previews.server.land("test-a", colour(2));
        assert!(matches!(previews.want_preview(pa, &ctx), Shown::Ready(t) if t.len() == 2));
        assert!(previews.wanted.is_empty(), "nothing to render");

        assert!(matches!(previews.want_preview(pb.clone(), &ctx), Shown::Pending));
        let rendered = std::cell::RefCell::new(Vec::new());
        let made = previews.generate_one(&ctx, |c| {
            rendered.borrow_mut().push(crate::storage::thumbnail_cache::ThumbnailCache::config_hash(c));
            Some(colour(3))
        });
        assert!(made);
        let after = crate::storage::thumbnail_cache::ThumbnailCache::config_hash(&pb.configs[1]);
        assert_eq!(*rendered.borrow(), [after], "the reference is not rendered again");
        assert!(matches!(previews.want_preview(pb, &ctx), Shown::Ready(t) if t.len() == 2));
    }

    /// How many of the Catalog's previews the server would have, by the
    /// exporter's index (`output/server-previews/index.json`): what a
    /// release that forgot `export_previews --upload` renders on the device.
    #[test]
    #[ignore = "a report; needs an export_previews run"]
    fn catalog_previews_on_the_server() {
        let text = std::fs::read_to_string("output/server-previews/index.json").expect("an export_previews run");
        let index: Vec<crate::ui::preview_export::Indexed> = serde_json::from_str(&text).unwrap();
        let there: HashSet<String> = index.into_iter().filter(|x| !x.blank).map(|x| x.source_hash).collect();
        let ctx = egui::Context::default();
        let library = crate::scene::palette::global_palette_library().read().unwrap().clone();
        let mut counts: std::collections::BTreeMap<String, (usize, Vec<String>)> = Default::default();
        for e in crate::inventory::scan(&library, crate::inventory::Online::default()) {
            if super::super::inventory::compile_pending(&e) {
                super::super::inventory::compile_requested();
            }
            let Some(p) = preview(&e, &ctx, &[]) else { continue };
            let row = counts.entry(format!("{:?}", e.kind)).or_default();
            if p.sources.iter().all(|s| there.contains(&crate::ui::server_previews::source_hash(s))) {
                row.0 += 1;
            } else {
                row.1.push(e.title.clone());
            }
        }
        for (kind, (found, missing)) in counts {
            println!("{kind}: {found} found, {} not: {:?}", missing.len(), &missing[..missing.len().min(8)]);
        }
    }

    /// A variation's preview is its image of the plane: four even
    /// quarters and the variation alone as the final transform; an
    /// effect's is the same fractal before and after; a formula's its
    /// default view; the key follows the config.
    #[test]
    fn previews_are_what_using_the_entry_shows() {
        let ctx = egui::Context::default();
        let p = preview(&entry(Kind::Variation, "swirl"), &ctx, &[]).expect("a variation's preview");
        let flame = &p.configs[0].flame;
        assert_eq!(flame.transforms.len(), 4);
        assert_eq!(flame.final_transforms[0].variations.get("swirl"), Some(&1.0));
        assert_eq!(flame.final_transforms[0].variations.len(), 1, "the variation alone");
        assert!(flame.transforms.iter().all(|t| t.final_attachments == [0]), "every quarter goes through it");
        assert!(p.configs[0].palette.stops.iter().all(|s| s.color.iter().any(|c| *c > 0.05)), "no black on the black background");

        let other = preview(&entry(Kind::Variation, "julia"), &ctx, &[]).unwrap();
        assert_ne!(p.key, other.key);
        assert_eq!(p.key, preview(&entry(Kind::Variation, "swirl"), &ctx, &[]).unwrap().key, "the same entry, the same key");

        let effect = crate::effects::global_effect_registry().all().next().map(|i| (i.name.clone(), i.category)).unwrap();
        let p = preview(&entry(Kind::Effect, &effect.0), &ctx, &[]).expect("an effect's preview");
        assert_eq!(p.configs.len(), 2, "before and after");

        let p = preview(&entry(Kind::Formula, "mandelbrot"), &ctx, &[]).expect("a formula's preview");
        assert_eq!(p.configs[0].render_mode, crate::scene::transforms::RenderMode::Escape);
        assert_eq!(p.configs[0].escape.formula, "mandelbrot");
        assert!(p.configs[0].palette.is_seamless(), "it runs through the palette many times");

        // A model at its first preset; a colouring on the preset that
        // names it.
        for m in crate::sim::MODELS {
            let Some(pre) = m.presets.first() else { continue };
            let p = preview(&entry(Kind::SimModel, m.name), &ctx, &[]);
            assert_eq!(p.is_none(), pre.steps > SIM_TOO_LONG, "{}: a preview, unless its picture takes too long", m.name);
            let Some(p) = p else { continue };
            let c = &p.configs[0];
            let cap = if WIDE_MODELS.contains(&m.name) { WIDE_STEPS } else { SIM_STEPS };
            assert_eq!(c.sim.steps, pre.steps.min(cap), "{}: its preset's steps, capped", m.name);
            assert!(!c.palette.is_seamless(), "{}: the ends of its range told apart", m.name);
            assert_eq!(c.sim.boundary, pre.boundary, "{}: its preset's boundary", m.name);
            if let Some(col) = pre.coloring {
                assert_eq!(c.sim.coloring, col, "{}: its preset's coloring", m.name);
            }
        }
        let (m, _) = super::super::sim_panel::preset_for_coloring("age").expect("a preset names age");
        let p = preview(&entry(Kind::SimColoring, "age"), &ctx, &[]).expect("a coloring's preview");
        assert_eq!((p.configs[0].sim.model.as_str(), p.configs[0].sim.coloring.as_str()), (m.name, "age"));
    }
}

#[cfg(all(test, not(target_arch = "wasm32"), feature = "terrain"))]
mod inspection {
    use super::*;

    /// Renders previews for a look, through the preview path itself, into
    /// `output/previews/`: one PNG an entry and a contact sheet.
    /// `PREVIEWS="variation:swirl;effect:vignette;formula:mandelbrot"`, or
    /// a sample of every kind when unset. `sim_preset:*` is every one of a
    /// kind; a preset is `escape_preset:mandelbrot/Seahorse Valley`.
    #[test]
    #[ignore = "inspection; needs a GPU"]
    fn render_previews_for_inspection() {
        let (device, queue) = crate::escape::terrain::gpu_tests::device().expect("gpu");
        device.on_uncaptured_error(std::sync::Arc::new(|e| println!("wgpu error: {e}")));
        let ctx = egui::Context::default();
        let library = crate::scene::palette::global_palette_library().read().unwrap().clone();
        let entries = crate::inventory::scan(&library, crate::inventory::Online::default());
        let wanted = std::env::var("PREVIEWS").unwrap_or_else(|_| {
            "variation:linear;variation:swirl;variation:julia;variation:spherical;variation:bubble;variation:waves;variation:heart;variation:polar;\
             effect:vignette;formula:mandelbrot;formula:burning_ship;coloring:smooth;sim_model:gray_scott;generator:basic_random"
                .to_string()
        });
        let kind_of = |w: &str| match w {
            "variation" => Some(Kind::Variation),
            "effect" => Some(Kind::Effect),
            "formula" => Some(Kind::Formula),
            "coloring" => Some(Kind::Coloring),
            "field" => Some(Kind::Field),
            "solid" => Some(Kind::Solid),
            "sim_model" => Some(Kind::SimModel),
            "sim_coloring" => Some(Kind::SimColoring),
            "field_coloring" => Some(Kind::FieldColoring),
            "solid_coloring" => Some(Kind::SolidColoring),
            "generator" => Some(Kind::Generator),
            "modifier" => Some(Kind::Modifier),
            "escape_preset" => Some(Kind::EscapePreset),
            "sim_preset" => Some(Kind::SimPreset),
            _ => None,
        };
        let name_of = |e: &Entry| match &e.key {
            EntryKey::Registered(_, n) => n.clone(),
            EntryKey::File { file, .. } => file.trim_end_matches(".rhai").to_string(),
            EntryKey::Recipe(_, of, n) => format!("{of}/{n}"),
            _ => String::new(),
        };
        let dir = std::path::Path::new("output/previews");
        std::fs::create_dir_all(dir).unwrap();
        let mut picked: Vec<(&str, &Entry)> = Vec::new();
        for item in wanted.split(';').filter(|s| !s.is_empty()) {
            let (k, name) = item.split_once(':').expect("kind:name");
            let kind = kind_of(k).unwrap_or_else(|| panic!("kind {k}"));
            let before = picked.len();
            // One of a name, but every one of a kind.
            let many = if name == "*" { usize::MAX } else { 1 };
            picked.extend(entries.iter().filter(|e| e.kind == kind && (name == "*" || name_of(e) == name)).take(many).map(|e| (k, e)));
            assert!(picked.len() > before, "no {item}");
        }
        let mut sheet: Vec<image::RgbaImage> = Vec::new();
        for (k, e) in picked {
            let name = name_of(e).replace(['/', ' ', ','], "_");
            let item = format!("{k}:{name}");
            if super::super::inventory::compile_pending(e) {
                super::super::inventory::compile_requested();
            }
            let Some(p) = preview(e, &ctx, &[]) else {
                println!("{item}: no preview");
                continue;
            };
            for (i, c) in p.configs.iter().enumerate() {
                let t = std::time::Instant::now();
                let img = crate::renderer::render_preview(&device, &queue, c);
                println!("{item}[{i}] in {} ms", t.elapsed().as_millis());
                img.save(dir.join(format!("{k}-{name}-{i}.png"))).unwrap();
                std::fs::write(dir.join(format!("{k}-{name}-{i}.fae")), c.to_json().unwrap_or_default()).unwrap();
                sheet.push(img);
            }
        }
        let cols = 6u32;
        let rows = (sheet.len() as u32).div_ceil(cols);
        let mut out = image::RgbaImage::from_pixel(cols * 260, rows * 260, image::Rgba([40, 40, 40, 255]));
        for (i, img) in sheet.iter().enumerate() {
            let (x, y) = ((i as u32 % cols) * 260 + 2, (i as u32 / cols) * 260 + 2);
            image::imageops::overlay(&mut out, img, x as i64, y as i64);
        }
        out.save(dir.join("sheet.png")).unwrap();
    }
}
