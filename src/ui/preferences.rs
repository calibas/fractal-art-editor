//! The Settings panel (`PanelType::Preferences`): the device's preferences
//! that belong to no other panel -- what the app begins with, the online
//! account, the pickers'
//! downloads, the language. `SystemSettings` only, saved at once and
//! outside the undo history; never anything of the loaded config. And what
//! the app has learned of the GPU, shown, to be reset and not set.
//!
//! Not the old "Settings" panel, which became the Rendering panel
//! (`ui::settings`, `PanelType::Rendering`): the chaos game's and the
//! display's settings stay there, as the camera's stay in View and the
//! export's in Export. A preference that has a panel of its own belongs
//! in it; the menus keep their actions, not their switches.

use crate::config::ConfigManager;

/// Draw the panel.
pub fn render_preferences_panel(ui: &mut egui::Ui, config_manager: &mut ConfigManager) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // ---- At start ----
        ui.heading(t!("preferences.at_start"));
        let mut random = config_manager.system_settings().random_flame_at_start;
        if ui.checkbox(&mut random, t!("preferences.random_flame").as_ref()).on_hover_text(t!("preferences.random_flame_tip").as_ref()).changed() {
            let settings = config_manager.system_settings_mut();
            settings.random_flame_at_start = random;
            let _ = settings.save();
        }
        let mut panel = config_manager.system_settings().show_help_on_startup;
        if ui.checkbox(&mut panel, t!("preferences.start_panel").as_ref()).on_hover_text(t!("preferences.start_panel_tip")).changed() {
            let _ = config_manager.update_system_setting(crate::config::ConfigPath::SystemShowHelpOnStartup, panel.into());
        }
        ui.add_space(8.0);

        // ---- Online ----
        ui.heading(t!("preferences.online"));
        // The online account (ONLINE.md, Online account): off, the app is
        // a guest of the online service -- downloads still work, nothing
        // signs in or saves online.
        let mut online = config_manager.system_settings().online_account;
        if ui
            .checkbox(&mut online, t!("menu.online_account").as_ref())
            .on_hover_text(t!("menu.tooltip_online_account").as_ref())
            .changed()
        {
            let settings = config_manager.system_settings_mut();
            settings.online_account = online;
            let _ = settings.save();
        }
        ui.add_space(8.0);

        // ---- Catalog ----
        ui.heading(t!("preferences.catalog"));
        // The pickers' downloads (L3).
        let mut downloads = config_manager.system_settings().picker_downloads != Some(false);
        if ui
            .checkbox(&mut downloads, t!("menu.picker_downloads").as_ref())
            .on_hover_text(t!("menu.picker_downloads_tip").as_ref())
            .changed()
        {
            let settings = config_manager.system_settings_mut();
            settings.picker_downloads = (!downloads).then_some(false);
            let _ = settings.save();
        }
        ui.add_space(8.0);

        // ---- Language ----
        // The desktop's globe menu does the same; on a phone this is the
        // only place. The app saves the choice (`App`, after the frame).
        ui.heading(t!("preferences.language"));
        let current = crate::i18n::current_locale();
        let locales = crate::i18n::supported_locales();
        let shown = locales.iter().find(|l| current == l.code).map_or_else(|| current.clone(), |l| l.display_text());
        let missing_font = egui::Id::new("preferences_missing_font");
        egui::ComboBox::from_id_salt("preferences_language").selected_text(shown).show_ui(ui, |ui| {
            for locale in &locales {
                if ui.selectable_label(current == locale.code, locale.display_text()).clicked() {
                    let ok = super::menu_bar::choose_locale(ui.ctx(), locale.code);
                    ui.ctx().data_mut(|d| {
                        if ok {
                            d.remove_temp::<String>(missing_font);
                        } else {
                            d.insert_temp(missing_font, locale.name.to_string());
                        }
                    });
                }
            }
        });
        if let Some(name) = ui.ctx().data(|d| d.get_temp::<String>(missing_font)) {
            ui.colored_label(ui.visuals().warn_fg_color, t!("preferences.font_missing", language = name));
        }
        ui.add_space(8.0);

        // ---- GPU limits ----
        // Learned from lost devices and measured dispatches
        // (`escape::renderer::breaker`), not a preference: shown always.
        ui.heading(t!("preferences.gpu_limits")).on_hover_text(t!("preferences.gpu_limits_tip").as_ref());
        let limits = crate::escape::gpu_limits();
        egui::Grid::new("preferences_gpu_limits").num_columns(2).show(ui, |ui| {
            for (name, share) in [
                (t!("preferences.gpu_limit_direct"), limits.direct),
                (t!("preferences.gpu_limit_perturbed"), limits.perturbed),
                (t!("preferences.gpu_limit_path"), limits.path),
            ] {
                ui.label(name.as_ref()).on_hover_text(t!("preferences.gpu_limits_tip").as_ref());
                if share == 1 {
                    ui.label(t!("preferences.gpu_limit_full").as_ref());
                } else {
                    ui.label(t!("preferences.gpu_limit_share", share = share).as_ref());
                }
                ui.end_row();
            }
        });
        if ui
            .add_enabled(limits.learned, egui::Button::new(t!("preferences.gpu_limits_reset").as_ref()))
            .on_hover_text(t!("preferences.gpu_limits_reset_tip").as_ref())
            .on_disabled_hover_text(t!("preferences.gpu_limits_reset_none").as_ref())
            .clicked()
        {
            crate::escape::reset_gpu_limits();
        }
    });
}

#[cfg(test)]
mod tests {
    /// The panel shows its four sections and the switches as the settings
    /// stand. (Not clicked: a change saves the settings file.)
    #[test]
    fn the_settings_panel_shows_the_preferences() {
        let mut cm = crate::config::ConfigManager::new(crate::config::FractalConfig::default());
        cm.system_settings_mut().online_account = true;
        cm.system_settings_mut().picker_downloads = Some(false);
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run_ui(Default::default(), |ui| {
                egui::CentralPanel::default().show_inside(ui, |ui| super::render_preferences_panel(ui, &mut cm));
            });
            texts.clear();
            fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
                match shape {
                    egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
                    egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                    _ => {}
                }
            }
            for s in &out.shapes {
                walk(&s.shape, &mut texts);
            }
        }
        for key in ["preferences.online", "preferences.catalog", "preferences.language", "preferences.gpu_limits", "preferences.gpu_limits_reset", "menu.online_account", "menu.picker_downloads"] {
            let text = t!(key).to_string();
            assert!(texts.iter().any(|t| *t == text), "{key} is drawn: {texts:?}");
        }
        // Drawing changes nothing.
        assert!(cm.system_settings().online_account);
        assert_eq!(cm.system_settings().picker_downloads, Some(false));
    }
}
