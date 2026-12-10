//! Floating view of committed vector formulas and typed ODE derivatives.
//!
//! Vector formulas use committed parameters and clock time, and each component
//! is rendered through [`crate::ui::math_view::paint_tex_or_linear`]. Typed ODE
//! equations come from the solved scene and retain their integration variables.
//! Dragging, viewport clamping and placement use [`crate::ui::viewport_panel`].

use eframe::egui::{self, Context, InnerResponse, Pos2, Rect, Ui};

use crate::material::{
    material_assumptions, material_family, MaterialCase, MaterialFamily, MaterialScene,
};
use crate::maxwell::{
    maxwell_assumptions, maxwell_family, MaxwellCase, MaxwellFamily, MaxwellScene,
    MAXWELL_BEM_PENDING_WARNING,
};
use crate::source_scene::{FieldMode, SourceDisplay, SourceScene};
use crate::sources::SourceKind;
use crate::ui::viewport_panel::ViewportPanelState;
use crate::viewmodel::{State, MAX_DOMAIN_EXTENT};

/// Accessible label of the control that opens the panel.
pub const TOGGLE_SHOW: &str = "Show typeset formula";
/// Accessible label of the control that closes the panel.
pub const TOGGLE_HIDE: &str = "Hide typeset formula";
/// Panel heading; also the accessible name of the floating area.
pub const PANEL_TITLE: &str = "Typeset formula";
const CLOSE_LABEL: &str = "Close typeset formula";
const RESET_LABEL: &str = "Reset position";
const NOTE: &str = "Active formula - committed values substituted";
/// Caption for a stored Formula shown separately from a non-Formula model.
pub const NOTE_NON_FORMULA: &str = "Inactive Formula reference";
const FALLBACK_LABEL: &str = "linear fallback";
const MAX_SOURCE_FORMULA_BYTES: usize = 1_000_000;
const SOURCE_FORMULA_RANGE_ERROR: &str =
    "Formula transfer unavailable: the finite line snapshot exceeds Formula's expression range.";
const FINITE_LINE_NUMERIC_RANGE_ERROR: &str = "Formula transfer unavailable: finite-line values exceed Formula's safe numeric envelope (maximum centre-to-view displacement per axis 1e24, length 1e-24 to 1e100, softening 1e-12 to 1e24, and absolute charge per length per softening at most 1e35 per enabled line divided by the enabled line count; charge density must be representable).";
const CHARGED_RING_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: the Formula editor cannot represent a bound integral for this exact charged-ring field; no approximation is offered.";
const CHARGED_DISC_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: the Formula editor cannot represent the full bound integral for this exact charged-disc field; no approximation is offered.";
const CURRENT_LOOP_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: the Formula editor cannot represent the bound integral for this exact softened current-loop field; no approximation is offered.";
const SOLID_SPHERE_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: the Formula editor cannot represent the bound volume integral for this exact softened solid-sphere field; no approximation is offered.";
const SOLENOID_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: the Formula editor cannot represent the bound integral for this exact softened continuous-winding field; no approximation is offered.";
const STATIC_MAXWELL_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: Formula evaluation cannot preserve the Maxwell evaluator's scale-aware unavailable results at ideal interfaces and singularities; a Formula may produce a numeric or non-finite result there instead. No approximation is offered.";
const CONDUCTOR_2D_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: Conductor2D is a numerical boundary-element field with no closed-form equation in this slice.";
const MATERIAL_FORMULA_UNAVAILABLE: &str = "Formula transfer unavailable: Formula cannot preserve this piecewise/interface-discontinuous analytic field or its scale-aware unavailable result at the interface; no approximation is offered.";

/// Session-only panel state: nothing here enters the scene or settings envelope.
#[derive(Debug, Clone, Default)]
pub struct FormulaTypesetPanelState {
    pub open: bool,
    pub placement: ViewportPanelState,
}

impl FormulaTypesetPanelState {
    /// Top-left of the panel before any drag, inset from the viewport's top
    /// right so the edit field and viewport controls stay clear.
    pub fn default_position(&self, viewport: Rect) -> Pos2 {
        let width = (viewport.width() * 0.42).clamp(180.0, 380.0);
        Pos2::new(viewport.right() - width - 12.0, viewport.top() + 12.0)
    }

    /// Restore the default placement on the next frame.
    pub fn reset_position(&mut self) {
        self.placement.reset();
    }

    /// Dismiss the panel without touching its placement.
    pub fn dismiss(&mut self) {
        self.open = false;
    }
}

/// The control in the formula-bar area. It never replaces the text editor.
pub fn toggle_button(ui: &mut Ui, panel: &mut FormulaTypesetPanelState) {
    let label = if panel.open { TOGGLE_HIDE } else { TOGGLE_SHOW };
    if ui
        .button(label)
        .on_hover_text("Show the active formula as typeset math in a floating panel")
        .clicked()
    {
        panel.open = !panel.open;
    }
}

/// The Controls preference for the viewport equation panel. Scalar Plot mode
/// leaves the saved preference intact and explains why it cannot take effect.
pub fn controls_toggle(ui: &mut Ui, panel: &mut FormulaTypesetPanelState, available: bool) {
    if available {
        ui.checkbox(&mut panel.open, "Show equation");
    } else {
        ui.label("Show equation unavailable for scalar Plot; return to Vector field to show it.");
    }
}

/// Split a vector formula into components at top-level commas. Nested argument
/// lists are kept intact; this is grouping, not expression parsing.
fn components(text: &str) -> Vec<String> {
    let text = unwrap_vector(text.trim());
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0i32;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(text[start..index].trim().to_owned());
                start = index + ch.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(text[start..].trim().to_owned());
    parts
}

/// Remove a single outer pair only when it encloses a vector.
fn unwrap_vector(text: &str) -> &str {
    let Some(inner) = text
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'))
    else {
        return text;
    };
    let mut depth = 0;
    let mut has_separator = false;
    for ch in inner.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth == 0 => return text,
            ')' => depth -= 1,
            ',' if depth == 0 => has_separator = true,
            _ => {}
        }
    }
    if depth == 0 && has_separator {
        inner
    } else {
        text
    }
}

/// Commit the live substitutions into the displayed formula: parameter names
/// and `t` become their current numeric values. This is a bounded token walk,
/// not an expression parser; the arithmetic and TeX still come from the shipped
/// CAS seam.
pub fn composed_formula(text: &str, state: &State) -> Vec<String> {
    // Longest names first so a parameter `a` cannot consume the start of `alpha`.
    let mut names: Vec<(String, String)> = state
        .parameters
        .entries
        .iter()
        .filter(|entry| !entry.name.is_empty() && entry.value.is_finite())
        .map(|entry| (entry.name.clone(), format_number(entry.value)))
        .collect();
    names.push(("t".into(), format_number(f64::from(state.time))));
    names.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));

    components(text)
        .into_iter()
        .map(|part| substitute(&part, &names))
        .collect()
}

/// Replace whole identifier tokens with their committed numeric values.
fn substitute(text: &str, names: &[(String, String)]) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at].is_ascii_alphabetic() || bytes[at] == b'_' {
            let start = at;
            while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                at += 1;
            }
            let token = &text[start..at];
            if let Some((_, value)) = names.iter().find(|(name, _)| name == token) {
                out.push_str(value);
            } else {
                out.push_str(token);
            }
        } else {
            let ch = text[at..].chars().next().expect("a byte remains");
            out.push(ch);
            at += ch.len_utf8();
        }
    }
    out
}

/// A committed value rendered exactly as the field evaluator substitutes it.
///
/// Finding F2: the previous `format!("{value:.4}")` collapsed small non-zero
/// values (|value| < 0.00005) to `0` and disagreed with `field.rs`'s
/// `format!("{value}")` at the substitution seam. The NOTE claims committed
/// values are substituted, so we must use the same full-precision rendering as
/// the evaluator rather than assert an exactness that is not there.
fn format_number(value: f64) -> String {
    format!("{value}")
}

