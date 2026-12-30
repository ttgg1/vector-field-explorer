//! The keyboard & mouse reference (ticket 18).
//!
//! One table is the single source of strings for both surfaces: the compact
//! overlay anchored in the viewport's bottom-left corner (active mode + global
//! bindings) and the Help menu's window (all three groups; ticket 28 keeps it
//! as the only help menu entry). The overlay's visibility is a persisted
//! [`crate::ui::layout::LayoutState`] flag, visible on first run; its ×, `F1`,
//! `?` and `Esc` all toggle or dismiss it.

use eframe::egui;

use crate::interaction::Bindings;
use crate::ui::menu::{self, MenuAction};

/// Font size of the help window/overlay title, in points (ticket 28).
pub const HELP_WINDOW_TITLE_SIZE: f32 = 16.0;
/// Font size of a help section heading, in points (ticket 28).
pub const HELP_SECTION_TITLE_SIZE: f32 = 15.0;
/// Font size of one binding row, in points (ticket 28).
pub const HELP_ROW_SIZE: f32 = 12.0;

/// The size of one help heading, in points.
///
/// `egui::RichText` keeps its fields private, so the shared table and the
/// typography test in `tests/help_overlay_test.rs` meet on this tiny value
/// instead. Emphasis is a colour, not part of the size (see
/// [`window_heading_color`] and [`OVERLAY_HEADING_COLOR`]).
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HelpHeadingStyle {
    pub size: f32,
}

/// The size of a section heading (`3D view`, `2D view`, `Global`).
///
/// Public only so the typography test can prove the shared table reads
/// [`HELP_SECTION_TITLE_SIZE`] rather than a literal; the render path is the
/// sole caller in the app.
#[doc(hidden)]
pub fn section_heading_style() -> HelpHeadingStyle {
    HelpHeadingStyle {
        size: HELP_SECTION_TITLE_SIZE,
    }
}

/// Fixed heading colour for the compact overlay.
///
/// The overlay sits on its own fixed dark translucent fill in both themes, so
/// it cannot use the theme's strong text colour (black in the light theme).
/// This grey stays clearly brighter than the 185/155/150 row/footer greys.
pub const OVERLAY_HEADING_COLOR: egui::Color32 = egui::Color32::from_gray(235);

/// Heading colour for the Help window and its title.
///
/// The window sits on the theme background, so egui's strong text colour is the
/// right emphasis there: light in dark mode, dark in light mode. egui 0.37 has
/// no bold face, so the ticket's "bold" is this stronger text colour. It is
/// applied explicitly because an explicit [`egui::RichText::color`] wins over
/// [`egui::RichText::strong`]; passing this value keeps the emphasis real and
/// lets the typography test pin it.
#[doc(hidden)]
pub fn window_heading_color(visuals: &egui::Visuals) -> egui::Color32 {
    visuals.strong_text_color()
}

/// One documented input: the key or mouse gesture, and what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpRow {
    pub input: &'static str,
    pub action: &'static str,
}

/// One titled group of rows. The overlay shows one view group plus Global; the
/// Help window shows every group in [`HELP_SECTIONS`] order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpSection {
    pub title: &'static str,
    pub rows: &'static [HelpRow],
}

/// The fly-mode key hint (ticket 46): the input token and its action, split the
/// same way as every other help row. Concatenated they spell the line shown in
/// the overlay.
pub const FLY_HELP_INPUT: &str = "C";
pub const FLY_HELP_ACTION: &str =
    "fly · WASD move · Q/E down/up · Shift boost · mouse look · Esc exit · Camera toggles it";

/// The streamline seed-mode line (ticket 50 ruling): a short row under the
/// click entry, with the off-state explanation living in the tooltip so the
/// compact overlay does not grow a paragraph.
pub const SEED_HELP_INPUT: &str = "Seed:";
pub const SEED_HELP_ACTION: &str = "auto | click";
pub const SEED_HELP_TOOLTIP: &str = "Off hides both seed sources and disables click seeding";

