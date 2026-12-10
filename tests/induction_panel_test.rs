//! Task 3: the responsive Induction panel, the adapter selector and the help
//! rows. Widget assertions use the same headless-accesskit helpers as
//! `plot_ui_test.rs`; the rail check drives a real `VfApp` frame.

use eframe::egui;
use glam::Vec3;

use crate::support;

use vector_field_explorer::VfApp;
use vector_field_explorer::field_probe::{CirculationLoop, LoopKind};
use vector_field_explorer::source_scene::FieldMode;
use vector_field_explorer::ui::formula_bar::{self, FormulaBarState};
use vector_field_explorer::ui::help_overlay::induction_help_rows;
use vector_field_explorer::ui::induction_panel::{self, InductionPanelState};
use vector_field_explorer::ui::layout::{SheetSize, SheetState};
use vector_field_explorer::ui::sidebar::{self, Controls};
use vector_field_explorer::viewmodel::State;

const FARADAY_HEADING: &str = "Faraday check: ∮E·dl vs −dΦB/dt";
const SAMPLING_HEADING: &str = "Sampling method & one-period readings";

struct WidgetNode {
    role: egui::Role,
    label: String,
    rect: egui::Rect,
    disabled: bool,
}

fn nodes(output: &egui::FullOutput) -> Vec<WidgetNode> {
    let Some(update) = output.platform_output.accesskit_update.as_ref() else {
        return Vec::new();
    };
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            let label = node
                .label()
                .or_else(|| node.value())
                .unwrap_or_default()
                .to_owned();
            Some(WidgetNode {
                role: node.role(),
                label,
                rect: egui::Rect::from_min_max(
                    egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                    egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                ),
                disabled: node.is_disabled(),
            })
        })
        .collect()
}

fn find<'a>(nodes: &'a [WidgetNode], label: &str) -> Option<&'a WidgetNode> {
    nodes.iter().find(|node| node.label == label)
}

fn has(nodes: &[WidgetNode], label: &str) -> bool {
    find(nodes, label).is_some()
}

fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(pos),
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        },
    ]
}

fn has_label_containing(output: &egui::FullOutput, needle: &str) -> bool {
    nodes(output).iter().any(|node| node.label.contains(needle))
}

fn labels_containing(output: &egui::FullOutput, needle: &str) -> Vec<String> {
    nodes(output)
        .into_iter()
        .map(|node| node.label)
        .filter(|label| label.contains(needle))
        .collect()
}

fn spin_button_right_of(nodes: &[WidgetNode], label: &str) -> Option<egui::Rect> {
    let label = find(nodes, label)?.rect;
    nodes
        .iter()
        .filter(|node| node.role == egui::Role::SpinButton)
        .filter(|node| (node.rect.center().y - label.center().y).abs() < 8.0)
        .filter(|node| node.rect.left() >= label.right() - 2.0)
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .map(|node| node.rect)
}

fn app_frame(
    ctx: &egui::Context,
    app: &mut VfApp,
    width: f32,
    height: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut frame = eframe::Frame::_new_kittest();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, height),
            )),
            events,
            ..Default::default()
        },
        |ui| eframe::App::ui(app, ui, &mut frame),
    );
    output.textures_delta.clear();
    output
}

fn app_idle(ctx: &egui::Context, app: &mut VfApp, width: f32, height: f32) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = app_frame(ctx, app, width, height, Vec::new());
    }
    app_frame(ctx, app, width, height, Vec::new())
}

fn click_app_pos(ctx: &egui::Context, app: &mut VfApp, width: f32, height: f32, pos: egui::Pos2) {
    for pressed in [true, false] {
        let _ = app_frame(ctx, app, width, height, pointer(pos, pressed));
    }
}

fn click_app_label(ctx: &egui::Context, app: &mut VfApp, width: f32, height: f32, label: &str) {
    let output = app_idle(ctx, app, width, height);
    let painted = nodes(&output);
    let pos = painted
        .iter()
        .find(|node| node.label == label)
        .unwrap_or_else(|| panic!("{label:?} is reachable"))
        .rect
        .center();
    click_app_pos(ctx, app, width, height, pos);
    let _ = app_idle(ctx, app, width, height);
}