fn show_ode_equation(ui: &mut Ui, state: &State, body_height: f32) -> Option<String> {
    let scene = &state.ode;
    if scene.source == crate::ode::OdeSource::CurrentField {
        // A displayed equation or Formula transfer would imply a time
        // correspondence the solver does not have: ODE integrates the live
        // field over solver-local time, while Formula uses shared playback time.
        let dimension = state.field.dimension;
        let summary = crate::ui::sidebar::domain_summary(&state.domain, dimension >= 3);
        egui::ScrollArea::vertical()
            .max_height(body_height)
            .show(ui, |ui| {
                ui.label(format!(
                    "Right-hand side: the live Formula field, {dimension}D over its durable domain {summary}."
                ));
                ui.weak(
                    "ODE integrates this field at solver-local time. Formula uses shared playback time, so no equation or Open in Formula transfer is offered.",
                );
                if !state.parse_error.is_empty() && state.ode_solution.is_some() {
                    ui.label(
                        "The current Formula text is invalid; the trajectory comes from the last valid solve. The rejected text is not shown and no linear fallback is used.",
                    );
                } else if state.ode_error.is_some() && state.ode_solution.is_some() {
                    // The text parses, but the live field cannot be integrated
                    // (for example, a 3D Formula with a 2D Current-field scene).
                    ui.label("The trajectory comes from the last valid solve.");
                }
            });
        return None;
    }
    let (title, trajectory_status) = match (state.ode_solution.is_some(), state.ode_error.is_some())
    {
        (true, false) => (
            "Live ODE RHS",
            "The solver integrates these derivatives to produce the trajectory.",
        ),
        (true, true) => (
            "Last committed ODE RHS",
            "The trajectory comes from the last valid solve.",
        ),
        (false, false) => ("Committed ODE RHS", "No solved trajectory is available."),
        (false, true) => (
            "Committed ODE RHS",
            "Trajectory unavailable. The ODE workbench reports an error.",
        ),
    };
    ui.label(format!("{title} · {}D", scene.dimension));
    ui.weak(trajectory_status);
    ui.weak("Here t is integration time.");
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .show(ui, |ui| {
            for (axis, rhs) in ["x", "y", "z"]
                .into_iter()
                .zip(&scene.equations)
                .take(scene.dimension)
            {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("d{axis}/dt = {rhs}")).monospace(),
                    )
                    .wrap()
                    .selectable(true),
                );
            }
        });
    let equations = scene.equations.get(..scene.dimension)?;
    let formula = format!("({})", equations.join(", "));
    // Typed ODE equations do not bind Formula parameters. Require a RHS that
    // parses independently so a stored parameter cannot change its meaning.
    if crate::field::FieldExpr::parse_with_parameters(&formula, &Default::default()).is_err() {
        ui.label("These ODE equations cannot be opened in Formula.");
        return None;
    }
    ui.add(egui::Label::new(egui::RichText::new(
        "Formula uses shared playback time for t. ODE uses integration time. The trajectory stays in ODE.",
    ).weak()).wrap());
    ui.button("Open in Formula").clicked().then_some(formula)
}

fn sources_point_charge_formula(scene: &SourceScene) -> Result<String, &'static str> {
    let mut charges = Vec::new();
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        let SourceKind::PointCharge { charge } = entry.source.kind else {
            return Err(
                "Formula transfer unavailable: every enabled source must be a softened point charge.",
            );
        };
        charges.push((charge, entry.source.center.to_array()));
    }
    if charges.is_empty() {
        return Err("Formula transfer unavailable: no enabled sources are displayed.");
    }

    let softening = format_number(scene.softening);
    let axes = ["x", "y", "z"];
    let components = axes.map(|component| {
        let terms = charges
            .iter()
            .map(|(charge, center)| {
                let displacement = axes
                    .iter()
                    .zip(center)
                    .map(|(axis, origin)| format!("({axis} - ({}))", format_number(*origin)))
                    .collect::<Vec<_>>();
                let squared_distance = displacement
                    .iter()
                    .map(|delta| format!("({delta})^2"))
                    .chain(std::iter::once(format!("({softening})^2")))
                    .collect::<Vec<_>>()
                    .join(" + ");
                format!(
                    "({}) * ({}) / (({})^(3/2))",
                    format_number(*charge),
                    displacement[match component {
                        "x" => 0,
                        "y" => 1,
                        _ => 2,
                    }],
                    squared_distance
                )
            })
            .collect::<Vec<_>>()
            .join(" + ");
        format!("({terms})")
    });
    Ok(format!("({})", components.join(", ")))
}

fn sources_charged_ring_integral(
    scene: &SourceScene,
) -> Result<[(&'static str, &'static str); 4], &'static str> {
    let mut enabled_rings = 0;
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        if !matches!(entry.source.kind, SourceKind::ChargedRing { .. }) {
            return Err(
                "The displayed Electric field is mixed. The ring integral applies only when every enabled source is a charged ring.",
            );
        }
        enabled_rings += 1;
    }
    if enabled_rings == 0 {
        return Err("Formula transfer unavailable: no enabled charged rings are displayed.");
    }

    Ok([
        (
            r"\mathbf{v}_i(\phi)=\cos\phi\,\mathbf{e}_{i,1}+\sin\phi\,\mathbf{e}_{i,2}",
            "v_i(phi)=cos(phi)e_i,1+sin(phi)e_i,2",
        ),
        (
            r"\mathbf{r}_i(\phi)=\mathbf{c}_i+R_i\mathbf{v}_i(\phi)",
            "r_i(phi)=c_i+R_i v_i(phi)",
        ),
        (
            r"K_i(\mathbf{r},\phi)=\frac{\mathbf{r}-\mathbf{r}_i(\phi)}{\bigl(\lVert\mathbf{r}-\mathbf{r}_i(\phi)\rVert^2+a^2\bigr)^{3/2}}",
            "K_i(r,phi)=(r-r_i(phi))/(|r-r_i(phi)|^2+a^2)^(3/2)",
        ),
        (
            r"\mathbf{E}(\mathbf{r})=\sum_{i\in\mathrm{enabled}}\frac{Q_i}{2\pi}\int_0^{2\pi}K_i(\mathbf{r},\phi)\,d\phi",
            "E(r)=sum_i Q_i/(2*pi) integral_0^(2*pi) K_i(r,phi) dphi",
        ),
    ])
}

fn show_charged_ring_equation(ui: &mut Ui, scene: &SourceScene, body_height: f32) {
    let equation = match sources_charged_ring_integral(scene) {
        Ok(equation) => equation,
        Err(reason) => {
            ui.label(reason);
            return;
        }
    };
    let enabled_rings = scene.enabled_sources().count();
    ui.label("Electric field from softened charged rings");
    ui.weak(format!(
        "Live committed Sources model: {enabled_rings} enabled rings; total charges Q_i, centres c_i, radii R_i and axes n_i follow committed Sources edits. Disabled sources are omitted. Softening a = {}. Uniform ring charge uses the same normalized Coulomb convention as the point-charge field.",
        format_number(scene.softening)
    ));
    ui.weak(
        "For each ring, e_i,1 and e_i,2 are any orthonormal basis perpendicular to its unit axis n_i, with e_i,2 = n_i × e_i,1. The integral is the exact softened field model.",
    );
    ui.weak(
        "Sources publishes a bounded numerical evaluation of this integral: it uses a series for δ_i ≤ 1/8, with δ_i = 2ρ_i R_i/(ρ_i² + R_i² + z_i² + a²), where ρ_i and z_i are the local radial and axial query coordinates relative to ring i; bounded adaptive quadrature is used otherwise. Sample accuracy and availability follow the Sources evaluator. The displayed world field is projected onto the selected plane in plane views.",
    );
    ui.label(CHARGED_RING_FORMULA_UNAVAILABLE);
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .show(ui, |ui| {
            for (index, entry) in scene
                .entries
                .iter()
                .filter(|entry| entry.enabled)
                .enumerate()
            {
                let SourceKind::ChargedRing { charge, radius } = entry.source.kind else {
                    unreachable!("the displayed ring model validated all enabled sources")
                };
                let source = entry.source;
                ui.small(format!(
                    "Ring {}: Q={}, R={}, c=({}, {}, {}), unit axis n=({}, {}, {})",
                    index + 1,
                    format_number(charge),
                    format_number(radius),
                    format_number(source.center.x),
                    format_number(source.center.y),
                    format_number(source.center.z),
                    format_number(source.axis.x),
                    format_number(source.axis.y),
                    format_number(source.axis.z),
                ));
            }
            for (equation_line, fallback) in equation {
                crate::ui::math_view::paint_tex_or_linear(ui, Some(equation_line), fallback);
            }
        });
}