/// The left-click action selector line (ticket 60): the selector lives in the
/// Features panel, and each choice is a no-op while its feature is off.
pub const LEFT_CLICK_HELP_INPUT: &str = "Left click:";
pub const LEFT_CLICK_HELP_ACTION: &str = "seed streamline | add particles";
pub const LEFT_CLICK_HELP_TOOLTIP: &str =
    "Choose the left-click action in Features; each does nothing while its feature is off";

const ROWS_3D: &[HelpRow] = &[
    HelpRow {
        input: "Left-drag",
        action: "Orbit",
    },
    HelpRow {
        input: "Right-drag",
        action: "Orbit",
    },
    HelpRow {
        input: "Middle-drag",
        action: "Pan",
    },
    HelpRow {
        input: "Shift + right-drag",
        action: "Pan",
    },
    HelpRow {
        input: "Wheel / pinch",
        action: "Zoom",
    },
    HelpRow {
        input: "Double-click",
        action: "Reset view",
    },
    HelpRow {
        input: "Arrow keys",
        action: "Orbit",
    },
    HelpRow {
        input: "Shift + arrows",
        action: "Pan",
    },
    HelpRow {
        input: "+ / -",
        action: "Zoom in / out",
    },
    HelpRow {
        input: "R",
        action: "Reset view",
    },
    HelpRow {
        input: "F",
        action: "Fit domain",
    },
    HelpRow {
        input: "Click",
        action: "Per Left click setting",
    },
    HelpRow {
        input: LEFT_CLICK_HELP_INPUT,
        action: LEFT_CLICK_HELP_ACTION,
    },
    HelpRow {
        input: "S",
        action: "Seed streamline at pointer",
    },
    HelpRow {
        input: "P",
        action: "Particle burst at pointer",
    },
    HelpRow {
        input: SEED_HELP_INPUT,
        action: SEED_HELP_ACTION,
    },
    HelpRow {
        input: FLY_HELP_INPUT,
        action: FLY_HELP_ACTION,
    },
];

const ROWS_2D: &[HelpRow] = &[
    HelpRow {
        input: "Left / right-drag",
        action: "Pan",
    },
    HelpRow {
        input: "Middle-drag",
        action: "Pan",
    },
    HelpRow {
        input: "Wheel / pinch",
        action: "Zoom",
    },
    HelpRow {
        input: "Double-click",
        action: "Reset view",
    },
    HelpRow {
        input: "Arrow keys",
        action: "Pan",
    },
    HelpRow {
        input: "Shift + arrows",
        action: "Pan faster",
    },
    HelpRow {
        input: "+ / -",
        action: "Zoom in / out",
    },
    HelpRow {
        input: "R",
        action: "Reset view",
    },
    HelpRow {
        input: "F",
        action: "Fit domain",
    },
    HelpRow {
        input: "Click",
        action: "Per Left click setting",
    },
    HelpRow {
        input: LEFT_CLICK_HELP_INPUT,
        action: LEFT_CLICK_HELP_ACTION,
    },
    HelpRow {
        input: "S",
        action: "Seed streamline at pointer",
    },
    HelpRow {
        input: "P",
        action: "Particle burst at pointer",
    },
    HelpRow {
        input: SEED_HELP_INPUT,
        action: SEED_HELP_ACTION,
    },
];

/// A rendered help row whose input is read from the live bindings at draw
/// time. The Global group is generated rather than stored statically, so a
/// remap is visible in both help surfaces.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRow {
    pub input: String,
    pub action: &'static str,
}

