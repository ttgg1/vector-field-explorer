//! The Appearance panel (issue #84 slice A2b).
//!
//! Edits the six [`LayerId`] records and the two [`PhysicsFamily`] records in
//! [`crate::layer_style::LayerStyles`]. Every control copies the committed
//! record, changes exactly one field and hands it to
//! [`State::commit_layer_styles`], which validates atomically: a rejected value
//! leaves both the styles and the dirty flag untouched. The panel is live/raster
//! styling only — the SVG/vector export keeps the unstyled blueprint.

use eframe::egui;

use crate::appearance_profile::{AppearanceProfile, ProfileDocument, builtins};
use crate::color_ramp::Rgb;
use crate::layer_style::{
    LayerId, LayerStyles, MAX_WIDTH_MULTIPLIER, MIN_WIDTH_MULTIPLIER, PhysicsFamily,
    ResolvedLayerStyle,
};
use crate::profile_library::ProfileLibrary;
use crate::view_orientation::UpAxis;
use crate::viewmodel::State;

/// One field edit the panel can request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppearanceEdit {
    /// Set or clear one layer's opacity multiplier.
    LayerOpacity(LayerId, Option<f32>),
    /// Set or clear one layer's width multiplier.
    LayerWidth(LayerId, Option<f32>),
    /// Set or clear one family's opacity multiplier.
    FamilyOpacity(PhysicsFamily, Option<f32>),
    /// Set or clear one family's width multiplier.
    FamilyWidth(PhysicsFamily, Option<f32>),
    /// Set or clear one family's fixed-colour override.
    FamilyColor(PhysicsFamily, Option<Rgb>),
}

/// The index of `layer` in [`LayerId::ALL`] and [`LayerStyles::layers`].
fn layer_index(layer: LayerId) -> usize {
    LayerId::ALL
        .iter()
        .position(|candidate| *candidate == layer)
        .expect("every layer is listed in LayerId::ALL")
}

/// The index of `family` in [`PhysicsFamily::ALL`] and [`LayerStyles::families`].
fn family_index(family: PhysicsFamily) -> usize {
    PhysicsFamily::ALL
        .iter()
        .position(|candidate| *candidate == family)
        .expect("every family is listed in PhysicsFamily::ALL")
}

/// The effective family fallback: global baseline plus that family only. Layer
/// overrides are deliberately excluded, so the family row shows and seeds what
/// an unset layer field would fall back to. [`LayerStyles::resolve`] still
/// applies the layer over the family for the actual drawable precedence.
pub fn resolve_family(styles: &LayerStyles, family: PhysicsFamily) -> ResolvedLayerStyle {
    let overrides = styles.families[family_index(family)];
    ResolvedLayerStyle {
        opacity: overrides.opacity.unwrap_or(1.0),
        width: overrides.width.unwrap_or(1.0),
        color: overrides.color,
    }
}

/// Apply one edit through [`State::commit_layer_styles`]. The whole record is
/// validated, so an invalid direct write is rejected with a message and leaves
/// the committed styles untouched.
pub fn apply_edit(state: &mut State, edit: AppearanceEdit) -> Result<(), String> {
    let mut styles = *state.layer_styles();
    match edit {
        AppearanceEdit::LayerOpacity(layer, value) => {
            styles.layers[layer_index(layer)].opacity = value;
        }
        AppearanceEdit::LayerWidth(layer, value) => {
            styles.layers[layer_index(layer)].width = value;
        }
        AppearanceEdit::FamilyOpacity(family, value) => {
            styles.families[family_index(family)].opacity = value;
        }
        AppearanceEdit::FamilyWidth(family, value) => {
            styles.families[family_index(family)].width = value;
        }
        AppearanceEdit::FamilyColor(family, value) => {
            styles.families[family_index(family)].color = value;
        }
    }
    state.commit_layer_styles(styles)
}

/// Restore every layer and family override to neutral through the same
/// validating commit seam.
pub fn reset_all(state: &mut State) -> Result<(), String> {
    state.commit_layer_styles(LayerStyles::default())
}

/// Which inspector group is showing. Session-only: changing it applies no edit
/// and is never persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum AppearanceGroup {
    #[default]
    Layers,
    PhysicsFamilies,
}