/// Use the real Frequency DragValue: focus it, type the replacement and commit
/// with Enter, exactly like a student editing the drive.
fn edit_app_spin(
    ctx: &egui::Context,
    app: &mut VfApp,
    width: f32,
    height: f32,
    label: &str,
    text: &str,
) {
    let output = app_idle(ctx, app, width, height);
    let painted = nodes(&output);
    let rect = spin_button_right_of(&painted, label)
        .unwrap_or_else(|| panic!("{label} has a spin button"));
    click_app_pos(ctx, app, width, height, rect.center());
    let _ = app_idle(ctx, app, width, height);
    let _ = app_frame(
        ctx,
        app,
        width,
        height,
        vec![egui::Event::Text(text.to_owned())],
    );
    let _ = app_frame(
        ctx,
        app,
        width,
        height,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let _ = app_idle(ctx, app, width, height);
}

fn circle(radius: f32, segments: u32) -> CirculationLoop {
    CirculationLoop {
        kind: LoopKind::Circle,
        center: Vec3::ZERO,
        axis: Vec3::Z,
        size: Vec3::splat(radius * 2.0),
        segments,
    }
}

fn context() -> egui::Context {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    ctx
}

fn run_frame(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    events: Vec<egui::Event>,
    draw: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, height),
            )),
            events,
            ..Default::default()
        },
        draw,
    );
    output.textures_delta.clear();
    output
}

#[test]
fn induction_panel_wide_and_compact_expose_all_controls() {
    for (width, compact) in [(1200.0, false), (390.0, true)] {
        let ctx = context();
        let mut panel = InductionPanelState::default();
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Induction);
        let paint = |panel: &mut InductionPanelState, state: &mut State, events| {
            run_frame(&ctx, width, 900.0, events, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let _ = induction_panel::show(ui, panel, state, compact);
                });
            })
        };

        let output = paint(&mut panel, &mut state, Vec::new());
        let painted = nodes(&output);
        for label in [
            "Current loop",
            "Finite solenoid",
            "Amplitude",
            "Frequency",
            "Electric",
            "Magnetic",
            "Both",
            "Fit",
        ] {
            assert!(has(&painted, label), "{width} pt is missing {label}");
        }
        let top = |label: &str| {
            find(&painted, label)
                .unwrap_or_else(|| panic!("{width} pt is missing {label}"))
                .rect
                .top()
        };
        let faraday = top(FARADAY_HEADING);
        for label in [
            "Current loop",
            "Finite solenoid",
            "Amplitude",
            "Frequency",
            "Electric",
            "Magnetic",
            "Both",
            "Fit",
        ] {
            assert!(
                top(label) < faraday,
                "{width} pt: {label} must stay above the Faraday check"
            );
        }
        let geometry = top("Geometry");
        let numerical = top("Numerical settings & reset");
        assert!(
            faraday < geometry && geometry < numerical,
            "{width} pt: Faraday, then Geometry, then Numerical settings"
        );
        assert_eq!(
            find(&painted, "Fit").expect("Fit button").role,
            egui::Role::Button
        );

        for label in ["Radius", "Softening", "Reset induction section"] {
            assert!(
                !has(&painted, label),
                "{width} pt: {label} must stay inside its disclosure"
            );
        }

        // Open the real Geometry header and reveal the shared radius.
        let geometry = find(&painted, "Geometry")
            .expect("Geometry header")
            .rect
            .center();
        let _ = paint(&mut panel, &mut state, pointer(geometry, true));
        let _ = paint(&mut panel, &mut state, pointer(geometry, false));
        let output = paint(&mut panel, &mut state, Vec::new());
        let painted = nodes(&output);
        assert!(
            has(&painted, "Radius"),
            "{width} pt: Geometry exposes Radius"
        );

        // Finite solenoid adds the applicable geometry.
        let solenoid = find(&painted, "Finite solenoid")
            .expect("Finite solenoid selector")
            .rect
            .center();
        let _ = paint(&mut panel, &mut state, pointer(solenoid, true));
        let _ = paint(&mut panel, &mut state, pointer(solenoid, false));
        let output = paint(&mut panel, &mut state, Vec::new());
        let painted = nodes(&output);
        assert!(
            has(&painted, "Length"),
            "{width} pt: solenoid exposes Length"
        );
        assert!(has(&painted, "Turns"), "{width} pt: solenoid exposes Turns");

        let loop_pos = find(&painted, "Current loop")
            .expect("Current loop selector")
            .rect
            .center();
        let _ = paint(&mut panel, &mut state, pointer(loop_pos, true));
        let _ = paint(&mut panel, &mut state, pointer(loop_pos, false));
        let output = paint(&mut panel, &mut state, Vec::new());
        let painted = nodes(&output);
        assert!(
            !has(&painted, "Length") && !has(&painted, "Turns"),
            "{width} pt: loop geometry hides the solenoid fields"
        );

        // Open the real numerical disclosure and reveal softening and reset.
        let numerical = find(&painted, "Numerical settings & reset")
            .expect("Numerical settings header")
            .rect
            .center();
        let _ = paint(&mut panel, &mut state, pointer(numerical, true));
        let _ = paint(&mut panel, &mut state, pointer(numerical, false));
        let output = paint(&mut panel, &mut state, Vec::new());
        let painted = nodes(&output);
        assert!(
            has(&painted, "Softening"),
            "{width} pt: Softening is reachable"
        );
        assert!(
            has(&painted, "Reset induction section"),
            "{width} pt: Reset is reachable"
        );
    }
}

