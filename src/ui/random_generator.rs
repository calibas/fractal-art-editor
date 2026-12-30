//! Random Generator panel
//!
//! Panel for generating random fractal flames with configurable parameters.
//! Batch results are displayed in the File Browser panel.

use egui;

use crate::scene::randomize::{RandomGeneratorSettings, SymmetryType};
use crate::variations::global_registry;

/// State for the Random Generator panel
pub struct RandomGeneratorPanel {
    /// Current generation settings
    pub settings: RandomGeneratorSettings,
    /// Symmetry order for rotational/dihedral (UI state)
    symmetry_order: u8,
    /// Look at each flame before keeping it (`scene::screening`).
    check: bool,
}

impl Default for RandomGeneratorPanel {
    fn default() -> Self {
        Self {
            settings: RandomGeneratorSettings::default(),
            symmetry_order: 3,
            check: true,
        }
    }
}

/// Generate, asked of the app (`app::start`): one flame, shown, or a batch
/// into the Fractal Browser.
#[derive(Debug, Clone)]
pub struct GenerateRequest {
    pub settings: RandomGeneratorSettings,
    pub batch: bool,
    /// Look at each flame before it is kept, as Random Flame does.
    pub check: bool,
}

impl RandomGeneratorPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the panel content: what was asked for, if anything was.
    pub fn render(&mut self, ui: &mut egui::Ui) -> Option<GenerateRequest> {
        let mut batch = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let busy = super::start::searching();
            ui.horizontal_wrapped(|ui| {
                for (key, tip, is_batch) in [
                    ("random_generator.generate_single", "random_generator.generate_single_tip", false),
                    ("random_generator.generate_batch", "random_generator.generate_batch_tip", true),
                ] {
                    if ui.add_enabled(busy.is_none(), egui::Button::new(t!(key))).on_hover_text(t!(tip)).clicked() {
                        batch = Some(is_batch);
                    }
                }
                if let Some((done, wanted)) = busy {
                    ui.spinner();
                    if wanted > 1 {
                        ui.label(t!("random_generator.progress", done = done, wanted = wanted));
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t!("random_generator.batch_count"));
                ui.add(super::VkbDragValue::new(&mut self.settings.batch_count).range(1..=100).speed(1)).on_hover_text(t!("random_generator.batch_count_tip"));
            });
            ui.checkbox(&mut self.check, t!("random_generator.check")).on_hover_text(t!("random_generator.check_tip"));
            ui.horizontal(|ui| {
                ui.label(t!("random_generator.seed"));
                let mut use_seed = self.settings.seed.is_some();
                if ui.checkbox(&mut use_seed, "").on_hover_text(t!("random_generator.seed_tip")).changed() {
                    self.settings.seed = if use_seed { Some(12345) } else { None };
                }
                if let Some(ref mut seed) = self.settings.seed {
                    ui.add(super::VkbU64::new(seed, "random_generator_seed").desired_width(150.0));
                    if ui.button("🎲").on_hover_text(t!("random_generator.randomize_seed")).clicked() {
                        *seed = rand::random();
                    }
                }
            });
            ui.separator();

            type Section = fn(&mut RandomGeneratorPanel, &mut egui::Ui);
            let sections: [(&str, Section); 6] = [
                ("random_generator.transforms", Self::render_transforms_section),
                ("random_generator.variations", Self::render_variations_section),
                ("random_generator.affine", Self::render_affine_section),
                ("random_generator.color_weight", Self::render_color_weight_section),
                ("random_generator.symmetry", Self::render_symmetry_section),
                ("random_generator.3d_options", Self::render_3d_section),
            ];
            for (key, section) in sections {
                egui::CollapsingHeader::new(t!(key)).default_open(false).show(ui, |ui| section(self, ui));
            }
        });
        batch.map(|batch| GenerateRequest { settings: self.settings.clone(), batch, check: self.check })
    }

    fn render_transforms_section(&mut self, ui: &mut egui::Ui) {
        range_row(ui, "count", &mut self.settings.transform_count_min, &mut self.settings.transform_count_max, 1..=10, 0.1, 0);

        // Ensure min <= max
        if self.settings.transform_count_min > self.settings.transform_count_max {
            self.settings.transform_count_max = self.settings.transform_count_min;
        }

        ui.checkbox(
            &mut self.settings.include_final_transform,
            t!("random_generator.include_final_transform"),
        )
        .on_hover_text(t!("random_generator.include_final_transform_tip"));
    }

    fn render_variations_section(&mut self, ui: &mut egui::Ui) {
        range_row(ui, "per_transform", &mut self.settings.variations_per_transform_min, &mut self.settings.variations_per_transform_max, 1..=10, 0.1, 0);

        // Ensure min <= max
        if self.settings.variations_per_transform_min > self.settings.variations_per_transform_max {
            self.settings.variations_per_transform_max = self.settings.variations_per_transform_min;
        }

        range_row(ui, "weight_range", &mut self.settings.variation_weight_min, &mut self.settings.variation_weight_max, 0.0..=2.0, 0.01, 2);

        ui.checkbox(
            &mut self.settings.always_include_linear,
            t!("random_generator.always_include_linear"),
        )
        .on_hover_text(t!("random_generator.always_include_linear_tip"));

        // Variation selection
        ui.separator();
        ui.label(t!("random_generator.enabled_variations"));

        // Quick selection buttons
        ui.horizontal(|ui| {
            if ui.button(t!("random_generator.select_all").as_ref()).clicked() {
                let registry = global_registry();
                self.settings.enabled_variations = registry.names()
                    .iter()
                    .cloned()
                    .collect();
            }
            if ui.button(t!("random_generator.select_none").as_ref()).clicked() {
                self.settings.enabled_variations.clear();
            }
            if ui.button(t!("random_generator.select_2d").as_ref()).on_hover_text(t!("random_generator.select_2d_tip")).clicked() {
                let registry = global_registry();
                use crate::variations::VariationCategory;
                self.settings.enabled_variations = registry.names()
                    .iter()
                    .filter(|name| {
                        registry.get(name)
                            .map(|info| !matches!(info.category,
                                VariationCategory::Depth3D |
                                VariationCategory::Rotation3D |
                                VariationCategory::Full3D))
                            .unwrap_or(false)
                    })
                    .cloned()
                    .collect();
            }
        });

        // Variation checkboxes in a grid
        let registry = global_registry();
        // The user's Rhai variations once each (their latest version), by
        // title, as the transforms' picker offers them.
        let superseded = registry.superseded(&[]);
        let all_variations: Vec<_> = registry.names().iter().filter(|n| !superseded.contains(*n)).cloned().collect();

        egui::Grid::new("variation_grid")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for (i, name) in all_variations.iter().enumerate() {
                    let mut enabled = self.settings.enabled_variations.contains(name);
                    if ui.checkbox(&mut enabled, registry.label(name)).changed() {
                        if enabled {
                            self.settings.enabled_variations.insert(name.clone());
                        } else {
                            self.settings.enabled_variations.remove(name);
                        }
                    }
                    if (i + 1) % 3 == 0 {
                        ui.end_row();
                    }
                }
            });
    }

    fn render_affine_section(&mut self, ui: &mut egui::Ui) {
        range_row(ui, "scale", &mut self.settings.scale_min, &mut self.settings.scale_max, 0.1..=3.0, 0.01, 2);

        range_row(ui, "shear", &mut self.settings.shear_min, &mut self.settings.shear_max, -2.0..=2.0, 0.01, 2);

        range_row(ui, "translate", &mut self.settings.translate_min, &mut self.settings.translate_max, -3.0..=3.0, 0.01, 2);

        ui.checkbox(
            &mut self.settings.allow_negative_scale,
            t!("random_generator.allow_negative_scale"),
        )
        .on_hover_text(t!("random_generator.allow_negative_scale_tip"));
    }

    fn render_color_weight_section(&mut self, ui: &mut egui::Ui) {
        range_row(ui, "transform_weight", &mut self.settings.weight_min, &mut self.settings.weight_max, 0.1..=3.0, 0.01, 2);

        ui.checkbox(
            &mut self.settings.distribute_colors_evenly,
            t!("random_generator.distribute_colors_evenly"),
        )
        .on_hover_text(t!("random_generator.distribute_colors_evenly_tip"));

        ui.checkbox(
            &mut self.settings.random_palette,
            t!("random_generator.random_palette"),
        )
        .on_hover_text(t!("random_generator.random_palette_tip"));
    }

    fn render_symmetry_section(&mut self, ui: &mut egui::Ui) {
        // Symmetry type selection
        let current_type = match self.settings.symmetry {
            SymmetryType::None => 0,
            SymmetryType::BilateralHorizontal => 1,
            SymmetryType::BilateralVertical => 2,
            SymmetryType::Rotational(_) => 3,
            SymmetryType::Dihedral(_) => 4,
        };

        let symmetry_names = ["none", "bilateral_h", "bilateral_v", "rotational", "dihedral"].map(|n| format!("random_generator.symmetry_{n}"));

        let mut selected = current_type;
        egui::ComboBox::from_label(t!("random_generator.symmetry_type"))
            .selected_text(t!(symmetry_names[selected].as_str()))
            .show_ui(ui, |ui| {
                for (i, name) in symmetry_names.iter().enumerate() {
                    if super::choice(ui, selected == i, t!(name.as_str()), &format!("{name}_tip")).clicked() {
                        selected = i;
                    }
                }
            });

        // Update symmetry type if changed
        if selected != current_type {
            self.settings.symmetry = match selected {
                0 => SymmetryType::None,
                1 => SymmetryType::BilateralHorizontal,
                2 => SymmetryType::BilateralVertical,
                3 => SymmetryType::Rotational(self.symmetry_order),
                4 => SymmetryType::Dihedral(self.symmetry_order),
                _ => SymmetryType::None,
            };
        }

        // Show order control for rotational/dihedral
        if matches!(self.settings.symmetry, SymmetryType::Rotational(_) | SymmetryType::Dihedral(_)) {
            ui.horizontal(|ui| {
                ui.label(t!("random_generator.symmetry_order"));
                if ui.add(super::VkbDragValue::new(&mut self.symmetry_order)
                    .range(2..=12)
                    .speed(0.1))
                    .on_hover_text(t!("random_generator.symmetry_order_tip"))
                    .changed()
                {
                    // Update the symmetry with new order
                    self.settings.symmetry = match self.settings.symmetry {
                        SymmetryType::Rotational(_) => SymmetryType::Rotational(self.symmetry_order),
                        SymmetryType::Dihedral(_) => SymmetryType::Dihedral(self.symmetry_order),
                        other => other,
                    };
                }
            });

            // Show how many transforms will be added
            let count = self.settings.symmetry.transform_count();
            ui.label(t!("random_generator.symmetry_transforms_added", count = count));
        }
    }

    fn render_3d_section(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(
            &mut self.settings.enable_3d,
            t!("random_generator.enable_3d"),
        )
        .on_hover_text(t!("random_generator.enable_3d_tip"));

        if self.settings.enable_3d {
            ui.checkbox(
                &mut self.settings.include_3d_variations,
                t!("random_generator.include_3d_variations"),
            )
            .on_hover_text(t!("random_generator.include_3d_variations_tip"));

            range_row(ui, "perspective", &mut self.settings.perspective_min, &mut self.settings.perspective_max, 0.0..=10.0, 0.1, 1);
        }
    }
}

/// A row of a lowest and a highest value, `random_generator.<key>` its label
/// and `<key>_tip` what it is.
fn range_row<N: egui::emath::Numeric>(ui: &mut egui::Ui, key: &str, min: &mut N, max: &mut N, range: std::ops::RangeInclusive<N>, speed: f64, decimals: usize) {
    let tip = t!(format!("random_generator.{key}_tip").as_str());
    ui.horizontal(|ui| {
        ui.label(t!(format!("random_generator.{key}").as_str())).on_hover_text(tip.as_ref());
        ui.add(super::VkbDragValue::new(min).range(range.clone()).speed(speed).fixed_decimals(decimals)).on_hover_text(tip.as_ref());
        ui.label(t!("random_generator.to"));
        ui.add(super::VkbDragValue::new(max).range(range).speed(speed).fixed_decimals(decimals)).on_hover_text(tip.as_ref());
    });
}