/// Panel-local state: the last rejected edit or profile action, the success
/// message, the session-only profile drafts, and the inspector selection.
#[derive(Debug, Clone)]
pub struct AppearancePanelState {
    pub error: Option<String>,
    /// The last successful profile action, painted in a weak colour.
    pub message: Option<String>,
    /// The save-current name draft.
    pub profile_name: String,
    /// The import draft.
    pub import_text: String,
    /// The cached portable export, recomputed after every user-library mutation
    /// and when the user clicks Export.
    pub export_text: String,
    /// The name awaiting the second delete click.
    pub pending_delete: Option<String>,
    /// The profile selected in the dropdown. Session-only: choosing an entry
    /// never applies it; only the Apply button does.
    pub selected_profile: Option<String>,
    /// The inspector group currently shown.
    group: AppearanceGroup,
    /// The last layer inspected in the Layers group.
    selected_layer: LayerId,
    /// The last family inspected in the Physics families group.
    selected_family: PhysicsFamily,
}

impl Default for AppearancePanelState {
    fn default() -> Self {
        Self {
            error: None,
            message: None,
            profile_name: String::new(),
            import_text: String::new(),
            export_text: String::new(),
            pending_delete: None,
            selected_profile: None,
            group: AppearanceGroup::Layers,
            selected_layer: LayerId::Arrows,
            selected_family: PhysicsFamily::Electric,
        }
    }
}

impl AppearancePanelState {
    /// Apply one edit through the panel's own commit path, recording any
    /// validation error inline. The real controls call this for every change.
    pub fn apply(&mut self, state: &mut State, edit: AppearanceEdit) {
        match apply_edit(state, edit) {
            Ok(()) => self.error = None,
            Err(error) => self.fail(error),
        }
    }

    /// Apply one profile through [`AppearanceProfile::apply`], recording a
    /// success message or the rejection inline.
    pub fn apply_profile(&mut self, state: &mut State, profile: &AppearanceProfile) {
        match profile.apply(state) {
            Ok(()) => self.succeed(format!("Applied {}", profile.name)),
            Err(error) => self.fail(error),
        }
    }

