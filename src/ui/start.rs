//! The Start panel (`PanelType::Help`, the name saved layouts know;
//! docs/archive/projects/easier-start.md, section 6): the app's first page, and it
//! is pictures. A random flame or a random anything, four pictures of each
//! kind, and "Change it", whose buttons follow the picture on screen
//! (`visibility::changes`).
//!
//! The pictures are bundled (`assets/start/`), never rendered here: sixteen
//! presets, by name. A click loads the preset, one undo step, and the panel
//! stays open.
//!
//! What only edits the config is done here; what has to look at a picture
//! first, or moves, is asked of the app ([`StartAction`], `app::start`).

use crate::camera::gesture::{view_kind, ViewKind};
use crate::config::{ConfigManager, ConfigPath, ConfigValue, FractalConfig};
use crate::scene::palette::Palette;
use crate::scene::presets::PresetCategory;

/// Asked of the app by the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartAction {
    /// A random flame, looked at before it is shown.
    RandomFlame,
    /// A random fractal of any kind.
    RandomAnything,
    /// The flame on screen, mutated.
    Mutate,
    /// The Julia set of a place in the picture.
    JuliaFromHere,
    /// A zoom into the picture, played.
    Dive,
    /// The camera round the picture once, played.
    Turn,
}

/// A change the "Change it" row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    NewColors,
    Mutate,
    Symmetry,
    JuliaFromHere,
    Dive,
    Turn,
    Relight,
    NewSeed,
}

impl Change {
    fn label_key(self) -> &'static str {
        match self {
            Change::NewColors => "start.new_colors",
            Change::Mutate => "start.mutate",
            Change::Symmetry => "start.symmetry",
            Change::JuliaFromHere => "start.julia_from_here",
            Change::Dive => "start.dive",
            Change::Turn => "start.turn",
            Change::Relight => "start.relight",
            Change::NewSeed => "start.new_seed",
        }
    }

    /// What it does, and the panel that has the control it moved.
    fn tip_key(self) -> &'static str {
        match self {
            Change::NewColors => "start.new_colors_tip",
            Change::Mutate => "start.mutate_tip",
            Change::Symmetry => "start.symmetry_tip",
            Change::JuliaFromHere => "start.julia_from_here_tip",
            Change::Dive => "start.dive_tip",
            Change::Turn => "start.turn_tip",
            Change::Relight => "start.relight_tip",
            Change::NewSeed => "start.new_seed_tip",
        }
    }
}

// ---------------------------------------------------------------- pictures

/// A row of pictures: its heading, the Catalog's category More opens, the
/// presets shown.
struct Row {
    label_key: &'static str,
    more: PresetCategory,
    presets: [&'static str; 4],
}

const ROWS: [Row; 4] = [
    Row { label_key: "start.flames", more: PresetCategory::Flame2d, presets: ["Grand Julian", "Julian Disc", "Flower", "Bubbles (3D)"] },
    Row { label_key: "start.escape", more: PresetCategory::EscapeTime, presets: ["Mandelbrot", "Burning Ship", "Julia Spirals", "Mandelbrot Island"] },
    Row { label_key: "start.solids", more: PresetCategory::Solid, presets: ["Mandelbulb", "Mandelbox", "KIFS Menger", "Lacquered Julia"] },
    Row {
        label_key: "start.simulations",
        more: PresetCategory::Simulation,
        presets: ["Gray-Scott Coral", "Snow Crystal", "Physarum Network", "Diffusion-Limited Aggregation"],
    },
];

/// The sixteen pictures, four rows of four, [`PICTURE`] pixels each: made
/// from the presets by `write_the_start_pictures`.
const SHEET: &[u8] = include_bytes!("../../assets/start/pictures.jpg");

/// The sheet's texture, uploaded the first time the panel is drawn, and
/// after the GPU was rebuilt.
fn sheet(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("start_pictures", crate::gpu::device::rebuilds()));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let made = image::load_from_memory(SHEET).map_err(|e| log::error!("the start pictures did not read: {e}")).ok().map(|i| {
        let i = i.to_rgba8();
        let pixels = egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw());
        ctx.load_texture("start_pictures", pixels, egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, made.clone()));
    made
}

