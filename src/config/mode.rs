//! Entering a render mode: what a mode change, or a choice that takes
//! the config into another engine, does to the config -- one undo step
//! through [`ConfigManager::choose`].
//!
//! **Each engine owns its settings.** The palette, the tone map, the
//! background, the effects and the lighting rig work differently for a
//! flame, an escape-time picture and a simulation, so nothing of them is
//! carried from one engine to another (the user, 2026-11-04: "There's
//! really no reason coloring/tonemapping/lighting or any other settings
//! should be copied between modes."). The config's own fields hold the
//! shown engine's; the others wait in `FractalConfig::engine_settings`,
//! in the config's own JSON. Leaving an engine puts its settings there;
//! entering one takes its own back -- or, the first time, its defaults,
//! never a copy. 2D and 3D flames are one engine and share them.
//!
//! The stash is config state like any other, so the old objections to
//! restoring on the way out do not hold: undo and redo move it with the
//! mode (the switch is one whole-config step). It lasts the session: a
//! save holds only what the picture uses ([`lean`]) -- not the stash, not
//! the other engines' blocks, not a flame nothing draws -- so a loaded
//! fractal is the engine it shows, and another entered starts from its
//! defaults. What the
//! flame alone reads (its camera, its iteration settings) is the flame's
//! already; the picture's frame (`image_size`) and `deterministic_rng`
//! stay shared. Every field of `FractalConfig` is in one of these
//! classes (`every_config_field_is_classified`).
//!
//! The rules live here, in the config, rather than in the UI, so every
//! surface that switches a mode applies them alike. The four modes
//! (`RenderMode::ALL`) are peers, and this is the one place that moves
//! between them (the `nothing_outside_this_module_writes_the_render_mode`
//! scan holds it). What a mode means for the UI -- the panel it brings
//! forward, the engines kept resident, its labels -- is `ui::render_mode`.

use crate::config::delta::{ConfigPath, ConfigValue, UpdateType};
use crate::config::manager::{ConfigError, ConfigManager, EditingTarget};
use crate::config::FractalConfig;
use crate::scene::transforms::RenderMode;

/// Whether a config draws a lit 3D surface of the escape or the
/// simulation engine: a solid formula, or a terrain. A 3D flame is not
/// one -- its look is the flame's own.
pub fn surface_3d(config: &FractalConfig) -> bool {
    match config.render_mode {
        RenderMode::Escape => crate::escape::ifs::formula_is_solid(&config.escape.formula) || config.escape.terrain_active(),
        RenderMode::Simulation => cfg!(feature = "terrain") && config.sim.terrain_active(),
        _ => false,
    }
}

/// The 3D look (docs/archive/projects/3d-look-and-tools.md, P2), for a config
/// that `after` enters a lit 3D view `before` did not draw: the tone map
/// Linear at exposure 2 and gamma 1 -- the escape image is linear light
/// and the tone map encodes sRGB itself, so gamma 1 is the one correct
/// encode -- saturation 1 and no hue shift, none of which a flame's values
/// suit; and, when the lighting rig is untouched (a flame's default, no
/// lighting at all), the rig taken over ([`rig_taken_over`]). Nothing
/// when it enters no such view, or was in one already.
pub fn look_3d(before: &FractalConfig, after: &FractalConfig) -> Vec<(ConfigPath, ConfigValue)> {
    if surface_3d(before) || !surface_3d(after) {
        return Vec::new();
    }
    look_3d_changes(after)
}

/// The 3D look's changes for `after`, whatever it came from.
fn look_3d_changes(after: &FractalConfig) -> Vec<(ConfigPath, ConfigValue)> {
    use crate::config::defaults::{DEFAULT_HUE_SHIFT, DEFAULT_SATURATION, ESCAPE_EXPOSURE, ESCAPE_GAMMA};
    let mut changes = vec![
        (ConfigPath::TonemapMode, crate::scene::tonemap::ToneMapMode::Linear.into()),
        (ConfigPath::Exposure, ESCAPE_EXPOSURE.into()),
        (ConfigPath::Gamma, ESCAPE_GAMMA.into()),
        (ConfigPath::Saturation, DEFAULT_SATURATION.into()),
        (ConfigPath::HueShift, DEFAULT_HUE_SHIFT.into()),
    ];
    if after.solid_shading.rig_untouched() {
        changes.extend(rig_taken_over(after));
    }
    // A new solid's lights are the fractal's, whatever an older file left.
    if after.solid_shading.lights_follow_camera {
        changes.push((ConfigPath::SolidLightsFollowCamera, false.into()));
    }
    changes
}

/// Whether the picture is a 3D simulation's block, whose sun stands by its
/// home camera's shoulder.
#[cfg(feature = "terrain")]
fn after_is_volume(config: &FractalConfig) -> bool {
    config.render_mode == RenderMode::Simulation && config.sim.block_grid().is_some()
}

/// What an untouched lighting rig becomes when a lit 3D view takes it
/// over -- on entry (the 3D look) and at the Lighting panel's
/// first change of it: full strength and no ambient (3d-look-and-tools
/// P2), the rest as stored, and light 0 where the untouched rig's key
/// light was, so taking the rig over does not swing it: on a terrain the
/// sun (`DEFAULT_SUN`; light 0 ships at mode D's camera key light), on a
/// solid whose lights are the fractal's the world's key
/// (`ifs::default_world_key`).
pub fn rig_taken_over(config: &FractalConfig) -> Vec<(ConfigPath, ConfigValue)> {
    let mut changes = vec![(ConfigPath::ShadingStrength, 1.0f32.into()), (ConfigPath::SolidAmbient, 0.0f32.into())];
    let light = |param: &str| ConfigPath::SolidLightParam { index: 0, param: param.to_string() };
    if crate::camera::gesture::view_kind(config) == crate::camera::gesture::ViewKind::Solid && !config.solid_shading.lights_follow_camera {
        let (azimuth, elevation) = crate::escape::ifs::default_world_key();
        changes.push((light("azimuth"), azimuth.into()));
        changes.push((light("elevation"), elevation.into()));
    }
    #[cfg(feature = "terrain")]
    {
        use crate::camera::gesture::{view_kind, ViewKind};
        if matches!(view_kind(config), ViewKind::EscapeTerrain | ViewKind::SimTerrain) {
            let (azimuth, elevation) = if after_is_volume(config) { crate::config::sim::VOLUME_SUN } else { crate::escape::terrain::DEFAULT_SUN };
            changes.push((light("azimuth"), azimuth.into()));
            changes.push((light("elevation"), elevation.into()));
        }
    }
    changes
}