fn sources_charged_disc_integral(
    scene: &SourceScene,
) -> Result<[(&'static str, &'static str); 4], &'static str> {
    let mut enabled_discs = 0;
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        if !matches!(entry.source.kind, SourceKind::ChargedDisc { .. }) {
            return Err(
                "The enabled Sources scene is mixed. The disc equation is shown only when every enabled source is a charged disc.",
            );
        }
        enabled_discs += 1;
    }
    if enabled_discs == 0 {
        return Err("Formula transfer unavailable: no enabled charged discs are displayed.");
    }

    Ok([
        (
            r"\mathbf{u}_i(\phi)=\cos\phi\,\mathbf{e}_{i,1}+\sin\phi\,\mathbf{e}_{i,2}",
            "u_i(phi)=cos(phi)e_i,1+sin(phi)e_i,2",
        ),
        (
            r"\mathbf{s}_i(\rho,\phi)=\mathbf{c}_i+\rho\mathbf{u}_i(\phi)",
            "s_i(rho,phi)=c_i+rho u_i(phi)",
        ),
        (
            r"K_i(\mathbf{r},\rho,\phi)=\frac{\mathbf{r}-\mathbf{s}_i(\rho,\phi)}{\bigl(\lVert\mathbf{r}-\mathbf{s}_i(\rho,\phi)\rVert^2+a^2\bigr)^{3/2}}",
            "K_i(r,rho,phi)=(r-s_i(rho,phi))/(|r-s_i(rho,phi)|^2+a^2)^(3/2)",
        ),
        (
            r"\mathbf{E}(\mathbf{r})=\sum_{i\in\mathrm{enabled}}\frac{Q_i}{\pi R_i^2}\int_0^{R_i}\int_0^{2\pi}K_i(\mathbf{r},\rho,\phi)\,\rho\,d\phi\,d\rho",
            "E(r)=sum_i Q_i/(pi R_i^2) integral_0^R_i integral_0^(2*pi) K_i(r,rho,phi) rho dphi drho",
        ),
    ])
}

fn show_charged_disc_equation(ui: &mut Ui, scene: &SourceScene, body_height: f32) {
    let equation = match sources_charged_disc_integral(scene) {
        Ok(equation) => equation,
        Err(reason) => {
            ui.label(reason);
            return;
        }
    };
    let enabled_discs = scene.enabled_sources().count();
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .min_scrolled_height(body_height)
        .show(ui, |ui| {
            ui.label("Electric field from softened charged discs");
            ui.weak(format!(
                "Live committed Sources model: {enabled_discs} enabled discs; total charges Q_i, centres c_i, radii R_i and stored axes a_i follow committed Sources edits. Disabled sources are omitted. Softening a = {}. Uniform surface charge uses the normalized Coulomb convention 1/(4πε₀) = 1.",
                format_number(scene.softening)
            ));
            ui.weak(
                "For each disc, n_i is the unit direction of its stored axis a_i; e_i,1 and e_i,2 are any orthonormal basis perpendicular to n_i, with e_i,2 = n_i × e_i,1. The integral is the exact softened field model.",
            );
            ui.weak(
                "Sources evaluates the axial branch exactly and uses bounded adaptive quadrature off-axis. Sample accuracy and availability follow the Sources evaluator. The displayed world field is projected onto the selected plane in plane views.",
            );
            ui.label(CHARGED_DISC_FORMULA_UNAVAILABLE);
            for (index, entry) in scene
                .entries
                .iter()
                .filter(|entry| entry.enabled)
                .enumerate()
            {
                let SourceKind::ChargedDisc { charge, radius } = entry.source.kind else {
                    unreachable!("the displayed disc model validated all enabled sources")
                };
                let source = entry.source;
                ui.small(format!(
                    "Disc {}: Q={}, R={}, c=({}, {}, {}), stored axis a=({}, {}, {})",
                    index + 1,
                    format_number(charge),
                    format_number(radius),
                    format_number(source.center.x),
                    format_number(source.center.y),
                    format_number(source.center.z),
                    format_number(source.axis.x),
                    format_number(source.axis.y),
                    format_number(source.axis.z),
                ));
            }
            for (equation_line, fallback) in equation {
                crate::ui::math_view::paint_tex_or_linear(ui, Some(equation_line), fallback);
                ui.small(format!("Equation text: {fallback}"));
            }
        });
}

fn sources_current_loop_integral(
    scene: &SourceScene,
) -> Result<[(&'static str, &'static str); 5], &'static str> {
    let mut enabled_loops = 0;
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        if !matches!(entry.source.kind, SourceKind::CurrentLoop { .. }) {
            return Err(
                "Formula transfer unavailable: every enabled Magnetic source must be a current loop for this equation; the enabled Sources scene is mixed.",
            );
        }
        enabled_loops += 1;
    }
    if enabled_loops == 0 {
        return Err("Formula transfer unavailable: no enabled current loops are displayed.");
    }

    Ok([
        (
            r"\mathbf{u}_i(\phi)=\cos\phi\,\mathbf{e}_{i,1}+\sin\phi\,\mathbf{e}_{i,2}",
            "u_i(phi)=cos(phi)e_i,1+sin(phi)e_i,2",
        ),
        (
            r"\mathbf{s}_i(\phi)=\mathbf{c}_i+R_i\mathbf{u}_i(\phi)",
            "s_i(phi)=c_i+R_i u_i(phi)",
        ),
        (
            r"\mathbf{t}_i(\phi)=-\sin\phi\,\mathbf{e}_{i,1}+\cos\phi\,\mathbf{e}_{i,2}",
            "t_i(phi)=-sin(phi)e_i,1+cos(phi)e_i,2",
        ),
        (
            r"K_i(\mathbf{r},\phi)=\frac{R_i\,\mathbf{t}_i(\phi)\times(\mathbf{r}-\mathbf{s}_i(\phi))}{\bigl(\lVert\mathbf{r}-\mathbf{s}_i(\phi)\rVert^2+a^2\bigr)^{3/2}}",
            "K_i(r,phi)=R_i[t_i(phi) cross (r-s_i(phi))]/(|r-s_i(phi)|^2+a^2)^(3/2)",
        ),
        (
            r"\mathbf{B}(\mathbf{r})=\sum_{i\in\mathrm{enabled}}I_i\int_0^{2\pi}K_i(\mathbf{r},\phi)\,d\phi",
            "B(r)=sum_i I_i integral_0^(2*pi) K_i(r,phi) dphi",
        ),
    ])
}