#[test]
fn formula_bar_selects_induction_and_hides_the_formula_editor() {
    let ctx = context();
    let mut state = State::new(true);
    let mut bar = FormulaBarState::default();
    let mut output = run_frame(&ctx, 1200.0, 200.0, Vec::new(), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false);
    });
    let induction = find(&nodes(&output), "Induction")
        .expect("Induction selector")
        .rect;
    run_frame(
        &ctx,
        1200.0,
        200.0,
        pointer(induction.center(), true),
        |ui| {
            formula_bar::show(ui, &mut state, &mut bar, false);
        },
    );
    output = run_frame(
        &ctx,
        1200.0,
        200.0,
        pointer(induction.center(), false),
        |ui| {
            formula_bar::show(ui, &mut state, &mut bar, false);
        },
    );
    assert_eq!(state.field_mode, FieldMode::Induction);
    let nodes = nodes(&output);
    assert!(
        !has(&nodes, "Field formula"),
        "the formula editor is hidden"
    );
    assert!(has(&nodes, "Induction scene summary"));
}

#[test]
fn open_induction_button_requests_the_panel() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Induction);
    let mut bar = FormulaBarState::default();
    let output = run_frame(&ctx, 1200.0, 200.0, Vec::new(), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false);
    });
    let button = find(&nodes(&output), "Open induction")
        .expect("Open induction button")
        .rect
        .center();
    run_frame(&ctx, 1200.0, 200.0, pointer(button, true), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false);
    });
    run_frame(&ctx, 1200.0, 200.0, pointer(button, false), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false);
    });
    assert!(bar.open_induction, "the button requests the panel");
}

#[test]
fn edits_validate_and_keep_the_last_valid_scene() {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Induction);
    let valid = state.induction.clone();
    let mut panel = InductionPanelState::default();
    panel.scene.radius = -1.0;
    assert!(!panel.commit(&mut state));
    assert_eq!(state.induction, valid, "invalid geometry is not committed");
    assert!(panel.error.as_deref().unwrap_or("").contains("radius"));

    // The rejected draft keeps the actionable error painted beside the model
    // controls while the committed scene keeps the last valid arrows.
    let ctx = context();
    let output = run_frame(&ctx, 1200.0, 900.0, Vec::new(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let _ = induction_panel::show(ui, &mut panel, &mut state, false);
        });
    });
    let painted = nodes(&output);
    let error = painted
        .iter()
        .find(|node| node.label.contains("radius"))
        .expect("the rejected radius is named");
    let faraday = find(&painted, FARADAY_HEADING)
        .expect("Faraday heading")
        .rect
        .top();
    assert!(
        error.rect.top() < faraday,
        "the rejected-input error stays with the model above the check"
    );
    assert_eq!(
        state.induction, valid,
        "the last valid scene stays committed"
    );

    panel.scene = valid.clone();
    panel.scene.amplitude = 2.5;
    assert!(panel.commit(&mut state));
    assert_eq!(state.induction.amplitude, 2.5);
    assert!(panel.error.is_none());
}