/// The Global group's live rows. Doc-hidden so the help tests can pin the
/// default chords without duplicating the label formatting.
#[doc(hidden)]
pub fn live_global_rows(bindings: &Bindings) -> Vec<LiveRow> {
    let label = |action: MenuAction| {
        menu::shortcut_label(action, bindings).unwrap_or_else(|| "Unbound".to_owned())
    };
    let play = bindings
        .chord(crate::interaction::InteractionAction::PlayPause)
        .map(menu::chord_shortcut_label)
        .unwrap_or_else(|| "Unbound".to_owned());
    let help = label(MenuAction::ToggleHelp);
    let controls = label(MenuAction::ToggleControls);
    let presets = label(MenuAction::TogglePresets);
    let screenshot = label(MenuAction::ExportScreenshot);
    let copy = label(MenuAction::CopyFormula);
    let undo = label(MenuAction::Undo);
    let redo = label(MenuAction::Redo);
    let quit = label(MenuAction::Quit);
    let interaction = label(MenuAction::ToggleInteractionPanel);
    vec![
        LiveRow {
            input: play,
            action: "Play/pause simulation; particles follow the clock",
        },
        LiveRow {
            input: format!("{help} / ?"),
            action: "Toggle help",
        },
        LiveRow {
            input: format!("{controls} / {presets}"),
            action: "Toggle panels (not while typing)",
        },
        LiveRow {
            input: interaction,
            action: "Toggle the Interaction panel (not while typing)",
        },
        LiveRow {
            input: screenshot,
            action: "Export screenshot",
        },
        LiveRow {
            input: copy,
            action: "Copy formula",
        },
        LiveRow {
            input: undo,
            action: "Undo document edit (not while typing in a text field)",
        },
        LiveRow {
            input: redo,
            action: "Redo document edit (not while typing in a text field)",
        },
        LiveRow {
            input: quit,
            action: "Quit",
        },
        LiveRow {
            input: "Esc".to_owned(),
            action: "Close dialogs / dismiss help",
        },
    ]
}

/// Scalar-plot-specific notes. Kept as a separate section so the vector
/// binding table (and its pinned three groups) stays exactly as reviewed; the
/// Help window appends this section after Global.
pub static SCALAR_HELP_SECTION: HelpSection = HelpSection {
    title: "Scalar plots",
    rows: SCALAR_HELP_ROWS,
};

pub static SCALAR_HELP_ROWS: &[HelpRow] = &[
    HelpRow {
        input: "t",
        action: "shared simulated time in curve/surface formulas",
    },
    HelpRow {
        input: "Space",
        action: "play/pause the shared clock (animated scalar or other consumer)",
    },
    HelpRow {
        input: "Loop",
        action: "wrap shared time at the transport period",
    },
    HelpRow {
        input: "Invalid edit",
        action: "last mesh stays; the clock may keep running until the text is valid",
    },
    HelpRow {
        input: "SVG export",
        action: crate::screenshot::SCALAR_SVG_MESSAGE,
    },
    HelpRow {
        input: "Surface backfaces",
        action: "Backface culling: one-sided meshes disappear when viewed from behind",
    },
    HelpRow {
        input: "Coarse mesh",
        action: "possible holes or false gaps; sampling is a display heuristic, not a continuity proof",
    },
    HelpRow {
        input: "Line width",
        action: "curve width is in world units, not screen pixels",
    },
    HelpRow {
        input: "Charge examples",
        action: "epsilon 0.1 regularizes the singularity",
    },
    HelpRow {
        input: "Example formulas",
        action: "illustrative and dimensionless, not a physical solver or unit system",
    },
];

/// The scalar help rows, exposed for the Help window and tests.
pub fn scalar_help_rows() -> &'static [HelpRow] {
    SCALAR_HELP_ROWS
}

/// Source-mode-specific notes. Kept as a separate section so the scalar and
/// binding tables stay exactly as reviewed; the Help window appends this
/// section after Scalar plots.
pub static SOURCES_HELP_SECTION: HelpSection = HelpSection {
    title: "Sources",
    rows: SOURCES_HELP_ROWS,
};