fn show_current_loop_equation(ui: &mut Ui, scene: &SourceScene, body_height: f32) {
    let equation = match sources_current_loop_integral(scene) {
        Ok(equation) => equation,
        Err(reason) => {
            ui.label(reason);
            return;
        }
    };
    let enabled_loops = scene.enabled_sources().count();
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .min_scrolled_height(body_height)
        .show(ui, |ui| {
            ui.label("Magnetic field from softened current loops");
            ui.weak(format!(
                "Live committed Sources model: {enabled_loops} enabled loops; currents I_i, radii R_i, centres c_i and stored axes a_i follow committed Sources edits. Disabled sources are omitted. Softening a = {}. Normalized magnetic units use μ₀/(4π) = 1.",
                format_number(scene.softening)
            ));
            ui.weak(
                "For each loop, n_i is the unit direction of its stored axis a_i; e_i,1 is a unit vector perpendicular to n_i and e_i,2 = n_i × e_i,1. This right-handed basis sets the positive-current direction.",
            );
            ui.weak(
                "The equation is the exact softened Biot–Savart model. Pointwise Sources evaluation uses a series for delta_i <= 1/8, with delta_i = 2 rho_i R_i/(rho_i^2 + R_i^2 + z_i^2 + a^2) in loop-local radial and axial coordinates, and bounded adaptive quadrature otherwise. Accuracy and availability follow the Sources evaluator. The displayed world field is projected onto the selected plane in plane views.",
            );
            ui.label(CURRENT_LOOP_FORMULA_UNAVAILABLE);
            for (index, entry) in scene
                .entries
                .iter()
                .filter(|entry| entry.enabled)
                .enumerate()
            {
                let SourceKind::CurrentLoop { current, radius } = entry.source.kind else {
                    unreachable!("the displayed current-loop model validated all enabled sources")
                };
                let source = entry.source;
                ui.small(format!(
                    "Loop {}: I={}, R={}, c=({}, {}, {}), stored axis a=({}, {}, {})",
                    index + 1,
                    format_number(current),
                    format_number(radius),
                    format_number(source.center.x),
                    format_number(source.center.y),
                    format_number(source.center.z),
                    format_number(source.axis.x),
                    format_number(source.axis.y),
                    format_number(source.axis.z),
                ));
            }
            for (equation_line, fallback) in equation {
                crate::ui::math_view::paint_tex_or_linear(ui, Some(equation_line), fallback);
                ui.small(format!("Equation text: {fallback}"));
            }
        });
}

fn sources_solenoid_integral(
    scene: &SourceScene,
) -> Result<[(&'static str, &'static str); 5], &'static str> {
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        if !matches!(entry.source.kind, SourceKind::Solenoid { .. }) {
            return Err(
                "Formula transfer unavailable: every enabled Magnetic source must be a solenoid for this equation; the enabled Sources scene is mixed.",
            );
        }
    }
    if scene.enabled_sources().next().is_none() {
        return Err("Formula transfer unavailable: no enabled solenoids are displayed.");
    }

    Ok([
        (
            r"\mathbf{u}_i(\phi)=\cos\phi\,\mathbf{e}_{i,1}+\sin\phi\,\mathbf{e}_{i,2}",
            "u_i(phi)=cos(phi)e_i,1+sin(phi)e_i,2",
        ),
        (
            r"\mathbf{x}_i(z,\phi)=\mathbf{c}_i+z\mathbf{n}_i+R_i\mathbf{u}_i(\phi)",
            "x_i(z,phi)=c_i+z n_i+R_i u_i(phi)",
        ),
        (
            r"\mathbf{t}_i(\phi)=-\sin\phi\,\mathbf{e}_{i,1}+\cos\phi\,\mathbf{e}_{i,2}",
            "t_i(phi)=-sin(phi)e_i,1+cos(phi)e_i,2",
        ),
        (
            r"K_i(\mathbf{r},z,\phi)=\frac{\mathbf{t}_i(\phi)\times(\mathbf{r}-\mathbf{x}_i(z,\phi))}{\bigl(\lVert\mathbf{r}-\mathbf{x}_i(z,\phi)\rVert^2+a^2\bigr)^{3/2}}",
            "K_i(r,z,phi)=[t_i(phi) cross (r-x_i(z,phi))]/(|r-x_i(z,phi)|^2+a^2)^(3/2)",
        ),
        (
            r"\mathbf{B}(\mathbf{r})=\sum_{i\in\mathrm{enabled}}\frac{N_i I_i R_i}{L_i}\int_{-L_i/2}^{L_i/2}\int_0^{2\pi}K_i(\mathbf{r},z,\phi)\,d\phi\,dz",
            "B(r)=sum_i (N_i I_i R_i/L_i) integral_(-L_i/2)^(L_i/2) integral_0^(2*pi) K_i(r,z,phi) dphi dz",
        ),
    ])
}

fn show_solenoid_equation(ui: &mut Ui, scene: &SourceScene, body_height: f32) {
    let equation = match sources_solenoid_integral(scene) {
        Ok(equation) => equation,
        Err(reason) => {
            ui.label(reason);
            return;
        }
    };
    let enabled_solenoids = scene.enabled_sources().count();
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .min_scrolled_height(body_height)
        .show(ui, |ui| {
            ui.label("Magnetic field from softened finite solenoids");
            ui.weak(format!(
                "Live committed Sources model: {enabled_solenoids} enabled solenoids; currents I_i, radii R_i, lengths L_i, turn counts N_i, centres c_i and stored axes a_i follow committed Sources edits. Disabled sources are omitted. Softening a = {}. Normalized magnetic units use μ₀/(4π) = 1.",
                format_number(scene.softening)
            ));
            ui.weak(
                "This is the thin cylindrical continuous winding approximation: N turns are uniformly distributed over L at turn density N_i/L_i, not resolved as N individual loops. The displayed integral is exact for this softened continuous model.",
            );
            ui.weak(
                "For each solenoid n_i is the unit direction of its stored axis a_i; e_i,1 is a unit vector perpendicular to n_i and e_i,2 = n_i × e_i,1. This right-handed basis sets the positive-current direction. The Sources evaluator uses a direct axial branch and analytically reduces the z integral off axis before bounded adaptive azimuth quadrature. Accuracy and availability follow the Sources evaluator. The displayed world field is projected onto the selected plane in plane views.",
            );
            ui.label(SOLENOID_FORMULA_UNAVAILABLE);
            for (index, entry) in scene
                .entries
                .iter()
                .filter(|entry| entry.enabled)
                .enumerate()
            {
                let SourceKind::Solenoid {
                    current,
                    radius,
                    length,
                    turns,
                } = entry.source.kind
                else {
                    unreachable!("the displayed solenoid model validated all enabled sources")
                };
                let source = entry.source;
                ui.small(format!(
                    "Solenoid {}: I={}, R={}, L={}, N={}, c=({}, {}, {}), stored axis a=({}, {}, {})",
                    index + 1,
                    format_number(current),
                    format_number(radius),
                    format_number(length),
                    turns,
                    format_number(source.center.x),
                    format_number(source.center.y),
                    format_number(source.center.z),
                    format_number(source.axis.x),
                    format_number(source.axis.y),
                    format_number(source.axis.z),
                ));
            }
            for (equation_line, fallback) in equation {
                crate::ui::math_view::paint_tex_or_linear(ui, Some(equation_line), fallback);
                ui.small(format!("Equation text: {fallback}"));
            }
        });
}