#[test]
fn rejected_drive_edit_keeps_geometry_ranges_active() {
    let ctx = context();
    let mut panel = InductionPanelState::default();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Induction);
    // A rejected drive edit names no geometry field, so the geometry ranges
    // must stay active and still clamp a typed value into the valid scene.
    panel.error = Some("induction frequency must be finite and non-negative".to_owned());

    let paint = |panel: &mut InductionPanelState, state: &mut State, events| {
        run_frame(&ctx, 1200.0, 900.0, events, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = induction_panel::show(ui, panel, state, false);
            });
        })
    };

    let output = paint(&mut panel, &mut state, Vec::new());
    let geometry = find(&nodes(&output), "Geometry")
        .expect("Geometry header")
        .rect
        .center();
    let _ = paint(&mut panel, &mut state, pointer(geometry, true));
    let _ = paint(&mut panel, &mut state, pointer(geometry, false));

    let output = paint(&mut panel, &mut state, Vec::new());
    let radius = spin_button_right_of(&nodes(&output), "Radius")
        .expect("Radius spin button")
        .center();
    let _ = paint(&mut panel, &mut state, pointer(radius, true));
    let _ = paint(&mut panel, &mut state, pointer(radius, false));
    let _ = paint(&mut panel, &mut state, Vec::new());
    let _ = paint(
        &mut panel,
        &mut state,
        vec![egui::Event::Text("-5".to_owned())],
    );
    let _ = paint(
        &mut panel,
        &mut state,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let _ = paint(&mut panel, &mut state, Vec::new());

    assert!(
        (state.induction.radius - 0.01).abs() < 1e-9,
        "the active radius range clamps the typed value and commits it, got {}",
        state.induction.radius
    );
}

#[test]
fn help_explains_assumptions_clock_and_arrow_scope() {
    let text = induction_help_rows()
        .iter()
        .map(|row| format!("{} {}", row.input, row.action))
        .collect::<Vec<_>>()
        .join(" ");
    for needle in [
        "quasistatic",
        "vector potential",
        "shared clock",
        "arrows only",
        "arbitrary B",
    ] {
        assert!(text.contains(needle), "help is missing {needle}");
    }
}

#[test]
fn features_controls_are_disabled_in_induction_mode() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Induction);
    let mut controls = Controls::default();
    let output = run_frame(&ctx, 400.0, 1200.0, Vec::new(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            sidebar::show(
                ui,
                &mut state,
                &mut controls,
                &mut vector_field_explorer::seed_layout_library::SeedLayoutLibrary::default(),
            );
        });
    });
    let painted = nodes(&output);
    let streamlines = find(&painted, "Streamlines").expect("Streamlines control");
    assert!(
        streamlines.disabled,
        "streamline controls are disabled in Induction"
    );
    assert!(
        has(
            &painted,
            "Arrows only: streamlines, particles and click seeding stay off in Induction.",
        ),
        "Induction features explanation is shown"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cas_apply_refuses_induction_mode() {
    use vector_field_explorer::ui::cas_panel::{CasPanelState, Operation};
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Induction);
    let formula = state.formula.clone();
    let mut panel = CasPanelState::default();
    panel.input = "x^2+y^2+z^2".into();
    panel.operation = Operation::Gradient;
    panel.refresh(3);
    assert!(!panel.apply(&mut state, 3));
    assert_eq!(state.formula, formula);
}

#[test]
fn app_applies_the_open_induction_request_in_both_layouts() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Induction);
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |app: &mut VfApp, width: f32| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 900.0),
                )),
                ..Default::default()
            },
            |ui| eframe::App::ui(app, ui, &mut frame),
        );
        out.textures_delta.clear();
        out
    };
    app.bar.open_induction = true;
    render(&mut app, 1200.0);
    assert!(
        app.layout.induction_expanded,
        "wide request expands the rail"
    );

    app.layout.induction_expanded = false;
    app.bar.open_induction = true;
    render(&mut app, 390.0);
    assert_eq!(
        app.sheet,
        SheetState::Induction,
        "compact request opens the induction sheet"
    );
}

#[test]
fn induction_rail_expands_a_real_app_frame() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Induction);
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |app: &mut VfApp, events: Vec<egui::Event>| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(app, ui, &mut frame),
        );
        out.textures_delta.clear();
        out
    };
    let mut out = render(&mut app, Vec::new());
    for _ in 0..3 {
        out = render(&mut app, Vec::new());
    }
    let rail = rail_bounds(&out, "Induction").expect("Induction rail");
    render(&mut app, pointer(rail.center(), true));
    let out = render(&mut app, pointer(rail.center(), false));
    assert!(app.layout.induction_expanded, "the rail expands the panel");
    assert!(
        has(&nodes(&out), FARADAY_HEADING),
        "the expanded rail paints the induction body"
    );
}