/// A picture, `side` points square: whether it was clicked.
fn picture(ui: &mut egui::Ui, row: usize, col: usize, side: f32) -> bool {
    let name = ROWS[row].presets[col];
    let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
    let response = response.on_hover_text(name).on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    if ui.is_rect_visible(rect) {
        if let Some(t) = sheet(ui.ctx()) {
            // Half a texel in, so a neighbour never shows at the edge.
            let (c, r, e) = (col as f32 / 4.0, row as f32 / 4.0, 0.5 / (4 * PICTURE) as f32);
            let uv = egui::Rect::from_min_max(egui::pos2(c + e, r + e), egui::pos2(c + 0.25 - e, r + 0.25 - e));
            egui::Image::new((t.id(), rect.size())).uv(uv).corner_radius(3.0).paint_at(ui, rect);
        }
        if response.hovered() || response.has_focus() {
            ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(2.0, ui.visuals().selection.stroke.color), egui::StrokeKind::Inside);
        }
    }
    response.clicked()
}

/// A picture's pixels a side in the sheet: twice what it is shown at.
const PICTURE: u32 = 192;
/// The least a picture is shown at: a finger's width, or four in a row
/// become two rows of two.
const LEAST: f32 = 64.0;
/// The least beside its row's heading; smaller, the headings go above.
const BESIDE: f32 = 76.0;
const MOST: f32 = 104.0;

// ------------------------------------------------------------------- panel

/// What the panel asked for this frame.
#[derive(Default)]
pub struct StartResponse {
    pub action: Option<StartAction>,
    /// A preset to load.
    pub load: Option<FractalConfig>,
    pub open_random_generator: bool,
    pub open_shortcuts: bool,
    /// A simulation was given a new seed: start its run over.
    pub reseed: bool,
}

thread_local! {
    /// What the app is looking for, to say so: `(done, wanted)` pictures.
    static SEARCHING: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
}

/// The app's search for a random picture, for the panels that start one.
pub fn set_searching(state: Option<(usize, usize)>) {
    SEARCHING.set(state);
}

/// Whether a random picture is being looked for.
pub fn searching() -> Option<(usize, usize)> {
    SEARCHING.get()
}

pub fn render(ui: &mut egui::Ui, config_manager: &mut ConfigManager, palettes: &[Palette]) -> StartResponse {
    let mut out = StartResponse::default();
    let busy = searching().is_some();
    egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
        ui.add_enabled_ui(!busy, |ui| {
            let gap = ui.spacing().item_spacing.x;
            let width = ((ui.available_width() - gap) / 2.0).max(60.0);
            ui.horizontal(|ui| {
                for (key, action) in [("start.random_flame", StartAction::RandomFlame), ("start.random_anything", StartAction::RandomAnything)] {
                    if ui.add_sized([width, 30.0], egui::Button::new(t!(key)).wrap()).clicked() {
                        out.action = Some(action);
                    }
                }
            });
        });
        ui.add_space(6.0);

        rows(ui, &mut out);

        ui.add_space(2.0);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(t!("start.change_it"));
            let config = config_manager.active_config().clone();
            for change in super::visibility::changes(&config) {
                let button = ui.add_enabled(!busy, egui::Button::new(t!(change.label_key())));
                if button.on_hover_text(t!(change.tip_key())).clicked() {
                    perform(*change, config_manager, palettes, &mut out);
                }
            }
            if busy {
                ui.spinner();
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            out.open_random_generator = ui.link(t!("panels.random_generator")).clicked();
            out.open_shortcuts = ui.link(t!("panels.keyboard_shortcuts")).clicked();
            if ui.link(t!("start.guides")).clicked() {
                let _ = webbrowser::open("https://github.com/calibas/fractal-art-editor/tree/main/docs/tutorials/README.md");
            }
        });
        let mut show = config_manager.system_settings().show_help_on_startup;
        if ui.checkbox(&mut show, t!("start.show_at_start")).changed() {
            let _ = config_manager.update_system_setting(ConfigPath::SystemShowHelpOnStartup, show.into());
        }
    });
    out
}