fn sources_solid_sphere_integral(
    scene: &SourceScene,
) -> Result<[(&'static str, &'static str); 3], &'static str> {
    let mut enabled_spheres = 0;
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        if !matches!(entry.source.kind, SourceKind::SolidSphere { .. }) {
            return Err(
                "Formula transfer unavailable: every enabled Electric source must be a solid sphere for this equation; the enabled Sources scene is mixed.",
            );
        }
        enabled_spheres += 1;
    }
    if enabled_spheres == 0 {
        return Err("Formula transfer unavailable: no enabled solid spheres are displayed.");
    }

    Ok([
        (
            r"\rho_i=\frac{3Q_i}{4\pi R_i^3}",
            "rho_i = 3 Q_i/(4 pi R_i^3)",
        ),
        (
            r"K_i(\mathbf{r},\mathbf{x})=\frac{\mathbf{r}-\mathbf{c}_i-\mathbf{x}}{\bigl(\lVert\mathbf{r}-\mathbf{c}_i-\mathbf{x}\rVert^2+a^2\bigr)^{3/2}}",
            "K_i(r,x)=(r-c_i-x)/(|r-c_i-x|^2+a^2)^(3/2)",
        ),
        (
            r"\mathbf{E}(\mathbf{r})=\sum_{i\in\mathrm{enabled}}\rho_i\int_{\lVert\mathbf{x}\rVert\le R_i}K_i(\mathbf{r},\mathbf{x})\,d^3\mathbf{x}",
            "E(r)=sum_i rho_i integral_(|x|<=R_i) K_i(r,x) d^3x",
        ),
    ])
}

fn show_solid_sphere_equation(ui: &mut Ui, scene: &SourceScene, body_height: f32) {
    let equation = match sources_solid_sphere_integral(scene) {
        Ok(equation) => equation,
        Err(reason) => {
            ui.label(reason);
            return;
        }
    };
    let enabled_spheres = scene.enabled_sources().count();
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .min_scrolled_height(body_height)
        .show(ui, |ui| {
            ui.label("Electric field from softened solid spheres");
            ui.weak(format!(
                "Live committed Sources model: {enabled_spheres} enabled spheres; charges Q_i, radii R_i and centres c_i follow committed Sources edits. Disabled sources are omitted. Softening a = {}. Uniform volume charge uses the normalized Coulomb prefactor 1/(4πε₀) = 1.",
                format_number(scene.softening)
            ));
            ui.weak(
                "Each sphere has uniform density rho_i = 3 Q_i/(4 pi R_i^3). Its stored orientation axis is unused because the volume-charge model is spherically symmetric. The displayed integral is the exact softened field model.",
            );
            ui.weak(
                "The Sources evaluator reduces the volume integral to a sphere-surface integral, integrates azimuth by symmetry, and uses bounded adaptive quadrature over the paired polar cosine. A sphere contributes exactly zero at its own centre; accuracy and availability follow the Sources evaluator. The displayed world field is projected onto the selected plane in plane views.",
            );
            ui.label(SOLID_SPHERE_FORMULA_UNAVAILABLE);
            for (index, entry) in scene
                .entries
                .iter()
                .filter(|entry| entry.enabled)
                .enumerate()
            {
                let SourceKind::SolidSphere { charge, radius } = entry.source.kind else {
                    unreachable!("the displayed solid-sphere model validated all enabled sources")
                };
                let source = entry.source;
                ui.small(format!(
                    "Sphere {}: Q={}, R={}, c=({}, {}, {})",
                    index + 1,
                    format_number(charge),
                    format_number(radius),
                    format_number(source.center.x),
                    format_number(source.center.y),
                    format_number(source.center.z),
                ));
            }
            for (equation_line, fallback) in equation {
                crate::ui::math_view::paint_tex_or_linear(ui, Some(equation_line), fallback);
                ui.small(format!("Equation text: {fallback}"));
            }
        });
}

fn sources_straight_wire_formula(scene: &SourceScene) -> Result<String, &'static str> {
    let mut wires = Vec::new();
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        let SourceKind::StraightWire { current } = entry.source.kind else {
            return Err(
                "Formula transfer unavailable: every enabled Magnetic source must be a softened straight wire.",
            );
        };

        let axis = entry.source.axis;
        let scale = axis.abs().max_element();
        if !scale.is_finite() || scale == 0.0 {
            return Err("Formula transfer unavailable: the committed source scene is invalid.");
        }
        let scaled_axis = axis / scale;
        let scaled_norm = scaled_axis.dot(scaled_axis).sqrt();
        if !scaled_norm.is_finite() || scaled_norm == 0.0 {
            return Err("Formula transfer unavailable: the committed source scene is invalid.");
        }
        let unit_axis = scaled_axis / scaled_norm;

        let axes = ["x", "y", "z"];
        let displacement = axes
            .iter()
            .zip(entry.source.center.to_array())
            .map(|(axis, origin)| format!("({axis} - ({}))", format_number(origin)))
            .collect::<Vec<_>>();
        let axis = unit_axis.to_array().map(format_number);
        // `u × s_perp = u × s`, and for unit `u`, `|u × s|² = |s_perp|²`.
        // Reusing the cross components expresses both parts of the exact kernel.
        let cross = [
            format!(
                "(({}) * ({}) - ({}) * ({}))",
                axis[1], displacement[2], axis[2], displacement[1]
            ),
            format!(
                "(({}) * ({}) - ({}) * ({}))",
                axis[2], displacement[0], axis[0], displacement[2]
            ),
            format!(
                "(({}) * ({}) - ({}) * ({}))",
                axis[0], displacement[1], axis[1], displacement[0]
            ),
        ];
        let softening = format_number(scene.softening);
        let denominator = cross
            .iter()
            .map(|component| format!("({component})^2"))
            .chain(std::iter::once(format!("({softening})^2")))
            .collect::<Vec<_>>()
            .join(" + ");
        wires.push((current, cross, denominator));
    }
    if wires.is_empty() {
        return Err(
            "Formula transfer unavailable: no enabled straight wires are displayed in Magnetic.",
        );
    }

    let components = [0, 1, 2].map(|component| {
        wires
            .iter()
            .map(|(current, cross, denominator)| {
                format!(
                    "(2 * ({}) * ({}) / ({}))",
                    format_number(*current),
                    cross[component],
                    denominator
                )
            })
            .collect::<Vec<_>>()
            .join(" + ")
    });
    Ok(format!("({})", components.join(", ")))
}