    /// Draw the panel body. `compact` raises the row height to the shared
    /// finger-sized floor used by the compact bottom sheet.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut State,
        profiles: &mut ProfileLibrary,
        compact: bool,
    ) {
        if compact {
            ui.spacing_mut().interact_size.y = crate::ui::layout::COMPACT_ROW_HEIGHT;
            ui.spacing_mut().item_spacing.y = crate::ui::layout::COMPACT_ITEM_SPACING;
        }

        ui.heading("Appearance");
        ui.label(
            "Styling affects the live and raster-rendered view only. \
             SVG/vector exports keep the unstyled blueprint.",
        );
        if let Some(error) = self.error.as_ref() {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if let Some(message) = self.message.as_ref() {
            ui.weak(message);
        }

        self.inspector(ui, state);

        ui.add_space(4.0);
        egui::CollapsingHeader::new("Profiles")
            .default_open(false)
            .show(ui, |ui| self.profile_section(ui, state, profiles));

        egui::CollapsingHeader::new("Viewport")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Up axis");
                    egui::ComboBox::from_id_salt("appearance_up_axis")
                        .selected_text(state.up_axis.label())
                        .show_ui(ui, |ui| {
                            for axis in UpAxis::ALL {
                                ui.selectable_value(&mut state.up_axis, axis, axis.label());
                            }
                        });
                });
                ui.weak(
                    "Changes only how the view is drawn; coordinates and saved scenes are \
                     unchanged.",
                );
            });

        egui::CollapsingHeader::new("Reset overrides")
            .default_open(false)
            .show(ui, |ui| {
                ui.weak(
                    "Clears every layer and family style override. Field inputs, the up axis \
                     and the app theme are unchanged.",
                );
                if ui
                    .button("Reset all")
                    .on_hover_text("Restore every layer and family override to neutral")
                    .clicked()
                {
                    self.error = reset_all(state).err();
                }
            });
    }

    /// One inspector: choose a group, choose an item in it, and edit only that
    /// item's row. Both group selections are session-only.
    fn inspector(&mut self, ui: &mut egui::Ui, state: &mut State) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.group, AppearanceGroup::Layers, "Layers");
            ui.selectable_value(
                &mut self.group,
                AppearanceGroup::PhysicsFamilies,
                "Physics families",
            );
        });

        match self.group {
            AppearanceGroup::Layers => {
                // LayerId is exhaustive, so the remembered selection can never
                // reference a row that no longer exists.
                let layer = self.selected_layer;
                ui.horizontal_wrapped(|ui| {
                    ui.label("Layer");
                    egui::ComboBox::from_id_salt("appearance_layer_item")
                        .selected_text(layer.label())
                        .show_ui(ui, |ui| {
                            for candidate in LayerId::ALL {
                                ui.selectable_value(
                                    &mut self.selected_layer,
                                    candidate,
                                    candidate.label(),
                                );
                            }
                        });
                });
                self.layer_row(ui, state, self.selected_layer);
            }
            AppearanceGroup::PhysicsFamilies => {
                let family = self.selected_family;
                ui.horizontal_wrapped(|ui| {
                    ui.label("Family");
                    egui::ComboBox::from_id_salt("appearance_family_item")
                        .selected_text(family.label())
                        .show_ui(ui, |ui| {
                            for candidate in PhysicsFamily::ALL {
                                ui.selectable_value(
                                    &mut self.selected_family,
                                    candidate,
                                    candidate.label(),
                                );
                            }
                        });
                });
                self.family_row(ui, state, self.selected_family);
            }
        }
    }

    fn profile_section(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut State,
        profiles: &mut ProfileLibrary,
    ) {
        ui.weak(
            "Preset colours are teaching approximations inspired by seaborn and popular \
             editor themes, not byte-exact reproductions.",
        );

        let shipped = builtins();
        let builtin_count = shipped.len();
        let all = profiles.all();
        // A selection can vanish when the user deletes it or an import replaces
        // the user library; fall back to no selection instead of panicking.
        if self
            .selected_profile
            .as_ref()
            .is_some_and(|name| !all.iter().any(|profile| &profile.name == name))
        {
            self.selected_profile = None;
        }

        egui::ComboBox::from_id_salt("appearance_profile")
            .selected_text(
                self.selected_profile
                    .as_deref()
                    .unwrap_or("Select a profile"),
            )
            .show_ui(ui, |ui| {
                for profile in &all {
                    ui.selectable_value(
                        &mut self.selected_profile,
                        Some(profile.name.clone()),
                        &profile.name,
                    );
                }
            });

        let selected = self
            .selected_profile
            .as_ref()
            .and_then(|name| all.iter().find(|profile| &profile.name == name))
            .cloned();
        let selected_is_user = selected.as_ref().is_some_and(|profile| {
            all.iter()
                .position(|candidate| candidate.name == profile.name)
                .is_some_and(|index| index >= builtin_count)
        });

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(selected.is_some(), egui::Button::new("Apply"))
                .on_hover_text("Apply the selected appearance profile")
                .clicked()
                && let Some(profile) = selected.as_ref()
            {
                self.apply_profile(state, profile);
                if self.error.is_none() {
                    self.pending_delete = None;
                }
            }
            let delete_label = match (self.pending_delete.as_deref(), selected.as_ref()) {
                (Some(pending), Some(profile)) if pending == profile.name => "Confirm delete",
                _ => "Delete",
            };
            if ui
                .add_enabled(selected_is_user, egui::Button::new(delete_label))
                .on_hover_text("Delete the selected user profile")
                .clicked()
                && let Some(profile) = selected.as_ref()
            {
                self.delete_profile(profiles, &profile.name);
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Name");
            ui.add(
                egui::TextEdit::singleline(&mut self.profile_name)
                    .hint_text("Profile name")
                    .desired_width(180.0),
            );
        });
        if ui.button("Save current appearance").clicked() {
            self.save_current(state, profiles);
        }

        ui.horizontal_wrapped(|ui| {
            if ui.button("Export text").clicked() {
                self.sync_export(profiles);
            }
            let can_copy = !self.export_text.is_empty();
            if ui
                .add_enabled(can_copy, egui::Button::new("Copy"))
                .on_hover_text("Copy the profile document")
                .clicked()
            {
                let text = self.export_text.clone();
                ui.ctx().copy_text(text);
                self.succeed("Copied profile text".to_owned());
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.export_text)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .interactive(false),
        );

        ui.label("Import profiles");
        ui.add(
            egui::TextEdit::multiline(&mut self.import_text)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .hint_text("Paste a profile document"),
        );
        if ui.button("Apply text").clicked() {
            self.import_profiles(profiles);
        }
    }

    fn save_current(&mut self, state: &State, profiles: &mut ProfileLibrary) {
        let name = self.profile_name.trim().to_owned();
        if name.is_empty() {
            self.fail("enter a profile name before saving".to_owned());
            return;
        }
        if builtins().iter().any(|builtin| builtin.name == name) {
            self.fail(format!(
                "profile name {name:?} is built in and cannot be overwritten"
            ));
            return;
        }

        let replaces = profiles.user().iter().any(|profile| profile.name == name);
        let profile = AppearanceProfile::capture(name.clone(), state);
        match profiles.upsert(profile) {
            Ok(()) => {
                self.profile_name.clear();
                self.pending_delete = None;
                self.sync_export(profiles);
                let action = if replaces { "Replaced" } else { "Saved" };
                self.succeed(format!("{action} profile {name}"));
            }
            Err(error) => self.fail(error),
        }
    }

    fn delete_profile(&mut self, profiles: &mut ProfileLibrary, name: &str) {
        if self.pending_delete.as_deref() != Some(name) {
            self.pending_delete = Some(name.to_owned());
            self.succeed(format!("Click Delete again to remove {name}"));
            return;
        }

        self.pending_delete = None;
        if profiles.remove(name) {
            self.sync_export(profiles);
            self.succeed(format!("Deleted profile {name}"));
        } else {
            self.fail(format!("profile {name} was not found"));
        }
    }

    fn import_profiles(&mut self, profiles: &mut ProfileLibrary) {
        let before = profiles.len();
        match profiles.import_text(&self.import_text) {
            Ok(after) => {
                self.pending_delete = None;
                self.sync_export(profiles);
                let added = after.saturating_sub(before);
                let message = match added {
                    0 if ProfileDocument::from_json(&self.import_text)
                        .is_ok_and(|document| document.profiles.is_empty()) =>
                    {
                        "Nothing to import".to_owned()
                    }
                    0 => "Import replaced existing user profiles; no new profiles imported"
                        .to_owned(),
                    1 => "Imported 1 new user profile".to_owned(),
                    count => format!("Imported {count} new user profiles"),
                };
                self.succeed(message);
            }
            Err(error) => self.fail(error),
        }
    }

    /// Recompute the cached portable export. Every user-library mutation and the
    /// Export click call this one helper, so no revision bookkeeping is needed.
    fn sync_export(&mut self, profiles: &ProfileLibrary) {
        self.export_text = export_buffer(profiles);
    }

    fn succeed(&mut self, message: String) {
        self.error = None;
        self.message = Some(message);
    }

    fn fail(&mut self, error: String) {
        self.error = Some(error);
        self.message = None;
    }

    fn layer_row(&mut self, ui: &mut egui::Ui, state: &mut State, layer: LayerId) {
        let slot = layer_index(layer);
        let overrides = state.layer_styles().layers[slot];
        let resolved = state.layer_styles().resolve(layer, None);

        ui.group(|ui| {
            ui.label(egui::RichText::new(layer.label()).strong());
            let mut opacity = overrides.opacity.unwrap_or(resolved.opacity);
            ui.horizontal_wrapped(|ui| {
                ui.label("Opacity");
                if ui
                    .add(egui::Slider::new(&mut opacity, 0.0..=1.0).max_decimals(2))
                    .changed()
                {
                    self.apply(state, AppearanceEdit::LayerOpacity(layer, Some(opacity)));
                }
                if ui
                    .small_button("Default")
                    .on_hover_text("Clear the opacity override and inherit the fallback")
                    .clicked()
                {
                    self.apply(state, AppearanceEdit::LayerOpacity(layer, None));
                }
                ui.weak(fallback_label(overrides.opacity, resolved.opacity, 2));
            });

            let mut width = overrides.width.unwrap_or(resolved.width);
            ui.horizontal_wrapped(|ui| {
                ui.label("Width");
                if ui
                    .add(
                        egui::Slider::new(&mut width, MIN_WIDTH_MULTIPLIER..=MAX_WIDTH_MULTIPLIER)
                            .max_decimals(2),
                    )
                    .changed()
                {
                    self.apply(state, AppearanceEdit::LayerWidth(layer, Some(width)));
                }
                if ui
                    .small_button("Default")
                    .on_hover_text("Clear the width override and inherit the fallback")
                    .clicked()
                {
                    self.apply(state, AppearanceEdit::LayerWidth(layer, None));
                }
                ui.weak(fallback_label(overrides.width, resolved.width, 2));
            });
        });
    }

    fn family_row(&mut self, ui: &mut egui::Ui, state: &mut State, family: PhysicsFamily) {
        let slot = family_index(family);
        let overrides = state.layer_styles().families[slot];
        let resolved = resolve_family(state.layer_styles(), family);

        ui.group(|ui| {
            ui.label(egui::RichText::new(family.label()).strong());
            let mut opacity = overrides.opacity.unwrap_or(resolved.opacity);
            ui.horizontal_wrapped(|ui| {
                ui.label("Opacity");
                if ui
                    .add(egui::Slider::new(&mut opacity, 0.0..=1.0).max_decimals(2))
                    .changed()
                {
                    self.apply(state, AppearanceEdit::FamilyOpacity(family, Some(opacity)));
                }
                if ui
                    .small_button("Default")
                    .on_hover_text("Clear the opacity override and inherit the fallback")
                    .clicked()
                {
                    self.apply(state, AppearanceEdit::FamilyOpacity(family, None));
                }
                ui.weak(fallback_label(overrides.opacity, resolved.opacity, 2));
            });

            let mut width = overrides.width.unwrap_or(resolved.width);
            ui.horizontal_wrapped(|ui| {
                ui.label("Width");
                if ui
                    .add(
                        egui::Slider::new(&mut width, MIN_WIDTH_MULTIPLIER..=MAX_WIDTH_MULTIPLIER)
                            .max_decimals(2),
                    )
                    .changed()
                {
                    self.apply(state, AppearanceEdit::FamilyWidth(family, Some(width)));
                }
                if ui
                    .small_button("Default")
                    .on_hover_text("Clear the width override and inherit the fallback")
                    .clicked()
                {
                    self.apply(state, AppearanceEdit::FamilyWidth(family, None));
                }
                ui.weak(fallback_label(overrides.width, resolved.width, 2));
            });

            let seed = overrides.color.unwrap_or(Rgb([128, 128, 128]));
            let mut srgba = egui::Color32::from_rgb(seed.0[0], seed.0[1], seed.0[2]);
            ui.horizontal_wrapped(|ui| {
                ui.label("Colour");
                if ui.color_edit_button_srgba(&mut srgba).changed() {
                    let [r, g, b, _] = srgba.to_array();
                    let picked = Rgb([r, g, b]);
                    // An alpha-only change must not turn the seed grey into an
                    // explicit fixed-colour override.
                    if picked != seed || overrides.color.is_some() {
                        self.apply(state, AppearanceEdit::FamilyColor(family, Some(picked)));
                    }
                }
                if ui
                    .small_button("Default")
                    .on_hover_text("Clear the fixed colour and keep the drawable's or map's colour")
                    .clicked()
                {
                    self.apply(state, AppearanceEdit::FamilyColor(family, None));
                }
                let effective = match overrides.color {
                    Some(color) => format!(
                        "Override (#{:02x}{:02x}{:02x})",
                        color.0[0], color.0[1], color.0[2]
                    ),
                    None => "Inherited (drawable or colour map)".to_owned(),
                };
                ui.weak(effective);
            });
        });
    }
}

/// The portable buffer for a library: an empty user library exports as an empty
/// buffer so Copy stays disabled, otherwise the compact document text.
fn export_buffer(profiles: &ProfileLibrary) -> String {
    if profiles.is_empty() {
        String::new()
    } else {
        profiles.export_text()
    }
}

/// The trailing readout: an explicit override, or the effective inherited
/// fallback when the field is unset.
fn fallback_label(current: Option<f32>, fallback: f32, decimals: usize) -> String {
    match current {
        Some(value) => format!("Override ({value:.decimals$})"),
        None => format!("Inherited ({fallback:.decimals$})"),
    }
}