fn rows(ui: &mut egui::Ui, out: &mut StartResponse) {
    let gap = 4.0;
    let total = ui.available_width();
    // The headings beside the pictures where there is room for both, above
    // them where there is not (a phone).
    let beside = 92.0;
    let wide = total >= beside + 4.0 * (BESIDE + gap);
    let room = if wide { total - beside } else { total };
    let across = if (room - 3.0 * gap) / 4.0 >= LEAST { 4 } else { 2 };
    let side = ((room - (across - 1) as f32 * gap) / across as f32 - 1.0).clamp(40.0, if across == 4 { MOST } else { 180.0 });
    let heading = |ui: &mut egui::Ui, row: &Row| {
        ui.strong(t!(row.label_key));
        if ui.link(t!("start.more")).clicked() {
            super::inventory::request_open_category(crate::inventory::Family::Fractals, row.more.index() as u32);
        }
    };
    for (r, row) in ROWS.iter().enumerate() {
        let mut pictures = |ui: &mut egui::Ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            ui.vertical(|ui| {
                for from in (0..4).step_by(across) {
                    ui.horizontal(|ui| {
                        for col in from..from + across {
                            if picture(ui, r, col, side) {
                                out.load = crate::inventory::preset(row.presets[col]);
                            }
                        }
                    });
                }
            });
        };
        if wide {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(beside - ui.spacing().item_spacing.x, side), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.set_min_width(beside - ui.spacing().item_spacing.x);
                    heading(ui, row);
                });
                pictures(ui);
            });
        } else {
            ui.horizontal(|ui| heading(ui, row));
            pictures(ui);
        }
    }
}

// ----------------------------------------------------------------- changes

/// Do one of the row's changes, or ask the app for it.
fn perform(change: Change, cm: &mut ConfigManager, palettes: &[Palette], out: &mut StartResponse) {
    match change {
        Change::NewColors => new_colors(cm, palettes, rand::random()),
        Change::Symmetry => symmetry(cm, rand::random()),
        Change::Relight => relight(cm, rand::random()),
        Change::NewSeed => {
            super::sim_panel::pick_seed(cm, rand::random());
            out.reseed = true;
        }
        Change::Mutate => out.action = Some(StartAction::Mutate),
        Change::JuliaFromHere => out.action = Some(StartAction::JuliaFromHere),
        Change::Dive => out.action = Some(StartAction::Dive),
        Change::Turn => out.action = Some(StartAction::Turn),
    }
}

/// Whether a palette suits the kind of picture: escape-time runs through it
/// again and again, so its ends have to meet; a simulation's value from 0
/// to 1 needs them apart; a solid on black needs no black in it, or parts
/// of it are holes.
pub fn suits(palette: &Palette, category: PresetCategory) -> bool {
    let light = |t: f32| {
        let c = palette.sample_color(t);
        0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
    };
    let samples: Vec<f32> = (0..=16).map(|i| light(i as f32 / 16.0)).collect();
    let (least, most) = samples.iter().fold((1.0f32, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    let mean = samples.iter().sum::<f32>() / samples.len() as f32;
    match category {
        PresetCategory::Flame2d | PresetCategory::Flame3d => mean > 0.12,
        PresetCategory::EscapeTime => palette.is_seamless() && most - least > 0.25,
        PresetCategory::Solid => least > 0.03 && mean > 0.15 && most - least > 0.25,
        PresetCategory::Simulation => !palette.is_seamless() && most - least > 0.4,
    }
}

/// One of `palettes` that suits the picture and is not its own, by `pick`.
pub fn another_palette<'a>(palettes: &'a [Palette], config: &FractalConfig, pick: u64) -> Option<&'a Palette> {
    let category = PresetCategory::of(config);
    let other = |p: &&Palette| p.stops != config.palette.stops;
    let mut from: Vec<&Palette> = palettes.iter().filter(other).filter(|p| suits(p, category)).collect();
    if from.is_empty() {
        from = palettes.iter().filter(other).collect();
    }
    (!from.is_empty()).then(|| from[(pick % from.len() as u64) as usize])
}

