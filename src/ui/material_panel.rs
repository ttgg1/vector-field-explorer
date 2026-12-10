//! The dedicated Materials panel and its draft/commit seam.
//!
//! The panel edits one [`MaterialScene`] draft. Only a valid edit is handed to
//! [`State::set_material_scene`], so the committed scene never sees a rejected
//! value and the last valid arrows stay on screen. The draft survives frames
//! without a hidden dirty flag: a rejected edit keeps both its text and the
//! actionable error.
//!
//! Warnings shown in the panel always come from the sampling that belongs to
//! the committed scene. A valid scene edit clears the cached sampling, so a
//! warning from a prior scene can never be presented as current.

use eframe::egui;

use crate::material::{
    MATERIAL_COINCIDENT_SLICE_FACTOR, MATERIAL_EXACT_HIT_FACTOR, MaterialCase, MaterialFamily,
    MaterialScene, MaterialView, material_applied, material_assumptions, material_family,
    material_warning,
};
use crate::plane::PlaneAxis;
use crate::ui::help_overlay::HelpRow;
use crate::viewmodel::State;

/// Summary of the material field views and the streamline safety boundary.
pub const MATERIALS_ONLY_NOTE: &str = "Applied is uniform and can be traced. Total and Response can jump at the material interface, so streamlines stay off there. Particles and click seeding are unavailable in Materials.";

/// A one-shot request from the panel to the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialPanelAction {
    /// Frame the whole domain through the shared view-command seam.
    Fit,
    /// Restore the default material scene and the default camera.
    Reset,
}

/// Panel-local state: the draft scene, the last rejected edit, and the
/// session-only disclosure state for Geometry, Other coefficients and
/// Assumptions/sampling/reset.
#[derive(Debug, Clone, Default)]
pub struct MaterialPanelState {
    pub draft: MaterialScene,
    pub error: Option<String>,
    pub advanced: bool,
    pub geometry_open: bool,
    pub other_coefficients_open: bool,
}

impl MaterialPanelState {
    /// Validate and hand the draft to the viewmodel. A rejected edit keeps the
    /// committed scene and the draft text, and records the actionable error.
    pub fn commit(&mut self, state: &mut State) -> bool {
        match state.set_material_scene(self.draft.clone()) {
            Ok(()) => {
                self.draft = state.material.clone();
                self.error = None;
                true
            }
            Err(_) => {
                self.error = state
                    .material_error
                    .clone()
                    .or_else(|| Some("Invalid material scene.".to_owned()));
                false
            }
        }
    }

    /// Refresh the draft from the committed scene. Called on mode entry, after
    /// Reset and after a persistence restore, never every frame, so a dirty
    /// draft is not overwritten while the user edits.
    pub fn sync_from(&mut self, state: &State) {
        self.draft = state.material.clone();
        self.error = None;
    }
}

/// Stable UI text for a case; the formula-bar summary and the viewport label use
/// the same names as the panel.
pub fn case_label(case: MaterialCase) -> &'static str {
    match case {
        MaterialCase::DielectricSphere => "Dielectric sphere",
        MaterialCase::DielectricBoundary => "Dielectric boundary",
        MaterialCase::PermeableSphere => "Permeable sphere",
        MaterialCase::PermeableBoundary => "Permeable boundary",
    }
}

/// Stable UI text for a view.
pub fn view_label(view: MaterialView) -> &'static str {
    match view {
        MaterialView::Total => "Total",
        MaterialView::Applied => "Applied",
        MaterialView::Response => "Response",
    }
}

/// `E` for electric cases, `B` for magnetic cases.
pub fn family_symbol(case: MaterialCase) -> &'static str {
    match material_family(case) {
        MaterialFamily::Electric => "E",
        MaterialFamily::Magnetic => "B",
    }
}

/// The exact display unit for the applied field family.
pub fn family_unit(case: MaterialCase) -> &'static str {
    match material_family(case) {
        MaterialFamily::Electric => "V/m",
        MaterialFamily::Magnetic => "T",
    }
}