#[test]
fn induction_faraday_readings_follow_drive_and_undo_in_both_layouts() {
    for (width, compact) in [(1200.0, false), (390.0, true)] {
        let ctx = context();
        let mut app = VfApp::new();
        app.layout.help_visible = false;
        app.state.set_field_mode(FieldMode::Induction);
        app.bar.open_induction = true;
        let _ = app_idle(&ctx, &mut app, width, 1200.0);
        if compact {
            assert_eq!(
                app.sheet,
                SheetState::Induction,
                "{width} pt: the compact request opens the sheet"
            );
            app.sheet_expanded = SheetSize::Expanded;
        } else {
            assert!(
                app.layout.induction_expanded,
                "{width} pt: the wide request opens the rail"
            );
        }
        let output = app_idle(&ctx, &mut app, width, 1200.0);
        assert!(has_label_containing(&output, FARADAY_HEADING));

        // No loop yet: direct the student to Field probes, never cached rows.
        click_app_label(&ctx, &mut app, width, 1200.0, FARADAY_HEADING);
        let output = app_idle(&ctx, &mut app, width, 1200.0);
        assert!(
            has_label_containing(&output, "Controls → Field probes"),
            "{width} pt: the empty check names the next step"
        );
        assert!(
            !has_label_containing(&output, "At t ="),
            "{width} pt: no stale numeric rows without a loop"
        );
        assert!(
            !has_label_containing(&output, "∮E·dl   ="),
            "{width} pt: no fake zero circulation without a loop"
        );

        // Seed the valid committed loop from the flux fixture and settle the
        // document history before the drive edit we will undo.
        app.state
            .add_probe_loop(circle(0.5, 16))
            .expect("a valid circulation loop");
        app.clock.set_playing(false);
        app.clock.seek(1.0);
        app.state.set_time(1.0);
        let _ = app_idle(&ctx, &mut app, width, 1200.0);
        assert!(app.state.induction.frequency > 0.0);
        assert!(
            app.history_len() >= 1,
            "{width} pt: the committed loop settles into history"
        );
        let history_before_drive = app.history_len();
        assert!(history_before_drive >= 1);

        let output = app_idle(&ctx, &mut app, width, 1200.0);
        assert!(
            has_label_containing(&output, "∮E·dl   ="),
            "{width} pt: the circulation row is visible"
        );
        assert!(
            has_label_containing(&output, "−dΦB/dt ="),
            "{width} pt: the flux-rate row is visible"
        );
        assert!(
            has_label_containing(&output, "Normalized teaching units"),
            "{width} pt: normalized units stay by the readings"
        );
        assert!(
            has_label_containing(&output, "Resolved"),
            "{width} pt: the comparison status is visible"
        );
        assert!(
            !has_label_containing(&output, "Method: midpoint segments"),
            "{width} pt: the method stays behind its disclosure"
        );
        assert!(
            !has_label_containing(&output, "One period on the shared time axis:"),
            "{width} pt: the table stays behind its disclosure"
        );
        let nonstatic_rows: Vec<String> = labels_containing(&output, " = ");
        assert!(
            nonstatic_rows.iter().any(|row| !row.contains("+0.0000")),
            "{width} pt: a nonzero derivative paints nonzero readings: {nonstatic_rows:?}"
        );

        // The method and one-period table live behind their own disclosure.
        click_app_label(&ctx, &mut app, width, 1200.0, SAMPLING_HEADING);
        let output = app_idle(&ctx, &mut app, width, 1200.0);
        assert!(
            has_label_containing(&output, "Method: midpoint segments"),
            "{width} pt: opening the disclosure shows the method"
        );
        assert!(
            has_label_containing(&output, "One period on the shared time axis:"),
            "{width} pt: opening the disclosure shows the one-period table"
        );

        let previous_frequency = app.state.induction.frequency;
        edit_app_spin(&ctx, &mut app, width, 1200.0, "Frequency", "0.0");
        let output = app_idle(&ctx, &mut app, width, 1200.0);
        assert_eq!(
            app.state.induction.frequency, 0.0,
            "{width} pt: the real Frequency editor sets a static drive"
        );
        let circulation: Vec<String> = labels_containing(&output, "∮E·dl   =");
        assert!(
            circulation.iter().any(|row| row.contains("+0.0000")),
            "{width} pt: static circulation reads zero: {circulation:?}"
        );
        let flux: Vec<String> = labels_containing(&output, "−dΦB/dt =");
        assert!(
            flux.iter().any(|row| row.contains("+0.0000")),
            "{width} pt: static flux rate reads zero: {flux:?}"
        );
        assert!(
            has_label_containing(&output, "Static current: I is constant"),
            "{width} pt: the static explanation replaces the table"
        );
        assert!(
            !has_label_containing(&output, "One period on the shared time axis:"),
            "{width} pt: no animated table for a static drive"
        );

        // A normal Undo restores the exact drive and the nonstatic readings.
        assert!(
            app.undo_document(&ctx),
            "{width} pt: the drive edit is undoable"
        );
        let output = app_idle(&ctx, &mut app, width, 1200.0);
        assert_eq!(
            app.state.induction.frequency, previous_frequency,
            "{width} pt: Undo restores the exact prior frequency"
        );
        let restored_rows: Vec<String> = labels_containing(&output, " = ");
        assert_eq!(
            restored_rows, nonstatic_rows,
            "{width} pt: Undo restores the nonstatic readings"
        );

        // Reversing the session orientation edits neither the loop nor history.
        let loops_before = app.state.probe_loops().to_vec();
        let history_before = app.history_len();
        click_app_label(
            &ctx,
            &mut app,
            width,
            1200.0,
            "Reverse contour and normal (session only)",
        );
        let _ = app_idle(&ctx, &mut app, width, 1200.0);
        assert_eq!(
            app.state.probe_loops(),
            &loops_before[..],
            "{width} pt: the session reversal leaves the committed loop alone"
        );
        assert_eq!(
            app.history_len(),
            history_before,
            "{width} pt: the session reversal adds no history"
        );

        // Losing the loop clears the old readings from the open check.
        assert!(app.state.remove_probe_loop(0));
        let output = app_idle(&ctx, &mut app, width, 1200.0);
        assert!(
            has_label_containing(&output, "Controls → Field probes"),
            "{width} pt: the open check names the next step after removal"
        );
        assert!(
            !has_label_containing(&output, "∮E·dl   ="),
            "{width} pt: old readings are not left behind"
        );
    }
}