/// A solid's lights fixed in the fractal's space where they are now (the
/// View panel's Fly Mode section, for a solid saved while lights turned
/// with the camera): each directional light's angles turned from the
/// camera's space into the fractal's at this camera, and
/// `lights_follow_camera` off -- the picture as it stands, and from then on
/// the lights stay put as the camera moves. An untouched rig is taken
/// over first: its key light is light 0 as it ships.
pub fn lights_to_world(config: &FractalConfig) -> Vec<(ConfigPath, ConfigValue)> {
    let mut changes = Vec::new();
    if config.solid_shading.rig_untouched() {
        changes.extend(rig_taken_over(config));
    }
    for (index, l) in config.solid_shading.lights.iter().enumerate() {
        if l.kind != crate::config::LightKind::Directional {
            continue;
        }
        let (azimuth, elevation) = crate::escape::ifs::camera_light_to_world(&config.escape, l.azimuth, l.elevation);
        changes.push((ConfigPath::SolidLightParam { index, param: "azimuth".to_string() }, azimuth.into()));
        changes.push((ConfigPath::SolidLightParam { index, param: "elevation".to_string() }, elevation.into()));
    }
    changes.push((ConfigPath::SolidLightsFollowCamera, false.into()));
    changes
}

// ---------------------------------------------------------------- engines

/// The three engines. 2D and 3D flames are one: the same chaos game,
/// one palette and tone map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Flame,
    Escape,
    Simulation,
}

impl Engine {
    pub fn of(mode: RenderMode) -> Self {
        match mode {
            RenderMode::TwoD | RenderMode::ThreeD => Engine::Flame,
            RenderMode::Escape => Engine::Escape,
            RenderMode::Simulation => Engine::Simulation,
        }
    }

    /// Its key in `FractalConfig::engine_settings`.
    pub fn key(self) -> &'static str {
        match self {
            Engine::Flame => "flame",
            Engine::Escape => "escape",
            Engine::Simulation => "simulation",
        }
    }
}

/// The two sides of the escape engine, which the interface offers as two
/// things to make: Escape-Time, a flat picture from a formula or a field
/// (its terrain included), and 3D Solid. One render mode and one engine
/// (`RenderMode::Escape`); the formula tells them apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EscapeSide {
    Flat,
    Solid,
}

impl EscapeSide {
    pub fn of(escape: &crate::config::escape::EscapeConfig) -> Self {
        if crate::escape::ifs::formula_is_solid(&escape.formula) { EscapeSide::Solid } else { EscapeSide::Flat }
    }

    /// Its key in `FractalConfig::engine_settings`, where the side not
    /// shown waits: its escape block (`"escape"`) beside its engine-owned
    /// settings.
    pub fn key(self) -> &'static str {
        match self {
            EscapeSide::Flat => "escape_flat",
            EscapeSide::Solid => "escape_solid",
        }
    }
}

/// The preset 3D Solid starts from, the first time.
const FIRST_SOLID: &str = "Mandelbulb";

/// The escape side `config` holds, put in the stash with the settings
/// `owned` it wore.
fn stash_side(config: &mut FractalConfig, escape: &crate::config::escape::EscapeConfig, mut owned: serde_json::Map<String, serde_json::Value>) {
    let Ok(mut block) = serde_json::to_value(escape) else { return };
    crate::config::precision::normalize_f32_numbers(&mut block);
    owned.insert("escape".into(), block);
    config.engine_settings.insert(EscapeSide::of(escape).key().to_string(), owned);
}

/// `config`'s escape engine turned to `side`: its block and engine-owned
/// settings as they were left, else -- the first time -- the bundled
/// Mandelbulb for a solid, the engine's defaults for a flat picture. The
/// side left waits in the stash.
fn turn_escape(config: &mut FractalConfig, side: EscapeSide) {
    let showing = config.render_mode == RenderMode::Escape;
    // What the side left wore: the config's own while it is shown, the
    // engine's stash otherwise. Neither: the engine was never entered, and
    // its block is nobody's work.
    let worn = if showing { Some(owned_json(config)) } else { config.engine_settings.get(Engine::Escape.key()).cloned() };
    if let Some(worn) = worn {
        let left = config.escape.clone();
        stash_side(config, &left, worn);
    }
    let mut to = config.clone();
    let kept = config.engine_settings.remove(side.key()).and_then(|mut own| {
        let block = serde_json::from_value(own.remove("escape")?).ok()?;
        restore_owned(&mut to, &own).then_some(block)
    });
    to.escape = kept.unwrap_or_else(|| {
        first_entry(&mut to, Engine::Escape);
        // By the side turned to: `to` holds the other's block still.
        to.palette = side_palette(side);
        let solid = || crate::resources::presets::load_embedded_presets().ok()?.into_iter().find(|p| p.flame.name == FIRST_SOLID);
        match side {
            EscapeSide::Flat => Default::default(),
            EscapeSide::Solid => match solid() {
                Some(p) => {
                    copy_owned(&p, &mut to, None);
                    p.escape
                }
                None => crate::config::escape::EscapeConfig { formula: "mandelbulb_solid".into(), ..Default::default() },
            },
        }
    });
    config.escape = to.escape.clone();
    if showing {
        copy_owned(&to, config, None);
    } else {
        config.engine_settings.insert(Engine::Escape.key().to_string(), owned_json(&to));
    }
}