/// Draw the Materials panel. `compact` applies the same finger-sized row floor
/// as the other compact sheets; wide keeps ordinary panel spacing. The caller
/// applies the returned action after the panel has finished painting.
pub fn show(
    ui: &mut egui::Ui,
    panel: &mut MaterialPanelState,
    state: &mut State,
    compact: bool,
) -> Option<MaterialPanelAction> {
    if compact {
        ui.spacing_mut().interact_size.y = crate::ui::layout::COMPACT_ROW_HEIGHT;
        ui.spacing_mut().item_spacing.y = crate::ui::layout::COMPACT_ITEM_SPACING;
    }

    let mut commit_now = false;
    let mut action = None;

    ui.heading("Materials");

    ui.label("Case");
    ui.horizontal_wrapped(|ui| {
        for case in [
            MaterialCase::DielectricSphere,
            MaterialCase::DielectricBoundary,
            MaterialCase::PermeableSphere,
            MaterialCase::PermeableBoundary,
        ] {
            if ui
                .selectable_label(panel.draft.case == case, case_label(case))
                .clicked()
                && panel.draft.case != case
            {
                panel.draft.case = case;
                commit_now = true;
            }
        }
    });

    // A rejected draft error stays actionable until the next successful commit
    // or Reset; it is never replaced by a warning from another scene. It sits
    // beside the model inputs it rejected.
    if let Some(error) = panel.error.as_ref().or(state.material_error.as_ref()) {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }

    // The active family owns the above-the-fold coefficients. Both families keep
    // their values in the draft, so switching case never discards the other
    // family.
    let family = material_family(panel.draft.case);
    ui.label("Active model");
    ui.label(match family {
        MaterialFamily::Electric => "Active family: E (the material εr drives this case)",
        MaterialFamily::Magnetic => "Active family: B (the material μr drives this case)",
    });
    match family {
        MaterialFamily::Electric => {
            let (_, release) = drag_edit(
                ui,
                &mut panel.draft.background_epsilon_r,
                "Background εr",
                0.0,
                0.05,
            );
            commit_now |= release;
            let (_, release) = drag_edit(
                ui,
                &mut panel.draft.material_epsilon_r,
                "Material εr",
                0.0,
                0.05,
            );
            commit_now |= release;
        }
        MaterialFamily::Magnetic => {
            let (_, release) = drag_edit(
                ui,
                &mut panel.draft.background_mu_r,
                "Background μr",
                0.0,
                0.05,
            );
            commit_now |= release;
            let (_, release) =
                drag_edit(ui, &mut panel.draft.material_mu_r, "Material μr", 0.0, 0.05);
            commit_now |= release;
        }
    }

    let symbol = family_symbol(panel.draft.case);
    let unit = family_unit(panel.draft.case);
    ui.label(format!("Applied {symbol} ({unit})"));
    for (index, axis) in ["x", "y", "z"].into_iter().enumerate() {
        let (_, release) = drag_edit(
            ui,
            &mut panel.draft.applied[index],
            axis,
            f64::NEG_INFINITY,
            0.05,
        );
        commit_now |= release;
    }

    // Total, Applied and Response compare the committed model immediately below
    // its inputs. Response is the total minus the applied field, never a second
    // solve. Fit frames the same durable domain or plane.
    ui.label("Field view");
    ui.horizontal_wrapped(|ui| {
        for view in [
            MaterialView::Total,
            MaterialView::Applied,
            MaterialView::Response,
        ] {
            if ui
                .selectable_label(panel.draft.view == view, view_label(view))
                .clicked()
                && panel.draft.view != view
            {
                panel.draft.view = view;
                commit_now = true;
            }
        }
    });
    if ui
        .button("Fit")
        .on_hover_text("Frame the durable domain or the selected plane (F)")
        .clicked()
    {
        action = Some(MaterialPanelAction::Fit);
    }
    show_view_notices(ui, state);

    // Geometry is a disclosure so the model and its observable response stay
    // together. The compact summary keeps the active shape legible while closed.
    let mut geometry_open = panel.geometry_open;
    let response = egui::CollapsingHeader::new("Geometry")
        .id_salt(GEOMETRY_DISCLOSURE_ID)
        .open(Some(geometry_open))
        .show(ui, |ui| match panel.draft.case {
            MaterialCase::DielectricSphere | MaterialCase::PermeableSphere => {
                let (_, release) = drag_edit(ui, &mut panel.draft.radius, "Radius", 0.0, 0.05);
                commit_now |= release;
            }
            MaterialCase::DielectricBoundary | MaterialCase::PermeableBoundary => {
                ui.horizontal(|ui| {
                    ui.label("Interface axis");
                    for axis in PlaneAxis::ALL {
                        let label = axis.label().to_uppercase();
                        if ui
                            .selectable_label(panel.draft.interface_axis == axis, label)
                            .clicked()
                            && panel.draft.interface_axis != axis
                        {
                            panel.draft.interface_axis = axis;
                            commit_now = true;
                        }
                    }
                });
                let (_, release) =
                    drag_edit(ui, &mut panel.draft.interface_offset, "Offset", 0.0, 0.05);
                commit_now |= release;
            }
        });
    if response.header_response.clicked() {
        geometry_open = !geometry_open;
    }
    panel.geometry_open = geometry_open;
    if !geometry_open {
        ui.weak(geometry_summary(&panel.draft));
    }

    // The non-driving family and the shared object style stay reachable but do
    // not compete with the active model.
    let mut other_open = panel.other_coefficients_open;
    let response = egui::CollapsingHeader::new("Other coefficients & object style")
        .id_salt(OTHER_COEFFICIENTS_DISCLOSURE_ID)
        .open(Some(other_open))
        .show(ui, |ui| {
            ui.label(
                "These coefficients do not affect this case; they are preserved when you switch.",
            );
            match family {
                MaterialFamily::Electric => {
                    let (_, release) = drag_edit(
                        ui,
                        &mut panel.draft.background_mu_r,
                        "Background μr",
                        0.0,
                        0.05,
                    );
                    commit_now |= release;
                    let (_, release) =
                        drag_edit(ui, &mut panel.draft.material_mu_r, "Material μr", 0.0, 0.05);
                    commit_now |= release;
                }
                MaterialFamily::Magnetic => {
                    let (_, release) = drag_edit(
                        ui,
                        &mut panel.draft.background_epsilon_r,
                        "Background εr",
                        0.0,
                        0.05,
                    );
                    commit_now |= release;
                    let (_, release) = drag_edit(
                        ui,
                        &mut panel.draft.material_epsilon_r,
                        "Material εr",
                        0.0,
                        0.05,
                    );
                    commit_now |= release;
                }
            }
            crate::ui::object_style_control::show(ui, state);
        });
    if response.header_response.clicked() {
        other_open = !other_open;
    }
    panel.other_coefficients_open = other_open;

    // Assumptions, detailed counters and Reset are reference material, not the
    // primary model. Reset still routes through the unchanged action.
    let mut advanced = panel.advanced;
    let response = egui::CollapsingHeader::new("Assumptions, sampling & reset")
        .id_salt(ASSUMPTIONS_DISCLOSURE_ID)
        .open(Some(advanced))
        .show(ui, |ui| {
            if ui
                .button("Reset Materials section")
                .on_hover_text("Restore the default material scene and camera")
                .clicked()
            {
                panel.draft = MaterialScene::default();
                panel.error = None;
                action = Some(MaterialPanelAction::Reset);
            }
            ui.separator();
            show_advanced(ui, panel, state);
        });
    if response.header_response.clicked() {
        advanced = !advanced;
    }
    panel.advanced = advanced;

    if commit_now && action.is_none() {
        panel.commit(state);
    }
    action
}