fn sources_finite_line_formula(scene: &SourceScene) -> Result<String, &'static str> {
    let mut lines = Vec::new();
    let enabled_count = scene.entries.iter().filter(|entry| entry.enabled).count();
    for entry in scene.entries.iter().filter(|entry| entry.enabled) {
        let SourceKind::FiniteLineCharge { charge, length } = entry.source.kind else {
            return Err(
                "Formula transfer unavailable: every enabled Electric source must be a softened finite line charge.",
            );
        };

        let axis = entry.source.axis;
        let scale = axis.abs().max_element();
        if !scale.is_finite() || scale == 0.0 {
            return Err("Formula transfer unavailable: the committed source scene is invalid.");
        }
        let scaled_axis = axis / scale;
        let scaled_norm = scaled_axis.dot(scaled_axis).sqrt();
        if !scaled_norm.is_finite() || scaled_norm == 0.0 {
            return Err("Formula transfer unavailable: the committed source scene is invalid.");
        }
        let unit_axis = scaled_axis / scaled_norm;

        let axes = ["x", "y", "z"];
        let displacement = axes
            .iter()
            .zip(entry.source.center.to_array())
            .map(|(axis, origin)| format!("({axis} - ({}))", format_number(origin)))
            .collect::<Vec<_>>();
        let unit = unit_axis.to_array().map(format_number);
        let axial = displacement
            .iter()
            .zip(unit.iter())
            .map(|(offset, component)| format!("({component}) * ({offset})"))
            .collect::<Vec<_>>()
            .join(" + ");
        let radial = displacement
            .iter()
            .zip(unit.iter())
            .map(|(offset, component)| format!("({offset}) - ({component}) * ({axial})"))
            .collect::<Vec<_>>();
        let softening = format_number(scene.softening);
        let a2 = radial
            .iter()
            .map(|component| format!("({component})^2"))
            .chain(std::iter::once(format!("({softening})^2")))
            .collect::<Vec<_>>()
            .join(" + ");
        let half_length_value = length * 0.5;
        // A displacement component is bounded by |centre| + the domain extent.
        // Over this box, |axial| <= 3e24, each radial component <= 4e24,
        // a2 <= 5e49 and both endpoint distances <= 1e100. Hence the quartic
        // a2*(U²+V²+a2) is below 2e250 and the cubic products below 1e301.
        // du*dv + |UV| >= a2, so the rationalized radial numerator divided
        // by that product is bounded by U²+V²+a2 even at the soft core.
        // The softening floor keeps a2² and du*dv*(du+dv) normal. The length
        // floor keeps length*a2 normal even for the shortest accepted line.
        let max_displacement = 1e24;
        if entry.source.center.abs().max_element() > max_displacement - f64::from(MAX_DOMAIN_EXTENT)
            || !(1e-24..=1e100).contains(&length)
            || !(1e-12..=1e24).contains(&scene.softening)
        {
            return Err(FINITE_LINE_NUMERIC_RANGE_ERROR);
        }
        // The integrated radial and axial endpoint differences each have
        // magnitude <= 2/softening after their geometric factors. Reserve
        // room for every enabled line to add constructively in the f32 field.
        let max_charge = 1e35 / enabled_count as f64 * scene.softening * length;
        if charge.abs() > max_charge || (charge != 0.0 && charge / length == 0.0) {
            return Err(FINITE_LINE_NUMERIC_RANGE_ERROR);
        }
        let half_length = format_number(half_length_value);
        let upper = format!("({axial}) + ({half_length})");
        let lower = format!("({axial}) - ({half_length})");
        let du = format!("sqrt(({a2}) + ({upper})^2)");
        let dv = format!("sqrt(({a2}) + ({lower})^2)");
        let endpoint_denominator = format!("({du}) * ({dv}) * (({du}) + ({dv}))");
        let uv = format!("({upper}) * ({lower})");
        // Avoid squaring U*V, which can overflow even when the endpoint
        // magnitudes and final field remain representable.
        let abs_uv = format!("abs({upper}) * abs({lower})");
        // Rationalize both endpoint differences so a short but valid segment
        // remains representable when U and V round to the same f64 value.
        let radial_difference = format!(
            "({}) * (({a2}) + (({a2}) * (({upper})^2 + ({lower})^2 + ({a2})) / (({du}) * ({dv}) + ({abs_uv}))) + (({abs_uv}) - ({uv}))) / ({endpoint_denominator})",
            format_number(length)
        );
        let axial_difference = format!(
            "({}) * (2 * ({axial})) / ({endpoint_denominator})",
            format_number(length)
        );
        let charge_per_length = format!("({} / {})", format_number(charge), format_number(length));
        let components = [0, 1, 2].map(|index| {
            format!(
                "({charge_per_length}) * (({radial}) * ({radial_difference}) / ({a2}) + ({unit}) * ({axial_difference}))",
                radial = radial[index],
                unit = unit[index],
            )
        });
        lines.push(components);
    }
    if lines.is_empty() {
        return Err(
            "Formula transfer unavailable: no enabled finite line charges are displayed in Electric.",
        );
    }

    let components = [0, 1, 2].map(|index| {
        lines
            .iter()
            .map(|line| line[index].as_str())
            .collect::<Vec<_>>()
            .join(" + ")
    });
    let formula = format!("({})", components.join(", "));
    if formula.len() > MAX_SOURCE_FORMULA_BYTES {
        return Err(SOURCE_FORMULA_RANGE_ERROR);
    }
    Ok(formula)
}

fn show_sources_equation(ui: &mut Ui, state: &State, body_height: f32) -> Option<String> {
    ui.label("Active Sources equation");
    if state.sources.validate().is_err() {
        ui.label("Formula transfer unavailable: the committed source scene is invalid.");
        return None;
    }
    if state.sources.display == SourceDisplay::Magnetic
        && state.sources.enabled_sources().next().is_none()
    {
        ui.label("Formula transfer unavailable: no enabled Magnetic sources are displayed.");
        return None;
    }
    if state.sources.display == SourceDisplay::Magnetic
        && state
            .sources
            .enabled_sources()
            .any(|source| matches!(source.kind, SourceKind::Solenoid { .. }))
    {
        show_solenoid_equation(ui, &state.sources, body_height);
        return None;
    }
    if state.sources.display == SourceDisplay::Magnetic
        && state
            .sources
            .enabled_sources()
            .any(|source| matches!(source.kind, SourceKind::CurrentLoop { .. }))
    {
        show_current_loop_equation(ui, &state.sources, body_height);
        return None;
    }
    if state.sources.display == SourceDisplay::Electric
        && state
            .sources
            .enabled_sources()
            .any(|source| matches!(source.kind, SourceKind::SolidSphere { .. }))
    {
        show_solid_sphere_equation(ui, &state.sources, body_height);
        return None;
    }
    if state.sources.display == SourceDisplay::Electric
        && state
            .sources
            .enabled_sources()
            .any(|source| matches!(source.kind, SourceKind::ChargedDisc { .. }))
    {
        show_charged_disc_equation(ui, &state.sources, body_height);
        return None;
    }
    if state.sources.display == SourceDisplay::Electric
        && matches!(
            state
                .sources
                .entries
                .iter()
                .find(|entry| entry.enabled)
                .map(|entry| entry.source.kind),
            Some(SourceKind::ChargedRing { .. })
        )
    {
        show_charged_ring_equation(ui, &state.sources, body_height);
        return None;
    }
    let (result, heading, note, axes) = match state.sources.display {
        SourceDisplay::Electric => match state
            .sources
            .entries
            .iter()
            .find(|entry| entry.enabled)
            .map(|entry| entry.source.kind)
        {
            Some(SourceKind::FiniteLineCharge { .. }) => (
                sources_finite_line_formula(&state.sources),
                "Electric field from softened finite line charges",
                "Fixed snapshot of uniform finite line charges in normalized epsilon_0 = 1 teaching units. Softening removes the singularity. Opening in Formula copies enabled charges, lengths, centres, normalized axes and softening as constants; it will not follow later Sources edits. Disabled sources are omitted.",
                ["E_x", "E_y", "E_z"],
            ),
            _ => (
                sources_point_charge_formula(&state.sources),
                "Electric field from softened point charges",
                "Fixed snapshot in normalized epsilon_0 = 1 teaching units. Opening in Formula copies enabled charges and softening as constants; it will not follow later Sources edits. Disabled sources are omitted.",
                ["E_x", "E_y", "E_z"],
            ),
        },
        SourceDisplay::Magnetic => (
            sources_straight_wire_formula(&state.sources),
            "Magnetic field from softened infinite straight wires",
            "Fixed snapshot in normalized mu0/(4*pi) = 1 teaching units. Wires are infinite; softening is a display regularizer, not a physical wire radius. Opening in Formula copies enabled currents, centres, normalized axes and softening as constants; it will not follow later Sources edits. Disabled sources are omitted.",
            ["B_x", "B_y", "B_z"],
        ),
        SourceDisplay::Both => (
            Err(
                "Formula transfer unavailable: Sources displays Electric and Magnetic separately; this snapshot supports one field family at a time.",
            ),
            "",
            "",
            ["", "", ""],
        ),
    };
    match result {
        Ok(formula) => {
            ui.label(heading);
            ui.weak(note);
            let open_snapshot = ui.button("Open snapshot in Formula").clicked();
            egui::ScrollArea::vertical()
                .max_height(body_height)
                .show(ui, |ui| {
                    for (axis, component) in axes.into_iter().zip(components(&formula)) {
                        ui.add(
                            egui::Label::new(egui::RichText::new(format!("{axis} = {component}")))
                                .wrap(),
                        );
                    }
                });
            if open_snapshot {
                if crate::field::FieldExpr::parse(&formula).is_ok() {
                    Some(formula)
                } else {
                    ui.label(SOURCE_FORMULA_RANGE_ERROR);
                    None
                }
            } else {
                None
            }
        }
        Err(reason) => {
            ui.label(reason);
            None
        }
    }
}