fn new_colors(cm: &mut ConfigManager, palettes: &[Palette], pick: u64) {
    if let Some(p) = another_palette(palettes, cm.active_config(), pick) {
        // The config's own copy, as the Catalog's is.
        let copy = Palette { built_in: false, ..p.clone() };
        if let Err(e) = cm.update_batch(vec![(ConfigPath::Palette, copy.into())], "history.action.start_colors".to_string()) {
            log::error!("new colors: {e}");
        }
    }
}

/// The flame turned about the middle of the picture, 2 to 8 times: another
/// count each press.
fn symmetry(cm: &mut ConfigManager, pick: u64) {
    use crate::scene::transforms::PostSymmetryType;
    let config = cm.active_config();
    let now = &config.flame.post_symmetry;
    let had = if now.ty == PostSymmetryType::Point { now.order } else { 0 };
    let orders: Vec<u32> = (2..=8).filter(|o| *o != had).collect();
    let order = orders[(pick % orders.len() as u64) as usize];
    let changes = vec![
        (ConfigPath::PostSymmetryType, ConfigValue::from(PostSymmetryType::Point as i32)),
        (ConfigPath::PostSymmetryOrder, (order as i32).into()),
        (ConfigPath::PostSymmetryCenterX, (config.pan_x as f32).into()),
        (ConfigPath::PostSymmetryCenterY, (config.pan_y as f32).into()),
    ];
    if let Err(e) = cm.update_batch(changes, "history.action.start_symmetry".to_string()) {
        log::error!("symmetry: {e}");
    }
}

/// The lightings Relight goes through: the key light's direction (degrees)
/// and colour, and the second's.
const LIGHTINGS: [[(f32, f32, f32, [f32; 3]); 2]; 6] = [
    // Low sun and blue sky.
    [(-60.0, 18.0, 1.3, [1.0, 0.72, 0.42]), (110.0, 35.0, 0.45, [0.45, 0.62, 1.0])],
    // Studio: a soft white from above, a little from the other side.
    [(35.0, 50.0, 1.1, [1.0, 0.97, 0.92]), (-70.0, 10.0, 0.35, [0.8, 0.88, 1.0])],
    // Magenta and cyan.
    [(65.0, 25.0, 1.1, [1.0, 0.35, 0.75]), (-65.0, 20.0, 1.0, [0.25, 0.85, 1.0])],
    // Moonlight.
    [(-35.0, 60.0, 1.0, [0.6, 0.75, 1.0]), (140.0, 15.0, 0.3, [1.0, 0.8, 0.6])],
    // Fire below.
    [(20.0, -30.0, 1.2, [1.0, 0.5, 0.2]), (-120.0, 55.0, 0.5, [0.55, 0.5, 1.0])],
    // Raking, from the side.
    [(85.0, 12.0, 1.4, [1.0, 0.93, 0.8]), (-95.0, 40.0, 0.2, [0.6, 0.8, 1.0])],
];