/// Stable session-only disclosure ids. They identify UI state, never document
/// content, and survive ordinary frames without adding history entries.
const GEOMETRY_DISCLOSURE_ID: &str = "materials_geometry";
const OTHER_COEFFICIENTS_DISCLOSURE_ID: &str = "materials_other_coefficients";
const ASSUMPTIONS_DISCLOSURE_ID: &str = "materials_assumptions";

fn geometry_summary(scene: &MaterialScene) -> String {
    match scene.case {
        MaterialCase::DielectricSphere | MaterialCase::PermeableSphere => {
            format!("Radius {:.2}", scene.radius)
        }
        MaterialCase::DielectricBoundary | MaterialCase::PermeableBoundary => format!(
            "Interface {} · Offset {:.2}",
            scene.interface_axis.label().to_uppercase(),
            scene.interface_offset
        ),
    }
}

/// Interpretation-blocking notices from the committed scene, kept next to the
/// view controls. The detailed counters stay in the assumptions disclosure.
fn show_view_notices(ui: &mut egui::Ui, state: &State) {
    let Some(sampling) = state.material_sampling.as_ref() else {
        return;
    };
    let mut shown = Vec::new();
    if sampling.response_empty {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            crate::material::MATERIAL_RESPONSE_EMPTY_WARNING,
        );
        shown.push(crate::material::MATERIAL_RESPONSE_EMPTY_WARNING);
    }
    if sampling.omitted_interface > 0 {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            crate::material::MATERIAL_INTERFACE_WARNING,
        );
        shown.push(crate::material::MATERIAL_INTERFACE_WARNING);
    }
    if let Some(warning) = &sampling.warning {
        let extra = warning
            .split("; ")
            .filter(|part| !shown.contains(part))
            .collect::<Vec<_>>()
            .join("; ");
        if !extra.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, extra);
        }
    }
}