fn maxwell_family_label(family: MaxwellFamily) -> &'static str {
    match family {
        MaxwellFamily::Electric => "E",
        MaxwellFamily::Magnetic => "B",
    }
}

/// The exact committed static equation with live values substituted into the
/// displayed parameters. The symbolic names stay visible so the normalized
/// amplitude is not mistaken for an SI quantity.
fn static_maxwell_equation_lines(scene: &MaxwellScene) -> Vec<String> {
    let n = format_number;
    match scene.case {
        MaxwellCase::ParallelPlates => vec![
            format!(
                "Live parameters: E0 = {}, d = {}",
                n(scene.e0),
                n(scene.separation)
            ),
            format!(
                "E = {} z-hat for |z| < d/2 = {}",
                n(scene.e0),
                n(0.5 * scene.separation)
            ),
            "E = 0 for |z| > d/2".into(),
        ],
        MaxwellCase::CoaxialElectric => vec![
            format!(
                "Live parameters: E0 = {}, a = {}, b = {}",
                n(scene.e0),
                n(scene.radius),
                n(scene.outer_radius)
            ),
            format!(
                "E = {} ({}/rho) rho-hat for {} < rho < {}",
                n(scene.e0),
                n(scene.radius),
                n(scene.radius),
                n(scene.outer_radius)
            ),
            "E = 0 elsewhere".into(),
        ],
        MaxwellCase::CoaxialMagnetic => vec![
            format!(
                "Live parameters: B0 = {}, a = {}, b = {}",
                n(scene.b0),
                n(scene.radius),
                n(scene.outer_radius)
            ),
            format!(
                "B = {} ({}/rho) phi-hat for {} < rho < {}",
                n(scene.b0),
                n(scene.radius),
                n(scene.radius),
                n(scene.outer_radius)
            ),
            "B = 0 elsewhere".into(),
        ],
        MaxwellCase::HollowSphere => vec![
            format!(
                "Live parameters: E0 = {}, R = {}",
                n(scene.e0),
                n(scene.radius)
            ),
            format!(
                "E = {} ({}/r)^2 r-hat for r > {}",
                n(scene.e0),
                n(scene.radius),
                n(scene.radius)
            ),
            format!("E = 0 for r < {}", n(scene.radius)),
        ],
        MaxwellCase::InfiniteWire => vec![
            format!(
                "Live parameters: B0 = {}, a = {}",
                n(scene.b0),
                n(scene.radius)
            ),
            format!(
                "B = {} ({}/rho) phi-hat for rho > {}",
                n(scene.b0),
                n(scene.radius),
                n(scene.radius)
            ),
            format!("B = 0 for rho < {}", n(scene.radius)),
        ],
        MaxwellCase::Solenoid => vec![
            format!(
                "Live parameters: B0 = {}, R = {}",
                n(scene.b0),
                n(scene.radius)
            ),
            format!("B = {} z-hat for rho < {}", n(scene.b0), n(scene.radius)),
            format!("B = 0 for rho > {}", n(scene.radius)),
        ],
        MaxwellCase::ImageSphere => vec![
            format!(
                "Live parameters: E0 = {}, R = {}",
                n(scene.e0),
                n(scene.radius)
            ),
            format!(
                "E_r = {} (1 + 2({}/r)^3) cos(theta) for r > {}",
                n(scene.e0),
                n(scene.radius),
                n(scene.radius)
            ),
            format!(
                "E_theta = {} (({}/r)^3 - 1) sin(theta) for r > {}",
                n(scene.e0),
                n(scene.radius),
                n(scene.radius)
            ),
            format!("E = 0 for r < {}", n(scene.radius)),
        ],
        MaxwellCase::ImagePlane => vec![
            format!(
                "Live parameters: q = {}, h = {}",
                n(scene.charge),
                n(scene.charge_height)
            ),
            format!(
                "E(r) = {}[(r - {} z-hat)/|r - {} z-hat|^3 - (r + {} z-hat)/|r + {} z-hat|^3] for z > 0",
                n(scene.charge),
                n(scene.charge_height),
                n(scene.charge_height),
                n(scene.charge_height),
                n(scene.charge_height)
            ),
            "E = 0 for z <= 0".into(),
            format!(
                "Grounded infinite plane with image charge -{}; normalized Coulomb units 1/(4*pi*epsilon0) = 1.",
                n(scene.charge)
            ),
            format!(
                "The real charge at (0, 0, {}) is a singularity: the evaluator reports it as unavailable.",
                n(scene.charge_height)
            ),
        ],
        MaxwellCase::Conductor2D => Vec::new(),
    }
}

fn show_static_maxwell_equation(ui: &mut Ui, state: &State, body_height: f32) -> Option<String> {
    let scene = state.maxwell_scene();
    let case = scene.case;
    let family = maxwell_family(case);
    ui.label(format!(
        "Maxwell static case: {}",
        crate::ui::maxwell_panel::case_label(case)
    ));
    ui.label(format!("Active family: {}", maxwell_family_label(family)));
    if case == MaxwellCase::Conductor2D {
        ui.label(MAXWELL_BEM_PENDING_WARNING);
        ui.weak(maxwell_assumptions(scene));
        ui.label(CONDUCTOR_2D_FORMULA_UNAVAILABLE);
        return None;
    }
    ui.weak("Normalized teaching units, not SI.");
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .min_scrolled_height(body_height)
        .show(ui, |ui| {
            for line in static_maxwell_equation_lines(scene) {
                ui.add(egui::Label::new(line).wrap());
            }
            ui.weak(maxwell_assumptions(scene));
            ui.weak(
                "At discontinuous interfaces and singularities the evaluator reports the field as unavailable instead of averaging or interpolating it.",
            );
            if !state.is_3d() {
                ui.weak(
                    "This equation describes the 3D parent field; the displayed arrows are its projection onto the selected plane.",
                );
            }
        });
    ui.label(STATIC_MAXWELL_FORMULA_UNAVAILABLE);
    None
}

fn material_vector_text(value: [f64; 3]) -> String {
    let n = format_number;
    format!("({}, {}, {})", n(value[0]), n(value[1]), n(value[2]))
}