pub static SOURCES_HELP_ROWS: &[HelpRow] = &[
    HelpRow {
        input: "Formula | Sources",
        action: "modes keep separate state; switching never merges a formula vector and a source vector",
    },
    HelpRow {
        input: "Sources",
        action: "build a mixed electric/current scene; all eight source kinds have editors",
    },
    HelpRow {
        input: "E / B / Both",
        action: "Both gives E and B their own family colour; they are never summed or share one magnitude scale",
    },
    HelpRow {
        input: "Softening",
        action: "one scene-wide value 1e-6..=1.0; part of the teaching model, not a physical radius",
    },
    HelpRow {
        input: "Accuracy not met",
        action: "hidden by default; opt in to draw finite accuracy not met results only",
    },
    HelpRow {
        input: "Unavailable / non-finite",
        action: "never drawn, even with the accuracy opt-in",
    },
    HelpRow {
        input: "Source glyphs",
        action: "mark each source's kind, position, axis and sign; the 2D slice projects them, dashing off-slice sources",
    },
    HelpRow {
        input: "Source export",
        action: "PNG and SVG carry the softened-model and accuracy-not-met warning; sampling missing means Source sampling unavailable",
    },
    HelpRow {
        input: "Streamlines / particles / click seeds",
        action: "Select Electric to trace softened point charges, finite line charges, charged rings, charged discs, or solid spheres. Select Magnetic to trace softened straight wires or current loops. The Sources panel shows which scenes can trace and how numerical limits apply. Accuracy-not-met samples require the inaccurate-results option, and unavailable samples stop paths. Both displays the families separately. In 2D, enable a plane in 3D first. Sources keeps particles and click seeding off.",
    },
];

/// The source help rows, exposed for the Help window and tests.
pub fn sources_help_rows() -> &'static [HelpRow] {
    SOURCES_HELP_ROWS
}

/// Induction-mode notes. A separate section keeps the binding, scalar and
/// source tables exactly as reviewed; the Help window appends it last.
pub static INDUCTION_HELP_SECTION: HelpSection = HelpSection {
    title: "Induction",
    rows: INDUCTION_HELP_ROWS,
};

pub static INDUCTION_HELP_ROWS: &[HelpRow] = &[
    HelpRow {
        input: "Model",
        action: "quasistatic axisymmetric softened teaching model, not a physical solver",
    },
    HelpRow {
        input: "E",
        action: "reconstructed from the softened vector potential (E = -dA/dt); arbitrary B alone cannot determine E",
    },
    HelpRow {
        input: "Current",
        action: "I(t) = amplitude * cos(2*pi*frequency*t), driven by the shared clock",
    },
    HelpRow {
        input: "Static field",
        action: "zero frequency or zero amplitude gives dI/dt = 0 and therefore zero induced E",
    },
    HelpRow {
        input: "Scope",
        action: "arrows only: streamlines, particles and click seeding stay off in Induction",
    },
    HelpRow {
        input: "CAS",
        action: "native CAS supplies the diagnostic derivative string; the web build uses the same analytic waveform",
    },
    HelpRow {
        input: "Softening",
        action: "one shared scene-wide value; editing it affects Sources and Induction",
    },
];

/// The induction help rows, exposed for the Help window and tests.
pub fn induction_help_rows() -> &'static [HelpRow] {
    INDUCTION_HELP_ROWS
}

/// Materials-mode notes. The rows live in `ui::material_panel` so the panel,
/// Help window and tests share one table.
pub static MATERIALS_HELP_SECTION: HelpSection = HelpSection {
    title: "Materials",
    rows: crate::ui::material_panel::MATERIAL_HELP_ROWS,
};

/// Maxwell-mode notes. The rows live in `ui::maxwell_panel` so the panel, Help
/// window and tests share one table.
pub static MAXWELL_HELP_SECTION: HelpSection = HelpSection {
    title: "Maxwell",
    rows: crate::ui::maxwell_panel::MAXWELL_HELP_ROWS,
};

/// The three groups, in window order. The two view groups are static; Global
/// is generated from the live bindings by [`live_global_rows`], so only its
/// heading lives here. A `static` (not a `const`) so the overlay and the window
/// can be proven to hand back the very same allocation.
pub static HELP_SECTIONS: &[HelpSection] = &[
    HelpSection {
        title: "3D view",
        rows: ROWS_3D,
    },
    HelpSection {
        title: "2D view",
        rows: ROWS_2D,
    },
    HelpSection {
        title: "Global",
        rows: &[],
    },
];

/// Every static (3D/2D) row; Global is generated, not stored.
pub fn all_rows() -> Vec<HelpRow> {
    HELP_SECTIONS
        .iter()
        .flat_map(|section| section.rows.iter().copied())
        .collect()
}