/// A class of `FractalConfig` fields, listed once: their names, and a
/// copy between two configs (all of them, or one by name).
macro_rules! field_class {
    ($(#[$doc:meta])* $list:ident, $copy:ident: $($field:ident),* $(,)?) => {
        $(#[$doc])*
        pub const $list: &[&str] = &[$(stringify!($field)),*];

        fn $copy(from: &FractalConfig, to: &mut FractalConfig, only: Option<&str>) {
            $(if only.is_none_or(|name| name == stringify!($field)) {
                to.$field = from.$field.clone();
            })*
        }
    };
}

field_class!(
    /// The settings each engine keeps its own of: the palette and its
    /// settings, the background, the tone map, the effects (and the Rhai
    /// effects they carry), the lighting rig.
    ENGINE_OWNED, copy_owned:
    palette, palette_rotation, palette_size, palette_squeeze, palette_squeeze_mode,
    palette_squeeze_falloff, palette_log_strength, palette_reverse, background_color,
    tonemap_mode, highlight_mode, tonemap_curve, use_curve, exposure, gamma, gamma_threshold,
    brightness, vibrancy, white_level, saturation, hue_shift, alpha_blend_low, alpha_blend_high,
    levels_enabled, levels_low, levels_high, levels_gamma, auto_exposure,
    density_effects, color_effects, custom_effects, solid_shading,
);

field_class!(
    /// What the flame alone reads -- its camera, projection, depth,
    /// filter, iteration, colour-mode and Focused Rendering settings. The
    /// flame's already, so a switch leaves them where they are; a flame
    /// seeded into an empty config brings its own ([`seed_flame`]).
    FLAME_ONLY, copy_flame_only:
    preserve_z, reset_orbits, zoom, pan_x, pan_y, rotation, camera_rotation_x,
    camera_rotation_y, camera_bank, camera_x, camera_y, camera_z, perspective_strength,
    dof_focus_distance, dof_blur_strength, fog_strength, fog_start, depth_density_compensation,
    far_density_fade, far_density_fade_start, solid_strength, surface_thickness, surface_density,
    flame_tier, flame_path, filter_radius,
    filter_blur_edges, density_scale, speed_factor, max_iterations, blend_factor,
    use_dynamic_blend, color_mode, path_map_style, path_map_level, importance,
    cylinder_targeting, cylinder_always, cylinder_planner, cylinder_completeness, cylinder_trim,
    cylinder_trim_levels, word_removals,
);

/// What every engine shares: the picture's frame and its reproducibility.
pub const SHARED: &[&str] = &["image_size", "deterministic_rng"];

/// The engines' own blocks, the mode, the stash, and the curated items
/// the config's sources name (`curated::refs`: every engine's sources).
pub const STRUCTURE: &[&str] = &["flame", "render_mode", "escape", "sim", "engine_settings", "unread", "curated"];

/// Whether a JSON pointer into a config is inside an engine-owned field.
fn owned_pointer(pointer: &str) -> bool {
    pointer.split('/').nth(1).is_some_and(|k| ENGINE_OWNED.contains(&k))
}

/// A config's engine-owned settings, as its JSON (a field at its default
/// is absent, as in a file), with what this build could not read of them
/// (`FractalConfig::unread`) put back, so it travels with the stash.
fn owned_json(config: &FractalConfig) -> serde_json::Map<String, serde_json::Value> {
    let Ok(mut value) = serde_json::to_value(config) else {
        return serde_json::Map::new();
    };
    crate::config::precision::normalize_f32_numbers(&mut value);
    let unread = crate::config::unread::Unread {
        entries: config.unread.entries.iter().filter(|e| owned_pointer(&e.pointer)).cloned().collect(),
        ..Default::default()
    };
    unread.restore(&mut value);
    match value {
        serde_json::Value::Object(o) => o.into_iter().filter(|(k, _)| ENGINE_OWNED.contains(&k.as_str())).collect(),
        _ => serde_json::Map::new(),
    }
}

/// `config`'s engine-owned settings set from `owned` (as [`owned_json`]
/// wrote them), read through `FractalConfig`'s own serde, so an absent
/// field takes the default a file's would. Read leniently: a value this
/// build cannot read is set aside (its field defaulted) into
/// `config.unread`, to be written back, rather than losing the engine's
/// every setting. False only if they do not read at all.
fn restore_owned(config: &mut FractalConfig, owned: &serde_json::Map<String, serde_json::Value>) -> bool {
    let Ok(serde_json::Value::Object(mut carrier)) = serde_json::to_value(FractalConfig::default()) else {
        return false;
    };
    for k in ENGINE_OWNED {
        carrier.remove(*k);
    }
    carrier.extend(owned.iter().map(|(k, v)| (k.clone(), v.clone())));
    let mut aside = Vec::new();
    match crate::config::unread::deserialize_lenient::<FractalConfig>(serde_json::Value::Object(carrier), &mut aside) {
        Ok(read) => {
            copy_owned(&read, config, None);
            if !aside.is_empty() {
                if let Ok(written) = config.canonical_value() {
                    crate::config::unread::note_filled(&mut aside, &written);
                }
                config.unread.entries.extend(aside);
            }
            true
        }
        Err(e) => {
            log::warn!("an engine's stashed settings did not read ({e}); it starts from its defaults");
            false
        }
    }
}

/// The palette the picture `config` shows starts with, before anyone
/// chooses one: the engine's, the escape engine's two sides apart. The
/// Catalog draws its pictures in it, so using one gives what it showed.
pub fn starting_palette(config: &FractalConfig) -> crate::scene::palette::Palette {
    match Engine::of(config.render_mode) {
        Engine::Flame => FractalConfig::default().palette,
        Engine::Escape => side_palette(EscapeSide::of(&config.escape)),
        Engine::Simulation => crate::scene::palette::Palette::simulation_default(),
    }
}

/// The palette each side of the escape engine starts with.
fn side_palette(side: EscapeSide) -> crate::scene::palette::Palette {
    use crate::scene::palette::Palette;
    match side {
        EscapeSide::Flat => Palette::escape_default(),
        EscapeSide::Solid => Palette::solid_default(),
    }
}

/// An engine's settings the first time a config enters it: the defaults,
/// with the tone map the engine's picture needs -- an escape-time or
/// simulation image is unit-range linear light, which a flame's Log
/// mapping renders black, each at a calibration of its own.
fn first_entry(config: &mut FractalConfig, engine: Engine) {
    use crate::config::defaults::{ESCAPE_EXPOSURE, ESCAPE_GAMMA, SIM_EXPOSURE, SIM_GAMMA};
    let mut defaults = FractalConfig::default();
    match engine {
        Engine::Flame => {}
        Engine::Escape => {
            defaults.tonemap_mode = crate::scene::tonemap::ToneMapMode::Linear;
            defaults.exposure = ESCAPE_EXPOSURE;
            defaults.gamma = ESCAPE_GAMMA;
            defaults.palette = side_palette(EscapeSide::of(&config.escape));
        }
        Engine::Simulation => {
            defaults.tonemap_mode = crate::scene::tonemap::ToneMapMode::Linear;
            defaults.exposure = SIM_EXPOSURE;
            defaults.gamma = SIM_GAMMA;
            defaults.palette = crate::scene::palette::Palette::simulation_default();
        }
    }
    copy_owned(&defaults, config, None);
}

/// Whether `config` draws its flame: a flame mode, a formula drawing the
/// flame (the Flame Attractor, `IfsDef::needs_flame`), or a simulation
/// whose layers the flame's transforms warp.
pub fn needs_flame(config: &FractalConfig) -> bool {
    match config.render_mode {
        RenderMode::TwoD | RenderMode::ThreeD => true,
        RenderMode::Escape => crate::escape::ifs::get_ifs(&config.escape.formula).is_some_and(|d| d.needs_flame),
        RenderMode::Simulation => config.sim.use_transforms,
    }
}

/// `config` as it is saved: only what its picture uses (the user,
/// 2026-12-03: "I don't want a bunch of extra crap in the configs that
/// isn't even being used"). Left out:
///
/// - the other engines' settings (`engine_settings`, the stash): they
///   stay in the session, for a switch there and back, but a saved
///   fractal is the engine it shows -- a loaded escape picture switched
///   to a flame starts from the flame's defaults;
/// - the escape block outside escape-time, the simulation block outside
///   simulations: nothing else reads them;
/// - the flame and what the flame alone reads ([`FLAME_ONLY`]), where
///   nothing draws it ([`needs_flame`]) -- an escape picture made from a
///   flame carried the flame it was switched from. Its name stays (the
///   fractal's), and so do the Rhai variations it carries that the rest
///   still names: an escape transformation or the lens may draw one.
///
/// What it could not read of the parts left out goes too. Every write
/// goes through here (`FractalConfig::to_json_value`): files, PNG
/// metadata, the API, a config inside a config.
pub fn lean(config: &FractalConfig) -> FractalConfig {
    let mut c = config.clone();
    let mut gone: Vec<String> = vec!["/engine_settings".into()];
    c.engine_settings.clear();
    if c.render_mode != RenderMode::Escape {
        c.escape = Default::default();
        gone.push("/escape".into());
    }
    if c.render_mode != RenderMode::Simulation {
        c.sim = Default::default();
        gone.push("/sim".into());
    }
    if !needs_flame(config) {
        // To what a file without them reads (`preserve_z` is true there,
        // false in `FractalConfig::default()`), so they are not written.
        let absent: FractalConfig = serde_json::from_value(serde_json::json!({ "flame": { "name": "", "transforms": [] } }))
            .expect("a config of nothing but defaults reads");
        copy_flame_only(&absent, &mut c, None);
        gone.extend(FLAME_ONLY.iter().map(|k| format!("/{k}")));
        gone.push("/flame".into());
        let carried = std::mem::take(&mut c.flame.custom_variations);
        c.flame = crate::scene::transforms::Flame { name: config.flame.name.clone(), ..Default::default() };
        if !carried.is_empty() {
            let mut named = std::collections::HashSet::new();
            if let Ok(v) = serde_json::to_value(&c) {
                strings(&v, &mut named);
            }
            c.flame.custom_variations = carried.into_iter().filter(|s| named.contains(s.entry.as_str())).collect();
        }
    }
    c.unread.entries.retain(|e| !gone.iter().any(|g| e.pointer == *g || e.pointer.starts_with(&format!("{g}/"))));
    c
}

/// Every string in a JSON value, keys included.
fn strings(v: &serde_json::Value, out: &mut std::collections::HashSet<String>) {
    match v {
        serde_json::Value::String(s) => {
            out.insert(s.clone());
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
        serde_json::Value::Object(o) => o.iter().for_each(|(k, x)| {
            out.insert(k.clone());
            strings(x, out)
        }),
        _ => {}
    }
}

/// Whether entering `mode` (or choosing in it) must give `after` a flame:
/// it draws one, and has none.
fn wants_seed(after: &FractalConfig, mode: RenderMode) -> bool {
    after.flame.transforms.is_empty() && needs_flame(&FractalConfig { render_mode: mode, ..after.clone() })
}

/// An empty flame, where one is drawn, given the app's own first flame
/// (the first preset, the one it starts on): its transforms, its camera
/// and iteration settings, and -- when `owned`, the flame engine entered
/// for the first time -- its palette and tone map, so it looks as it was
/// made to. A config made in another engine (a simulation, a script's
/// escape picture) has an empty flame, and a flame mode, the Flame
/// Attractor or a warp by its transforms drew nothing from it; every
/// editing path that assumes a transform then had none to edit.
pub fn seed_flame(config: &mut FractalConfig, owned: bool) {
    let Some(preset) = crate::resources::presets::load_embedded_presets().ok().and_then(|p| p.into_iter().next()) else {
        log::warn!("no preset to seed an empty flame with");
        return;
    };
    config.flame = preset.flame.clone();
    copy_flame_only(&preset, config, None);
    if owned {
        copy_owned(&preset, config, None);
    }
}

/// `after` -- `before` with a choice made in it -- entered into `mode`:
/// the mode; when that is another engine, the one left stashed and the
/// one entered restored (or its defaults), what the choice itself set
/// kept over them; an empty flame seeded where one is drawn
/// ([`seed_flame`]); and the 3D look when the result is a lit 3D view the
/// engine was not showing ([`look_3d`]).
pub fn enter(before: &FractalConfig, after: &mut FractalConfig, mode: RenderMode) {
    let (from, to) = (Engine::of(before.render_mode), Engine::of(mode));
    let mut restored = false;
    let seed = wants_seed(after, mode);
    if from != to {
        // What the choice set of the engine-owned settings wins over the
        // entered engine's: a preset's palette, say.
        let set_by_choice: Vec<&str> = {
            let (was, now) = (owned_json(before), owned_json(after));
            ENGINE_OWNED.iter().copied().filter(|k| was.get(*k) != now.get(*k)).collect()
        };
        let chosen = after.clone();
        after.engine_settings.insert(from.key().to_string(), owned_json(before));
        // What it could not read went into the stash with it.
        after.unread.entries.retain(|e| !owned_pointer(&e.pointer));
        if let Some(own) = after.engine_settings.remove(to.key()) {
            restored = restore_owned(after, &own);
        }
        if !restored {
            first_entry(after, to);
        }
        if seed {
            seed_flame(after, to == Engine::Flame && !restored);
        }
        for field in set_by_choice {
            copy_owned(&chosen, after, Some(field));
        }
    } else {
        // A solid picked where a flat formula was, or the other way: what
        // was left waits for the mode menu's way back.
        if turns(before, after, mode) {
            stash_side(after, &before.escape, owned_json(before));
        }
        if seed {
            seed_flame(after, false);
        }
    }
    after.render_mode = mode;
    // A solid picked over a flat formula, or the other way, still in the
    // palette the side left started with: nobody chose it, so the new one
    // starts with its own. Any other palette stays.
    let (was, now) = (EscapeSide::of(&before.escape), EscapeSide::of(&after.escape));
    if to == Engine::Escape && was != now && after.palette.stops == side_palette(was).stops {
        after.palette = side_palette(now);
    }
    // The 3D look on entering a lit view the engine was not showing: in
    // the engine already, as `before` drew it; an engine restored, as it
    // was left (its block is as it was); a first entry, from nothing.
    let was_lit = if from == to {
        surface_3d(before)
    } else if restored {
        surface_3d(&FractalConfig { render_mode: mode, ..before.clone() })
    } else {
        false
    };
    if !was_lit && surface_3d(after) {
        for (path, value) in look_3d_changes(after) {
            let _ = crate::config::apply(after, EditingTarget::Main, &path, value);
        }
    }
}

/// Whether `after`, in `mode` as `before` is, shows the escape engine's
/// other side.
fn turns(before: &FractalConfig, after: &FractalConfig, mode: RenderMode) -> bool {
    before.render_mode == mode && mode == RenderMode::Escape && EscapeSide::of(&before.escape) != EscapeSide::of(&after.escape)
}

/// [`enter`] for a choice made as a whole-config snapshot (a layered
/// simulation preset, a texture): `after` entered into `mode` in place,
/// so the snapshot is still one undo step.
pub fn enter_snapshot(before: &FractalConfig, after: &mut FractalConfig, mode: RenderMode) {
    enter(before, after, mode);
}

impl ConfigManager {
    /// `changes` made in `mode`, as one undo step: choosing something for
    /// an engine takes the config into its mode (one-workspace plan,
    /// decision 4) -- a formula picked, a Rhai entry put to use, a
    /// simulation model, a texture -- with what entering implies
    /// ([`enter`]). In the mode already, the changes with the 3D look
    /// they bring.
    pub fn choose(
        &mut self,
        mut changes: Vec<(ConfigPath, ConfigValue)>,
        description: &str,
        mode: RenderMode,
    ) -> Result<UpdateType, ConfigError> {
        let before = self.active_config().clone();
        // The mode shown, chosen again with nothing else: no step at all
        // (a menu row for the active mode costs no undo entry), a flame to
        // seed included -- seeding comes with a real change.
        if changes.is_empty() && before.render_mode == mode {
            return Ok(UpdateType::None);
        }
        let mut after = before.clone();
        for (path, value) in &changes {
            let _ = crate::config::apply(&mut after, EditingTarget::Main, path, value.clone());
        }
        if before.render_mode == mode && !wants_seed(&after, mode) && !turns(&before, &after, mode) {
            changes.extend(look_3d(&before, &after));
            if changes.is_empty() {
                return Ok(UpdateType::None);
            }
            return self.update_batch(changes, description.to_string());
        }
        // Another mode, the escape engine's other side, or a flame to
        // seed: a whole-config step, so the engines' settings and the
        // flame move with it through undo and redo.
        enter(&before, &mut after, mode);
        self.apply_config_edit(after, description.to_string())?;
        Ok(UpdateType::IterationReset)
    }

    /// Change the render mode, as one undo step; to the mode already
    /// shown, nothing (no history entry).
    pub fn switch_mode(&mut self, mode: RenderMode) -> Result<(), ConfigError> {
        self.choose(Vec::new(), "history.param.render_mode", mode).map(|_| ())
    }

    /// Change to one side of the escape engine, as one undo step: the
    /// interface's Escape-Time and 3D Solid ([`EscapeSide`]). The picture
    /// comes back as that side was left; to the side already shown,
    /// nothing.
    pub fn switch_escape(&mut self, side: EscapeSide) -> Result<(), ConfigError> {
        let before = self.active_config().clone();
        if EscapeSide::of(&before.escape) == side {
            return self.switch_mode(RenderMode::Escape);
        }
        let mut after = before;
        turn_escape(&mut after, side);
        // Entered from the turned config, so its look counts as shown: the
        // side comes back as it was, without the 3D look laid over it.
        let turned = after.clone();
        enter(&turned, &mut after, RenderMode::Escape);
        self.apply_config_edit(after, "history.param.render_mode".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults::{ESCAPE_EXPOSURE, ESCAPE_GAMMA};
    use crate::scene::tonemap::ToneMapMode;

    /// A config in `mode` with a one-transform flame, so no switch seeds
    /// one (`a_flame_is_seeded_where_one_is_drawn` covers that).
    fn in_mode(mode: RenderMode) -> FractalConfig {
        FractalConfig { render_mode: mode, ..crate::resources::presets::create_default_preset() }
    }

    /// A config in `mode` whose flame is empty, as a simulation's or a
    /// script-built escape picture's is.
    fn empty_flame_in(mode: RenderMode) -> FractalConfig {
        FractalConfig { render_mode: mode, ..FractalConfig::default() }
    }

    /// `c` with its engine's settings off their defaults, every kind of
    /// them: the tone map, the palette, the background, the effects, the
    /// lighting.
    fn styled(mut c: FractalConfig, n: f32) -> FractalConfig {
        c.exposure = 1.0 + n;
        c.vibrancy = 0.1 * n;
        c.saturation = 1.0 + 0.1 * n;
        c.background_color = [0.1 * n, 0.0, 0.0];
        c.palette_rotation = 0.05 * n;
        c.color_effects = vec![crate::effects::EffectInstance::new("vignette")];
        c.solid_shading.ambient = 0.1 * n;
        c
    }

    /// What a first entry into `mode`'s engine gives.
    fn first_entry_of(mode: RenderMode) -> serde_json::Map<String, serde_json::Value> {
        let mut c = in_mode(mode);
        first_entry(&mut c, Engine::of(mode));
        owned_json(&c)
    }

    /// The user's case: each engine keeps its own palette, tone map,
    /// effects and lighting, and gets them back on returning -- nothing of
    /// one engine is copied into another.
    #[test]
    fn each_engine_keeps_its_own_settings() {
        let mut m = ConfigManager::new(styled(in_mode(RenderMode::TwoD), 3.0));
        let flame = owned_json(m.active_config());
        m.switch_mode(RenderMode::Escape).expect("to escape");
        let c = m.active_config();
        assert_eq!((c.tonemap_mode, c.exposure, c.gamma), (ToneMapMode::Linear, ESCAPE_EXPOSURE, ESCAPE_GAMMA), "escape's own tone map");
        assert!(c.color_effects.is_empty(), "the flame's effects were copied");
        assert_eq!(owned_json(c), first_entry_of(RenderMode::Escape), "a first entry is the engine's defaults");
        m.update_param(ConfigPath::Exposure, 5.0f32.into()).expect("exposure");
        let escape = owned_json(m.active_config());
        m.switch_mode(RenderMode::Simulation).expect("to sim");
        assert_eq!(owned_json(m.active_config()), first_entry_of(RenderMode::Simulation), "nor the escape's into the simulation");
        m.switch_mode(RenderMode::TwoD).expect("back to the flame");
        assert_eq!(owned_json(m.active_config()), flame, "the flame's own back");
        m.switch_mode(RenderMode::Escape).expect("back to escape");
        assert_eq!(owned_json(m.active_config()), escape, "and the escape's");
        let keys: Vec<&String> = m.active_config().engine_settings.keys().collect();
        assert_eq!(keys, ["flame", "simulation"], "the engines not shown wait in the stash");
    }

    /// 2D and 3D flames are one engine: a switch between them moves no
    /// setting and stashes nothing.
    #[test]
    fn two_d_and_three_d_share_the_flames_settings() {
        let mut m = ConfigManager::new(styled(in_mode(RenderMode::TwoD), 2.0));
        let flame = owned_json(m.active_config());
        m.switch_mode(RenderMode::ThreeD).expect("to 3d");
        assert_eq!(owned_json(m.active_config()), flame);
        assert!(m.active_config().engine_settings.is_empty());
    }

    /// A switch is one undo step: undo takes the mode and every engine's
    /// settings back, redo brings them forward again.
    #[test]
    fn a_switch_undoes_and_redoes_whole() {
        let mut m = ConfigManager::new(styled(in_mode(RenderMode::TwoD), 1.0));
        let flame = owned_json(m.active_config());
        let before = m.history_len();
        m.switch_mode(RenderMode::Escape).expect("switch");
        assert_eq!(m.history_len() - before, 1, "one undo step");
        m.undo().expect("undo");
        let c = m.active_config();
        assert_eq!((c.render_mode, owned_json(c)), (RenderMode::TwoD, flame.clone()));
        assert!(c.engine_settings.is_empty(), "the stash went back too");
        m.redo().expect("redo");
        let c = m.active_config();
        assert_eq!((c.render_mode, owned_json(c)), (RenderMode::Escape, first_entry_of(RenderMode::Escape)));
        assert_eq!(c.engine_settings.get("flame"), Some(&flame));
    }

    /// A save holds only what the picture uses ([`lean`]): a simulation
    /// made from a flame is saved without the flame's settings, its
    /// transforms and view, or the escape block it once had -- the session
    /// keeps them, for a switch back. Loaded, a switch to the flame starts
    /// afresh.
    #[test]
    fn a_save_holds_only_what_the_picture_uses() {
        let mut c = styled(in_mode(RenderMode::TwoD), 4.0);
        c.zoom = 3.0;
        c.escape.formula = "burning_ship".to_string();
        let name = c.flame.name.clone();
        let mut m = ConfigManager::new(c);
        let flame = owned_json(m.active_config());
        m.switch_mode(RenderMode::Simulation).expect("switch");
        assert!(m.active_config().engine_settings.contains_key("flame"), "the session keeps the stash");
        assert!(!m.active_config().flame.transforms.is_empty(), "and the flame");

        let saved = m.active_config().to_json_value().expect("save");
        for k in ["engine_settings", "escape", "zoom"] {
            assert!(saved.get(k).is_none(), "`{k}` was saved: {}", saved[k]);
        }
        assert_eq!(saved["flame"], serde_json::json!({ "name": name, "transforms": [] }), "the flame keeps its name, no more");
        assert!(saved.get("sim").is_some(), "the simulation's own block stays");

        let mut m = ConfigManager::new(FractalConfig::from_json_value(saved).expect("load"));
        m.switch_mode(RenderMode::TwoD).expect("back");
        assert_ne!(owned_json(m.active_config()), flame, "the flame's settings were not in the file");
    }

    /// Where something draws the flame, the save keeps it whole: a flame
    /// mode, the Flame Attractor, a simulation warped by its transforms.
    /// Only the other engines' blocks and the stash go.
    #[test]
    fn a_flame_that_is_drawn_is_saved() {
        let attractor = FractalConfig {
            escape: crate::config::escape::EscapeConfig { formula: "ifs_flame".into(), ..Default::default() },
            ..in_mode(RenderMode::Escape)
        };
        let warped = FractalConfig {
            sim: crate::config::sim::SimConfig { use_transforms: true, ..Default::default() },
            ..in_mode(RenderMode::Simulation)
        };
        for c in [in_mode(RenderMode::TwoD), in_mode(RenderMode::ThreeD), attractor, warped] {
            assert!(needs_flame(&c), "{:?}", c.render_mode);
            let saved = c.to_json_value().expect("save");
            assert_eq!(saved["flame"], serde_json::to_value(&c.flame).expect("flame"), "{:?}", c.render_mode);
        }
    }

    /// An escape picture's unused flame keeps the Rhai variations the rest
    /// of the config still names -- an escape transformation draws one --
    /// and drops the ones only its transforms used.
    #[test]
    fn an_unused_flame_keeps_the_variations_still_named() {
        let carried = |name: &str| crate::config::escape::CustomSource {
            dialect: crate::config::escape::CustomDialect::Rhai,
            entry: name.to_string(),
            source: format!("const INFO = #{{ name: \"{name}\" }};\nfn variation(z, p) {{\n    z\n}}\n"),
            variations: Vec::new(),
        };
        let mut c = in_mode(RenderMode::Escape);
        c.flame.custom_variations = vec![carried("rhai_lean_used"), carried("rhai_lean_unused")];
        c.escape.transforms =
            vec![crate::config::escape::EscapeTransform::new(crate::config::escape::TransformStage::Plane, "rhai_lean_used", 1.0)];
        let lean = lean(&c);
        assert!(lean.flame.transforms.is_empty());
        let kept: Vec<&str> = lean.flame.custom_variations.iter().map(|s| s.entry.as_str()).collect();
        assert_eq!(kept, ["rhai_lean_used"]);
    }

    /// Every pair of engines: a first entry is the entered engine's
    /// defaults, whatever the engine left was wearing.
    #[test]
    fn a_first_entry_copies_nothing() {
        for from in RenderMode::ALL {
            for to in RenderMode::ALL {
                if Engine::of(*from) == Engine::of(*to) {
                    continue;
                }
                let mut m = ConfigManager::new(styled(in_mode(*from), 5.0));
                m.switch_mode(*to).expect("switch");
                assert_eq!(owned_json(m.active_config()), first_entry_of(*to), "{from:?} -> {to:?}");
            }
        }
    }

    /// A choice that takes the config into another engine keeps what the
    /// choice itself set (a preset's exposure), the entered engine's own
    /// for the rest.
    #[test]
    fn a_choice_across_engines_keeps_what_it_set() {
        let mut m = ConfigManager::new(styled(in_mode(RenderMode::TwoD), 3.0));
        m.choose(
            vec![(ConfigPath::Exposure, 7.0f32.into()), (ConfigPath::EscapeFormula, ConfigValue::String("burning_ship".into()))],
            "history.action.escape_preset",
            RenderMode::Escape,
        )
        .expect("choose");
        let c = m.active_config();
        assert_eq!((c.render_mode, c.escape.formula.as_str(), c.exposure), (RenderMode::Escape, "burning_ship", 7.0));
        assert_eq!(c.vibrancy, FractalConfig::default().vibrancy, "the rest is escape's own");
        assert!(c.color_effects.is_empty());
    }

    /// The 3D look is for a lit view the engine was not showing: a solid
    /// entered for the first time gets it; a solid left and returned to
    /// keeps the look it was given since.
    #[test]
    fn a_lit_view_gets_the_3d_look_once() {
        let mut flame = in_mode(RenderMode::TwoD);
        flame.escape.formula = "mandelbulb_solid".to_string();
        let mut m = ConfigManager::new(flame);
        m.switch_mode(RenderMode::Escape).expect("first entry");
        let c = m.active_config();
        assert_eq!((c.tonemap_mode, c.exposure, c.solid_shading.shading_strength), (ToneMapMode::Linear, ESCAPE_EXPOSURE, 1.0), "the 3D look, rig taken over");
        m.update_param(ConfigPath::Exposure, 3.0f32.into()).expect("tuned");
        m.switch_mode(RenderMode::TwoD).expect("away");
        m.switch_mode(RenderMode::Escape).expect("back");
        assert_eq!(m.active_config().exposure, 3.0, "a returned solid keeps its own look");
    }

    /// Every field of `FractalConfig` is in exactly one class: owned by
    /// each engine, shared, the flame's alone, or structure. A new field
    /// must say which, or it would be silently copied between engines (or
    /// silently not). A source scan, as the render mode's writer scan is.
    #[test]
    fn every_config_field_is_classified() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/config/fractal_config.rs");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("no source tree; skipping");
            return;
        };
        let body = &text[text.find("pub struct FractalConfig {").expect("the struct")..];
        let body = &body[..body.find("\n}").expect("its end")];
        let fields: Vec<&str> = body
            .lines()
            .filter_map(|l| l.trim().strip_prefix("pub ").and_then(|r| r.split(':').next()))
            .filter(|f| f.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
            .collect();
        assert!(fields.len() > 60, "the scan found {} fields", fields.len());
        let classes = [ENGINE_OWNED, SHARED, FLAME_ONLY, STRUCTURE];
        for f in &fields {
            let n = classes.iter().filter(|c| c.contains(f)).count();
            assert_eq!(n, 1, "`{f}` is in {n} classes of config::mode, not one");
        }
        for class in classes {
            for f in class {
                assert!(fields.contains(f), "`{f}` is classified but is no field of FractalConfig");
            }
        }
    }
    /// Where the config draws its flame and has none, it is given the
    /// app's first flame in the same undo step: a flame mode entered from
    /// a simulation (with the preset's look, the flame engine's first
    /// entry), the Flame Attractor chosen in escape-time (escape keeping
    /// its own look). A flame that has transforms is never replaced.
    #[test]
    fn a_flame_is_seeded_where_one_is_drawn() {
        let preset = crate::resources::presets::load_embedded_presets().expect("presets").remove(0);
        assert!(!preset.flame.transforms.is_empty());

        let mut m = ConfigManager::new(empty_flame_in(RenderMode::Simulation));
        m.switch_mode(RenderMode::TwoD).expect("to the flame");
        let c = m.active_config();
        assert_eq!(c.flame.transforms.len(), preset.flame.transforms.len(), "seeded");
        assert_eq!((c.zoom, owned_json(c)), (preset.zoom, owned_json(&preset)), "the preset's view and look");
        m.undo().expect("undo");
        assert!(m.active_config().flame.transforms.is_empty(), "one undo step");
        assert_eq!(m.active_config().render_mode, RenderMode::Simulation);

        // A flame with transforms stays.
        let mut m = ConfigManager::new(in_mode(RenderMode::Simulation));
        let flame = serde_json::to_value(&m.active_config().flame).expect("flame");
        m.switch_mode(RenderMode::TwoD).expect("to the flame");
        assert_eq!(serde_json::to_value(&m.active_config().flame).expect("flame"), flame);

        // The Flame Attractor, chosen in escape-time.
        {
            let mut escape = empty_flame_in(RenderMode::Escape);
            escape.exposure = 3.0;
            let mut m = ConfigManager::new(escape);
            m.choose(vec![(ConfigPath::EscapeFormula, ConfigValue::String("ifs_flame".into()))], "history.param.escape_formula", RenderMode::Escape)
                .expect("choose");
            let c = m.active_config();
            assert_eq!((c.escape.formula.as_str(), c.flame.transforms.len()), ("ifs_flame", preset.flame.transforms.len()));
            assert_eq!(c.exposure, 3.0, "escape keeps its own look");
        }

        // A simulation warped by the flame's transforms.
        {
            let mut m = ConfigManager::new(empty_flame_in(RenderMode::Simulation));
            m.choose(vec![(ConfigPath::SimUseTransforms, true.into())], "history.param.sim_use_transforms", RenderMode::Simulation)
                .expect("choose");
            assert_eq!(m.active_config().flame.transforms.len(), preset.flame.transforms.len());
        }
    }

    /// A stash holding a value this build cannot read keeps the engine's
    /// other settings (it used to reset them all), carries the value while
    /// the engine is shown (written back on save), and takes it back into
    /// the stash when the engine is left (which a save leaves out).
    #[test]
    fn a_stash_keeps_what_it_cannot_read() {
        let mut escape = FractalConfig::default();
        escape.render_mode = RenderMode::Escape;
        let mut stash = serde_json::Map::new();
        stash.insert("tonemap_mode".into(), serde_json::json!("hologram"));
        stash.insert("exposure".into(), serde_json::json!(3.0));
        escape.engine_settings.insert("flame".into(), stash);

        let mut flame = escape.clone();
        enter(&escape, &mut flame, RenderMode::TwoD);
        assert_eq!(flame.exposure, 3.0, "the readable settings are restored");
        assert!(flame.unread.entries.iter().any(|e| e.pointer == "/tonemap_mode"));
        assert_eq!(flame.to_json_value().unwrap()["tonemap_mode"], serde_json::json!("hologram"), "written back on save");

        let mut back = flame.clone();
        enter(&flame, &mut back, RenderMode::Escape);
        assert_eq!(back.engine_settings["flame"]["tonemap_mode"], serde_json::json!("hologram"), "back in the stash");
        assert!(!back.unread.entries.iter().any(|e| e.pointer == "/tonemap_mode"), "and not the escape engine's");
        assert!(back.to_json_value().unwrap().get("tonemap_mode").is_none_or(|v| v != "hologram"));
    }

    /// The interface's Escape-Time and 3D Solid are one engine's two
    /// sides: each keeps its own block and look, and a switch back finds
    /// them, as one undo step each.
    #[test]
    fn each_escape_side_keeps_its_own_picture() {
        let mut m = ConfigManager::new(in_mode(RenderMode::TwoD));
        m.switch_escape(EscapeSide::Solid).expect("to a solid, from a flame");
        let c = m.active_config().clone();
        assert_eq!((c.render_mode, c.escape.formula.as_str()), (RenderMode::Escape, "mandelbulb_solid"));
        let preset = crate::resources::presets::load_embedded_presets().unwrap().into_iter().find(|p| p.flame.name == FIRST_SOLID).expect("the first solid's preset");
        assert_eq!(owned_json(&c), owned_json(&preset), "the first time, as the preset looks");
        assert_eq!(c.escape, preset.escape);

        m.update_param(ConfigPath::Exposure, 3.5f32.into()).expect("exposure");
        let solid = m.active_config().clone();
        let steps = m.history_len();
        m.switch_escape(EscapeSide::Flat).expect("to a flat picture");
        assert_eq!(m.history_len() - steps, 1, "one undo step");
        assert_eq!(m.active_config().escape.formula, crate::config::escape::EscapeConfig::default().formula);
        assert_eq!(owned_json(m.active_config()), first_entry_of(RenderMode::Escape));
        m.update_param(ConfigPath::EscapeFormula, "burning_ship".to_string().into()).expect("formula");

        // Away to the flame, and to the other side from there.
        m.switch_mode(RenderMode::TwoD).expect("to the flame");
        m.switch_escape(EscapeSide::Solid).expect("back to the solid");
        assert_eq!((&m.active_config().escape, owned_json(m.active_config())), (&solid.escape, owned_json(&solid)), "as it was left");
        m.switch_escape(EscapeSide::Flat).expect("and the flat picture");
        assert_eq!(m.active_config().escape.formula, "burning_ship");
        m.undo().expect("undo");
        assert_eq!((&m.active_config().escape, owned_json(m.active_config())), (&solid.escape, owned_json(&solid)), "undone whole");
        let steps = m.history_len();
        m.switch_escape(EscapeSide::Solid).expect("the side shown");
        assert_eq!(m.history_len(), steps, "no step to where it is");
    }

    /// A solid picked in the Escape panel keeps the palette, and the flat
    /// picture it replaced is the mode menu's way back.
    #[test]
    fn a_solid_picked_leaves_the_flat_picture_to_go_back_to() {
        let mut c = styled(in_mode(RenderMode::Escape), 2.0);
        c.escape.formula = "burning_ship".into();
        c.escape.center_re = "-1.75".into();
        let mut m = ConfigManager::new(c.clone());
        m.choose(vec![(ConfigPath::EscapeFormula, "mandelbox_solid".to_string().into())], "pick", RenderMode::Escape).expect("pick");
        assert_eq!(m.active_config().palette, c.palette);
        assert_eq!(m.active_config().escape.formula, "mandelbox_solid");
        m.switch_escape(EscapeSide::Flat).expect("back");
        assert_eq!((&m.active_config().escape, owned_json(m.active_config())), (&c.escape, owned_json(&c)));
        // None of it is saved.
        let saved = m.active_config().to_json_value().expect("save");
        assert!(saved.get("engine_settings").is_none());
    }

    /// `for_each_stash` reaches every engine's stash (for a migration arm).
    #[test]
    fn a_migration_can_reach_every_stash() {
        let mut v = serde_json::json!({"engine_settings": {"flame": {"exposure": 1.0}, "escape": {"exposure": 2.0}}});
        crate::config::fractal_config::for_each_stash(v.as_object_mut().unwrap(), |s| {
            s.insert("gamma".into(), serde_json::json!(9.0));
        });
        assert_eq!(v["engine_settings"]["flame"]["gamma"], 9.0);
        assert_eq!(v["engine_settings"]["escape"]["gamma"], 9.0);
    }

}