/// The committed analytic case equation with live values substituted into the
/// displayed parameters. The symbolic names stay visible so the user can
/// recognise the case rather than read a generic unit conversion.
fn material_equation_lines(scene: &MaterialScene) -> Vec<String> {
    let n = format_number;
    let case = scene.case;
    let family = material_family(case);
    let (symbol, field, unit) = match family {
        MaterialFamily::Electric => ("E", "E0", "V/m"),
        MaterialFamily::Magnetic => ("B", "B0", "T"),
    };
    let mut lines = vec![
        format!(
            "Applied {field} = {} {unit}",
            material_vector_text(scene.applied)
        ),
        match family {
            MaterialFamily::Electric => format!(
                "Background εr = {}, material εr = {}",
                n(scene.background_epsilon_r),
                n(scene.material_epsilon_r)
            ),
            MaterialFamily::Magnetic => format!(
                "Background μr = {}, material μr = {}",
                n(scene.background_mu_r),
                n(scene.material_mu_r)
            ),
        },
    ];

    match case {
        MaterialCase::DielectricSphere | MaterialCase::PermeableSphere => {
            let electric = family == MaterialFamily::Electric;
            let (background, material, pair) = if electric {
                (scene.background_epsilon_r, scene.material_epsilon_r, "ε")
            } else {
                (scene.background_mu_r, scene.material_mu_r, "μ")
            };
            let coefficient = if electric {
                3.0 * background / (material + 2.0 * background)
            } else {
                3.0 * material / (material + 2.0 * background)
            };
            let beta = (material - background) / (material + 2.0 * background);
            let inside = if electric {
                "3 ε_b/(ε_m + 2 ε_b)"
            } else {
                "3 μ_m/(μ_m + 2 μ_b)"
            };
            lines.extend([
                format!("R = {}, r = |r|, r-hat = r/r", n(scene.radius)),
                format!("{symbol} = {inside} {field} for r < R"),
                format!("Numeric coefficient {inside} = {}", n(coefficient)),
                format!(
                    "{symbol} = {field} + (3({field}·r-hat)r-hat - {field}) beta R^3/r^3 for r > R"
                ),
                format!(
                    "beta = (material - background)/(material + 2 background) = ({pair}_m - {pair}_b)/({pair}_m + 2 {pair}_b) = {}",
                    n(beta)
                ),
                "Response = total - applied.".into(),
            ]);
        }
        MaterialCase::DielectricBoundary | MaterialCase::PermeableBoundary => {
            let electric = family == MaterialFamily::Electric;
            let offset = n(scene.interface_offset);
            let axis = scene.interface_axis.label();
            lines.push(format!("n = {axis}-hat, interface offset = {offset}"));
            lines.push(format!("{symbol} = {field} for n·r < {offset}"));
            if electric {
                let scale = scene.background_epsilon_r / scene.material_epsilon_r;
                lines.extend([
                    format!("E = (ε_b/ε_m) E_n + E_t for n·r > {offset}"),
                    "E_n = (E0·n)n, E_t = E0 - E_n".into(),
                    format!("Numeric scale ε_b/ε_m = {}", n(scale)),
                ]);
            } else {
                let scale = scene.material_mu_r / scene.background_mu_r;
                lines.extend([
                    format!("B = B_n + (μ_m/μ_b) B_t for n·r > {offset}"),
                    "B_n = (B0·n)n, B_t = B0 - B_n".into(),
                    format!("Numeric scale μ_m/μ_b = {}", n(scale)),
                ]);
            }
            lines.push("Response = total - applied.".into());
        }
    }

    lines
}

fn show_material_equation(ui: &mut Ui, state: &State, body_height: f32) -> Option<String> {
    let scene = &state.material;
    let case = scene.case;
    let family = material_family(case);
    let (symbol, medium) = match family {
        MaterialFamily::Electric => ("E", "εr"),
        MaterialFamily::Magnetic => ("B", "μr"),
    };
    ui.label(format!(
        "Materials case: {}",
        crate::ui::material_panel::case_label(case)
    ));
    ui.label(format!(
        "Active family: {symbol} (the material {medium} drives this case)"
    ));
    egui::ScrollArea::vertical()
        .max_height(body_height)
        .min_scrolled_height(body_height)
        .show(ui, |ui| {
            for line in material_equation_lines(scene) {
                ui.add(egui::Label::new(line).wrap());
            }
            ui.weak(material_assumptions(case));
            ui.weak(
                "Samples exactly on the interface are omitted because the analytic field is discontinuous there.",
            );
            ui.weak(
                "At the exact interface the evaluator reports the field as unavailable instead of averaging or interpolating it.",
            );
            if !state.is_3d() {
                ui.weak(
                    "This equation describes the 3D parent field; the displayed arrows are its projection onto the selected plane.",
                );
            }
        });
    ui.label(MATERIAL_FORMULA_UNAVAILABLE);
    None
}

/// Draw the panel. Callers do the `open` check; the viewport rect is the one
/// measured by the frame's central panel. Returns the Formula source when the
/// user opens a typed ODE RHS in Formula.
pub fn show(
    ctx: &Context,
    viewport: Rect,
    panel: &mut FormulaTypesetPanelState,
    formula: &str,
    state: &State,
) -> InnerResponse<Option<String>> {
    show_slide(ctx, viewport, panel, formula, state, egui::Vec2::ZERO)
}

/// As [`show`], with a purely visual slide offset for the open transition.
pub fn show_slide(
    ctx: &Context,
    viewport: Rect,
    panel: &mut FormulaTypesetPanelState,
    formula: &str,
    state: &State,
    slide: egui::Vec2,
) -> InnerResponse<Option<String>> {
    let default = panel.default_position(viewport);
    let mut close = false;
    let mut reset = false;
    let response = super::viewport_panel::show_slide(
        ctx,
        viewport,
        egui::Id::unique(PANEL_TITLE),
        default,
        &mut panel.placement,
        slide,
        |ui| {
            // The Area measures with a zero-size estimate; pin the width like
            // the shared legend overlay so text and KaTeX shapes get real space.
            ui.set_width((viewport.width() * 0.42).clamp(180.0, 380.0));
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading(PANEL_TITLE);
                    if ui.button(CLOSE_LABEL).on_hover_text(CLOSE_LABEL).clicked() {
                        close = true;
                    }
                    if ui.button(RESET_LABEL).on_hover_text(RESET_LABEL).clicked() {
                        reset = true;
                    }
                });
                let body_height = (viewport.height() * 0.45).max(48.0);
                if state.field_mode == FieldMode::Ode {
                    return show_ode_equation(ui, state, body_height);
                }
                if state.field_mode == FieldMode::Maxwell {
                    use crate::maxwell_wave::{WaveFamily, plane_wave_formula};
                    let Some(wave) = state.maxwell_wave() else {
                        return show_static_maxwell_equation(ui, state, body_height);
                    };
                    ui.label("Maxwell plane-wave equations");
                    ui.label("Normalized teaching units with c = 1 (not SI); t follows the shared playback clock.");
                    let electric = plane_wave_formula(&wave, WaveFamily::Electric)
                        .expect("committed Maxwell wave is valid");
                    let magnetic = plane_wave_formula(&wave, WaveFamily::Magnetic)
                        .expect("committed Maxwell wave is valid");
                    ui.label("E = A p cos(k·r − ωt + φ)");
                    ui.label("B = (k̂ × E)/c");
                    return ui.horizontal_wrapped(|ui| {
                        if ui.button("Use E as Formula").on_hover_text("Replace the current field with the electric wave family").clicked() {
                            return Some(electric.clone());
                        }
                        if ui.button("Use B as Formula").on_hover_text("Replace the current field with the magnetic wave family").clicked() {
                            return Some(magnetic.clone());
                        }
                        None
                    }).inner;
                }
                if state.field_mode == FieldMode::Sources {
                    let action = show_sources_equation(ui, state, body_height);
                    ui.label("Inactive Formula reference");
                    ui.label(formula);
                    return action;
                }
                if state.field_mode == FieldMode::Materials {
                    return show_material_equation(ui, state, body_height);
                }
                let note = if state.field_mode == FieldMode::Formula {
                    NOTE
                } else {
                    ui.label("Active equation unavailable for this mode.");
                    NOTE_NON_FORMULA
                };
                ui.label(note);
                let components = composed_formula(formula, state);
                let mut any_fallback = false;
                egui::ScrollArea::vertical()
                    .max_height(body_height)
                    .min_scrolled_height(body_height)
                    .auto_shrink([true, true])
                    .show(ui, |ui| {
                        // Use the scroll content directly so tall math can size its row.
                        for component in &components {
                            let tex = crate::cas_tex::linear_to_tex(component);
                            let typeset = crate::ui::math_view::paint_tex_or_linear(
                                ui,
                                tex.as_deref(),
                                component,
                            );
                            any_fallback |= !typeset;
                        }
                    });
                if any_fallback {
                    ui.label(format!("{FALLBACK_LABEL}: unsupported or clipped notation"));
                }
                ui.weak(
                    "Parameters and time use their committed values; this is the formula, not a sample.",
                );
                None
            }).inner
        },
    );
    if close {
        panel.dismiss();
    }
    if reset {
        panel.reset_position();
    }
    response
}