/// The sections the viewport overlay shows: the active view's bindings, then
/// Global. The Help window keeps all three groups from [`HELP_SECTIONS`].
pub fn sections_for(mode_3d: bool) -> [&'static HelpSection; 2] {
    let active = if mode_3d {
        &HELP_SECTIONS[0]
    } else {
        &HELP_SECTIONS[1]
    };
    [active, &HELP_SECTIONS[2]]
}

/// The overlay's flattened static rows for the current mode. Global rows are
/// generated separately and must be read through [`live_global_rows`].
pub fn rows_for(mode_3d: bool) -> Vec<HelpRow> {
    sections_for(mode_3d)
        .iter()
        .flat_map(|section| section.rows.iter().copied())
        .collect()
}

/// The formula-syntax reminder, kept apart from the binding table because it
/// is not an input. Both help surfaces show it under the Global group.
pub const FORMULA_HINT: &str = "Formula: (fx, fy) or (fx, fy, fz), e.g. (-y, x)";

/// The 2D plane-slice note: a three-component field in 2D shows the selected
/// plane, traces its projected flow (the normal component is omitted), and `F`
/// fits the flat local frame. Changing the plane drops the old click seeds.
pub const PLANE_SLICE_HINT: &str = "3D field in 2D: selected plane slice · projected flow (normal component omitted) · F fits the slice · changing the plane clears click seeds";

/// The streamline-count note: `0` keeps the density-driven Auto lattice, any
/// explicit count seeds that many lines independently of density.
pub const STREAMLINE_COUNT_HINT: &str = "Streamline count: 0 = Auto (density-driven); 1–4096 seeds exactly that many lines independent of density";

/// A help title, in the same 16 pt emphasized style on both help surfaces.
/// The caller passes the surface's heading colour: the fixed overlay grey or
/// the Help window's theme strong colour.
fn title_text(text: &str, heading_color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .size(HELP_WINDOW_TITLE_SIZE)
        .color(heading_color)
}

fn table(
    ui: &mut egui::Ui,
    sections: &[&'static HelpSection],
    global_rows: &[LiveRow],
    heading_color: egui::Color32,
) {
    let heading_style = section_heading_style();
    for (index, section) in sections.iter().enumerate() {
        if index > 0 {
            ui.add_space(4.0);
        }
        let heading = egui::RichText::new(section.title)
            .size(heading_style.size)
            .color(heading_color);
        // Wrap inside the width the table already has: a bigger heading must
        // never widen the overlay.
        ui.add(egui::Label::new(heading).wrap());
        egui::Grid::new(("help_grid", section.title))
            .num_columns(2)
            .spacing([12.0, 1.0])
            .show(ui, |ui| {
                if section.title == "Global" {
                    for row in global_rows {
                        ui.label(
                            egui::RichText::new(&row.input)
                                .size(HELP_ROW_SIZE)
                                .color(egui::Color32::from_gray(185)),
                        );
                        ui.label(
                            egui::RichText::new(row.action)
                                .size(HELP_ROW_SIZE)
                                .color(egui::Color32::from_gray(155)),
                        );
                        ui.end_row();
                    }
                } else {
                    for row in section.rows {
                        ui.label(
                            egui::RichText::new(row.input)
                                .size(HELP_ROW_SIZE)
                                .color(egui::Color32::from_gray(185)),
                        );
                        let action = ui.label(
                            egui::RichText::new(row.action)
                                .size(HELP_ROW_SIZE)
                                .color(egui::Color32::from_gray(155)),
                        );
                        if row.input == SEED_HELP_INPUT {
                            action.on_hover_text(SEED_HELP_TOOLTIP);
                        } else if row.input == LEFT_CLICK_HELP_INPUT {
                            action.on_hover_text(LEFT_CLICK_HELP_TOOLTIP);
                        }
                        ui.end_row();
                    }
                }
            });
    }
    ui.add_space(4.0);
    for note in [FORMULA_HINT, PLANE_SLICE_HINT, STREAMLINE_COUNT_HINT] {
        ui.add(
            egui::Label::new(
                egui::RichText::new(note)
                    .size(11.0)
                    .color(egui::Color32::from_gray(150)),
            )
            .wrap(),
        );
    }
}

/// Draw the compact overlay anchored at `anchor` (the viewport's bottom-left
/// corner in global coordinates). It shows the active view's bindings plus the
/// global ones; the Help window carries the full table. Returns true when the
/// user dismissed it, so the caller can persist the new visibility.
pub fn show(ctx: &egui::Context, anchor: egui::Pos2, mode_3d: bool) -> bool {
    show_with_bindings(ctx, anchor, mode_3d, &Bindings::default_bindings())
}

/// [`show`] with the live bindings driving the Global rows.
pub fn show_with_bindings(
    ctx: &egui::Context,
    anchor: egui::Pos2,
    mode_3d: bool,
    bindings: &Bindings,
) -> bool {
    let mut dismissed = false;
    let global_rows = live_global_rows(bindings);
    egui::Area::new(egui::Id::unique("help_overlay"))
        .fixed_pos(anchor)
        .pivot(egui::Align2::LEFT_BOTTOM)
        .order(egui::Order::Foreground)
        .interactable(true)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(egui::Color32::from_black_alpha(140))
                .inner_margin(egui::Margin::same(8))
                .corner_radius(egui::CornerRadius::same(6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        // The help table can be wider than a phone. Keep its
                        // dismiss button on-screen without rescaling that table.
                        ui.set_max_width((ui.ctx().content_rect().width() - 16.0).max(0.0));
                        ui.label(title_text("Mouse & keyboard", OVERLAY_HEADING_COLOR));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            dismissed = ui
                                .add(
                                    egui::Button::new("×")
                                        .min_size(super::style_panel::button_min_size(ui)),
                                )
                                .on_hover_text("Hide the help overlay (F1)")
                                .clicked();
                        });
                    });
                    let sections = sections_for(mode_3d);
                    table(ui, &sections, &global_rows, OVERLAY_HEADING_COLOR);
                });
        });
    dismissed
}