fn relight(cm: &mut ConfigManager, pick: u64) {
    let config = cm.active_config().clone();
    let now = config.solid_shading.lights[0];
    let others: Vec<_> = LIGHTINGS.iter().filter(|l| (l[0].0, l[0].1) != (now.azimuth, now.elevation)).collect();
    let chosen = others[(pick % others.len() as u64) as usize];
    let mut changes = Vec::new();
    for index in 0..config.solid_shading.lights.len() {
        let light = chosen.get(index);
        changes.push((ConfigPath::SolidLightEnabled { index }, light.is_some().into()));
        let Some((azimuth, elevation, intensity, color)) = light else { continue };
        // A terrain's sun stays above the ground.
        let elevation = if matches!(view_kind(&config), ViewKind::EscapeTerrain | ViewKind::SimTerrain) { elevation.abs().max(15.0) } else { *elevation };
        for (param, value) in
            [("kind", 0.0), ("azimuth", *azimuth), ("elevation", elevation), ("intensity", *intensity), ("color_r", color[0]), ("color_g", color[1]), ("color_b", color[2])]
        {
            changes.push((ConfigPath::SolidLightParam { index, param: param.to_string() }, value.into()));
        }
    }
    super::lighting_panel::set_rig(cm, changes, "history.action.start_relight");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(name: &str) -> ConfigManager {
        ConfigManager::new(crate::inventory::preset(name).unwrap_or_else(|| panic!("no preset {name}")))
    }

    /// The presets shown, as the sheet was made from them.
    fn hashes() -> String {
        let of = |n: &&str| crate::storage::thumbnail_cache::ThumbnailCache::config_hash(&crate::inventory::preset(n).unwrap_or_else(|| panic!("no preset {n}")));
        ROWS.iter().map(|r| r.presets.iter().map(of).collect::<Vec<_>>().join(" ") + "\n").collect()
    }

    /// The sheet shows the presets as they are now, and each is of its row.
    /// One edited or replaced: `cargo test --release --lib -- --ignored
    /// write_the_start_pictures` (a GPU, half a minute), and look at
    /// `assets/start/pictures.jpg`.
    #[test]
    fn the_start_pictures_are_current() {
        for row in &ROWS {
            for name in row.presets {
                let c = crate::inventory::preset(name).unwrap_or_else(|| panic!("no preset {name}"));
                let of = PresetCategory::of(&c);
                assert!(of == row.more || (row.more == PresetCategory::Flame2d && of == PresetCategory::Flame3d), "{name} is {of:?}");
            }
        }
        let made = std::fs::read_to_string("assets/start/pictures.txt").expect("reads").replace('\r', "");
        assert!(made == hashes(), "a preset changed since the start pictures were made: make them again (see this test)");
        let i = image::load_from_memory(SHEET).expect("reads");
        assert_eq!((i.width(), i.height()), (4 * PICTURE, 4 * PICTURE));
    }

    #[cfg(feature = "terrain")]
    #[test]
    #[ignore = "writes assets/start/pictures.jpg; needs a GPU"]
    fn write_the_start_pictures() {
        let (device, queue) = crate::escape::terrain::gpu_tests::device().expect("gpu");
        let mut sheet = image::RgbImage::new(4 * PICTURE, 4 * PICTURE);
        for (r, row) in ROWS.iter().enumerate() {
            for (c, name) in row.presets.iter().enumerate() {
                let config = crate::inventory::preset(name).expect("a preset");
                let big = pollster::block_on(crate::renderer::render_preview_at_async(&device, &queue, &config, 2 * PICTURE));
                let small = image::imageops::resize(&big, PICTURE, PICTURE, image::imageops::FilterType::Triangle);
                let small = image::DynamicImage::ImageRgba8(small).to_rgb8();
                image::imageops::replace(&mut sheet, &small, (c as u32 * PICTURE) as i64, (r as u32 * PICTURE) as i64);
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82).encode_image(&sheet).unwrap();
        std::fs::write("assets/start/pictures.jpg", out.into_inner()).unwrap();
        std::fs::write("assets/start/pictures.txt", hashes()).unwrap();
    }

    /// Every kind of picture has shipped palettes that suit it, and New
    /// Colors gives one of them, never the one it has.
    #[test]
    fn new_colors_suit_the_picture() {
        let library = crate::scene::palette::PaletteLibrary::new();
        for name in ["Grand Julian", "Mandelbrot", "Mandelbulb", "Gray-Scott Coral"] {
            let mut cm = preset(name);
            let category = PresetCategory::of(cm.active_config());
            let n = library.iter().filter(|p| suits(p, category)).count();
            assert!(n >= 20, "{n} palettes for {category:?}");
            for pick in 0..5 {
                let (before, steps) = (cm.active_config().palette.stops.clone(), cm.history_len());
                new_colors(&mut cm, library.palettes(), pick);
                assert_eq!(cm.history_len(), steps + 1);
                let after = &cm.active_config().palette;
                assert!(after.stops != before && suits(after, category), "{name}: {}", after.name);
            }
        }
        // Only the starter pack there (a browser before its packs come):
        // another palette all the same.
        let starter = crate::resources::palettes::load_builtin_pack().unwrap().palettes;
        for name in ["Grand Julian", "Mandelbrot", "Mandelbulb", "Gray-Scott Coral"] {
            let cm = preset(name);
            let c = cm.active_config();
            assert!(another_palette(&starter, c, 3).is_some_and(|p| p.stops != c.palette.stops), "{name}");
        }
    }

    /// Symmetry and Relight: each press one undo step, and a different one
    /// from the last.
    #[test]
    fn each_press_changes_the_picture_in_one_step() {
        let mut cm = preset("Grand Julian");
        let mut last = 0;
        for pick in 0..6 {
            let steps = cm.history_len();
            symmetry(&mut cm, pick);
            assert_eq!(cm.history_len(), steps + 1);
            let s = &cm.active_config().flame.post_symmetry;
            assert_eq!(s.ty, crate::scene::transforms::PostSymmetryType::Point);
            assert_ne!(s.order, last);
            last = s.order;
        }
        let mut cm = preset("Mandelbulb");
        let mut last = [0.0; 2];
        for pick in 0..8 {
            let steps = cm.history_len();
            relight(&mut cm, pick);
            assert_eq!(cm.history_len(), steps + 1);
            let s = &cm.active_config().solid_shading;
            assert!(!s.rig_untouched() && s.shading_strength > 0.0, "the lights are lit");
            assert!(s.lights[0].lights() && s.lights[1].lights() && !s.lights[2].enabled);
            let now = [s.lights[0].azimuth, s.lights[0].elevation];
            assert_ne!(now, last);
            last = now;
        }
        cm.undo().unwrap();
    }

    /// The panel draws at a desktop's width and a phone's, with every
    /// picture on it, and one clicked loads its preset.
    #[test]
    fn a_picture_clicked_loads_its_preset() {
        for width in [440.0, 360.0, 200.0] {
            let ctx = egui::Context::default();
            let mut cm = preset("Mandelbrot");
            let input = |events: Vec<egui::Event>| egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 1400.0))),
                events,
                ..Default::default()
            };
            let mut at = Vec::new();
            for _ in 0..2 {
                at.clear();
                let out = ctx.run_ui(input(vec![]), |ui| {
                    render(ui, &mut cm, &[]);
                });
                // Each picture is a mesh or a textured rectangle.
                fn walk(s: &egui::Shape, at: &mut Vec<egui::Rect>) {
                    match s {
                        egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, at)),
                        egui::Shape::Rect(r) if r.brush.is_some() => at.push(r.rect),
                        _ => {}
                    }
                }
                out.shapes.iter().for_each(|s| walk(&s.shape, &mut at));
            }
            assert_eq!(at.len(), 16, "{width}");
            assert!(at.iter().all(|r| r.right() <= width && r.width() >= 40.0), "{width}: {at:?}");
            // The first of the last row.
            let p = at[12].center();
            let button = |pressed| egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut loaded = None;
            for events in [vec![egui::Event::PointerMoved(p)], vec![button(true)], vec![button(false)]] {
                let _ = ctx.run_ui(input(events), |ui| {
                    if let Some(c) = render(ui, &mut cm, &[]).load {
                        loaded = Some(c.flame.name);
                    }
                });
            }
            assert_eq!(loaded.as_deref(), Some(ROWS[3].presets[0]), "{width}");
        }
    }
}