#[test]
fn faraday_loop_and_orientation_clicks_refresh_on_the_click_frame() {
    let ctx = context();
    let mut panel = InductionPanelState::default();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Induction);
    // Two committed loops with different sizes so the estimates differ.
    state
        .add_probe_loop(circle(0.5, 16))
        .expect("a valid circulation loop");
    state
        .add_probe_loop(circle(1.25, 16))
        .expect("a valid circulation loop");
    state.set_time(0.3);
    panel.faraday_open = true;

    let paint = |panel: &mut InductionPanelState, state: &mut State, events| {
        run_frame(&ctx, 1200.0, 900.0, events, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = induction_panel::show(ui, panel, state, false);
            });
        })
    };

    // Loop 1 is selected by default; capture its painted estimate.
    let seeded = paint(&mut panel, &mut state, Vec::new());
    let loop1_circulation = labels_containing(&seeded, "∮E·dl   =");
    let loop1_flux = labels_containing(&seeded, "−dΦB/dt =");
    assert!(
        !loop1_circulation.is_empty(),
        "the comparison row is painted"
    );

    // The release frame is the click frame: the painted rows must already
    // belong to Loop 2, not the previous loop.
    let loop2 = find(&nodes(&seeded), "Loop 2")
        .expect("Loop 2 selector")
        .rect
        .center();
    let _ = paint(&mut panel, &mut state, pointer(loop2, true));
    let click = paint(&mut panel, &mut state, pointer(loop2, false));
    let click_circulation = labels_containing(&click, "∮E·dl   =");
    let click_flux = labels_containing(&click, "−dΦB/dt =");
    assert_ne!(
        click_circulation, loop1_circulation,
        "the click frame must repaint the circulation for Loop 2, not keep Loop 1's"
    );
    assert_ne!(
        click_flux, loop1_flux,
        "the click frame must repaint the flux rate for Loop 2, not keep Loop 1's"
    );
    let settled = paint(&mut panel, &mut state, Vec::new());
    assert_eq!(
        click_circulation,
        labels_containing(&settled, "∮E·dl   ="),
        "the click frame already shows the settled Loop 2 circulation"
    );
    assert_eq!(
        click_flux,
        labels_containing(&settled, "−dΦB/dt ="),
        "the click frame already shows the settled Loop 2 flux rate"
    );

    // Reversing the session orientation is also a click-frame change.
    let reverse = find(
        &nodes(&settled),
        "Reverse contour and normal (session only)",
    )
    .expect("reverse checkbox")
    .rect
    .center();
    let _ = paint(&mut panel, &mut state, pointer(reverse, true));
    let click = paint(&mut panel, &mut state, pointer(reverse, false));
    let reversed_circulation = labels_containing(&click, "∮E·dl   =");
    assert_ne!(
        reversed_circulation, click_circulation,
        "the reversal click frame must repaint the circulation with the new orientation"
    );
    let settled = paint(&mut panel, &mut state, Vec::new());
    assert_eq!(
        reversed_circulation,
        labels_containing(&settled, "∮E·dl   ="),
        "the reversal click frame already shows the settled reversed circulation"
    );
}