/// The Help menu's window: the same table, all three groups. `open` is the
/// window's visibility flag (the menu action sets it, the × clears it).
pub fn help_window(ctx: &egui::Context, open: &mut bool) {
    help_window_with_bindings(ctx, open, &Bindings::default_bindings());
}

/// [`help_window`] with the live bindings driving the Global rows.
pub fn help_window_with_bindings(ctx: &egui::Context, open: &mut bool, bindings: &Bindings) {
    help_window_inner(ctx, open, bindings, None);
}

/// [`help_window_with_bindings`] plus the optional Griffiths branch entry.
/// `branch_requested` is set when the learner asks for the four-route picker.
pub fn help_window_with_branch(
    ctx: &egui::Context,
    open: &mut bool,
    bindings: &Bindings,
    branch_requested: &mut bool,
) {
    help_window_inner(ctx, open, bindings, Some(branch_requested));
}

/// The shared Help window body. The branch row is drawn only when the caller
/// can act on it; the legacy bindings-only path must not show an inert button.
fn help_window_inner(
    ctx: &egui::Context,
    open: &mut bool,
    bindings: &Bindings,
    branch_requested: Option<&mut bool>,
) {
    let heading_color = window_heading_color(&ctx.style_of(ctx.theme()).visuals);
    let global_rows = live_global_rows(bindings);
    egui::Window::new(title_text("Keyboard & mouse", heading_color))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            if let Some(requested) = branch_requested {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Practice an optional electrodynamics problem:");
                    if ui
                        .button(crate::ui::griffiths::GRIFFITHS_PICKER_TITLE)
                        .on_hover_text("Open the four-route Griffiths picker")
                        .clicked()
                    {
                        *requested = true;
                    }
                });
                ui.separator();
            }
            let mut all: Vec<&'static HelpSection> = HELP_SECTIONS.iter().collect();
            all.push(&SCALAR_HELP_SECTION);
            all.push(&SOURCES_HELP_SECTION);
            all.push(&INDUCTION_HELP_SECTION);
            all.push(&MATERIALS_HELP_SECTION);
            all.push(&MAXWELL_HELP_SECTION);
            all.push(&crate::ui::ode_panel::ODE_HELP_SECTION);
            table(ui, &all, &global_rows, heading_color);
        });
}