fn drag_edit(
    ui: &mut egui::Ui,
    value: &mut f64,
    label: &str,
    minimum: f64,
    speed: f64,
) -> (bool, bool) {
    let response = ui
        .horizontal(|ui| {
            ui.label(label);
            ui.add(
                egui::DragValue::new(value)
                    .speed(speed)
                    .range(minimum..=f64::INFINITY),
            )
        })
        .inner;
    let changed = response.changed();
    // Ordinary drag release and a text edit that loses focus commit once; a
    // frame never commits merely because a value exists.
    let release = response.drag_stopped()
        || response.lost_focus()
        || (changed && ui.input(|input| input.key_pressed(egui::Key::Enter)));
    (changed, release)
}

fn show_advanced(ui: &mut egui::Ui, panel: &MaterialPanelState, state: &State) {
    ui.label("Assumptions");
    ui.label(material_assumptions(panel.draft.case));
    ui.label(format!(
        "Exact-hit omission: {:.0e} × max(extent, 1). Coincident-slice detection: {:.0e} × max(domain extent, case extent, 1).",
        MATERIAL_EXACT_HIT_FACTOR, MATERIAL_COINCIDENT_SLICE_FACTOR
    ));

    match state.material_sampling.as_ref() {
        Some(sampling) => {
            ui.label("Status: sampled");
            ui.label(format!(
                "Omitted interface samples: {}",
                sampling.omitted_interface
            ));
            if sampling.response_empty {
                ui.label(crate::material::MATERIAL_RESPONSE_EMPTY_WARNING);
            }
            if let Some(warning) = &sampling.warning {
                ui.colored_label(ui.visuals().warn_fg_color, warning);
            }
        }
        None => {
            ui.label("Status: no material results sampled yet");
        }
    }

    ui.label(MATERIALS_ONLY_NOTE);
    ui.label(material_warning(panel.draft.case));
    ui.label("No general material solver");
}

/// Materials-mode help rows, shared by the Help window and tests. They state the
/// bounded model's assumptions, the applied/response split, the exact units and
/// the interface rule.
pub static MATERIAL_HELP_ROWS: &[HelpRow] = &[
    HelpRow {
        input: "Model",
        action: "homogeneous, linear, isotropic, nondispersive, nonconducting, quasistatic dielectric or permeable cases; one inclusion in an infinite homogeneous background",
    },
    HelpRow {
        input: "Scope",
        action: "four bounded analytic cases; no general solver and no arbitrary geometry",
    },
    HelpRow {
        input: "Applied / response",
        action: "the applied field is uniform at infinity; response is total minus applied, never a second independent solve",
    },
    HelpRow {
        input: "Units",
        action: "applied E is drawn in V/m and applied B in T; no generic display-unit conversion",
    },
    HelpRow {
        input: "Interface",
        action: "the field can be discontinuous at an interface; samples exactly on it are omitted and the omission is reported",
    },
    HelpRow {
        input: "Arrows only",
        action: "streamlines, particles and click seeding stay off in Materials",
    },
];

/// The Materials help rows, exposed for the Help window and tests.
pub fn material_help_rows() -> &'static [HelpRow] {
    MATERIAL_HELP_ROWS
}

/// One-line summary used by the formula bar. Kept here so the selector and the
/// panel cannot disagree about the selected case or view.
pub fn summary(state: &State) -> String {
    let scene = &state.material;
    let family = family_symbol(scene.case);
    let applied = material_applied(scene);
    format!(
        "{} · {} · applied {family} ({}) · [{:.2}, {:.2}, {:.2}]",
        case_label(scene.case),
        view_label(scene.view),
        family_unit(scene.case),
        applied.x,
        applied.y,
        applied.z
    )
}