#[test]
fn closed_faraday_preserves_cached_comparison_after_clock_change() {
    let ctx = context();
    let mut panel = InductionPanelState::default();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Induction);
    state
        .add_probe_loop(circle(0.5, 16))
        .expect("a valid circulation loop");
    panel.faraday_open = true;
    state.set_time(0.0);

    let paint = |panel: &mut InductionPanelState, state: &mut State, events| {
        run_frame(&ctx, 1200.0, 900.0, events, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = induction_panel::show(ui, panel, state, false);
            });
        })
    };

    // The painted comparison time is the only observable cache: asserting it
    // here keeps the cache private while still proving refresh behavior.
    let output = paint(&mut panel, &mut state, Vec::new());
    assert!(
        has_label_containing(&output, "At t = 0.000"),
        "an open check paints the comparison sampled at the clock time"
    );

    // A new clock time refreshes the open comparison.
    state.set_time(0.5);
    let output = paint(&mut panel, &mut state, Vec::new());
    assert!(
        has_label_containing(&output, "At t = 0.500"),
        "the open check follows the clock"
    );
    let header = find(&nodes(&output), FARADAY_HEADING)
        .expect("Faraday header")
        .rect
        .center();

    // The press is still open; the release registers the close. The closing
    // frame no longer paints the comparison body, so the cached time is not
    // observable there; the closest painted assertion is that no readings are
    // painted at the new clock time.
    let _ = paint(&mut panel, &mut state, pointer(header, true));
    state.set_time(0.6);
    let output = paint(&mut panel, &mut state, pointer(header, false));
    assert!(!panel.faraday_open, "the header closes the check");
    assert!(
        !has_label_containing(&output, "At t ="),
        "the closing frame paints no comparison row"
    );

    state.set_time(0.7);
    let output = paint(&mut panel, &mut state, Vec::new());
    assert!(!panel.faraday_open);
    assert!(
        !has_label_containing(&output, "At t ="),
        "a closed check paints no comparison row after the clock changes"
    );

    // Reopening refreshes the comparison at the current clock time.
    let header = find(&nodes(&output), FARADAY_HEADING)
        .expect("Faraday header")
        .rect
        .center();
    state.set_time(0.8);
    let _ = paint(&mut panel, &mut state, pointer(header, true));
    let output = paint(&mut panel, &mut state, pointer(header, false));
    assert!(panel.faraday_open, "the header reopens the check");
    assert!(
        has_label_containing(&output, "At t = 0.800"),
        "reopening refreshes the comparison at the current clock time"
    );
}

fn rail_bounds(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    fn find(shape: &egui::Shape, label: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label && text.angle != 0.0 => Some(
                text.galley
                    .mesh_bounds
                    .rotate_bb(egui::emath::Rot2::from_angle(text.angle))
                    .translate(text.pos.to_vec2()),
            ),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
            _ => None,
        }
    }
    out.shapes
        .iter()
        .find_map(|shape| find(&shape.shape, label))
}
