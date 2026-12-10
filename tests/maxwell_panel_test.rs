//! Task 4: the responsive Maxwell panel, the sixth adapter selector and the
//! help rows. Widget assertions use the same headless-accesskit helpers as
//! `material_panel_test.rs`; rail/sheet and action checks drive a real `VfApp`.

use eframe::egui;

use crate::support;

use vector_field_explorer::VfApp;
use vector_field_explorer::maxwell::{
    ConductorOutline, MAXWELL_SWITCH_2D_WARNING, MaxwellCase, MaxwellScene, MaxwellStop,
};
use vector_field_explorer::maxwell_wave::{MAX_AMPLITUDE, WaveSpec};
use vector_field_explorer::source_scene::FieldMode;
use vector_field_explorer::sources::FieldFamily;
use vector_field_explorer::ui::formula_bar::{self, FormulaBarState};
use vector_field_explorer::ui::gauss_shell::{GAUSS_SHELL_INTERFACE_NOTE, GaussShellReadingKind};
use vector_field_explorer::ui::layout::{SheetSize, SheetState};
use vector_field_explorer::ui::maxwell_panel::{
    self, MAXWELL_CONDUCTOR_NOTE, MAXWELL_ONLY_NOTE, MaxwellPanelState,
};
use vector_field_explorer::ui::sidebar::{self, Controls};
use vector_field_explorer::viewmodel::State;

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

fn find_containing<'a>(nodes: &'a [WidgetNode], needle: &str) -> Option<&'a WidgetNode> {
    nodes.iter().find(|node| node.label.contains(needle))
}

fn has_containing(nodes: &[WidgetNode], needle: &str) -> bool {
    find_containing(nodes, needle).is_some()
}

/// Every painted text run, recursively through shape groups.
fn painted_texts(output: &egui::FullOutput) -> Vec<String> {
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut out);
    }
    out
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

fn panel_frame(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    state: &mut State,
    panel: &mut MaxwellPanelState,
    compact: bool,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    run_frame(ctx, width, height, events, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            let _ = maxwell_panel::show(ui, panel, state, compact);
        });
    })
}

fn settled_panel_frame(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    state: &mut State,
    panel: &mut MaxwellPanelState,
    compact: bool,
) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = panel_frame(ctx, width, height, state, panel, compact, Vec::new());
    }
    panel_frame(ctx, width, height, state, panel, compact, Vec::new())
}

fn click_panel_widget(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    state: &mut State,
    panel: &mut MaxwellPanelState,
    compact: bool,
    label: &str,
) {
    let out = panel_frame(ctx, width, height, state, panel, compact, Vec::new());
    let pos = find_containing(&nodes(&out), label)
        .unwrap_or_else(|| panic!("no widget labelled {label:?}"))
        .rect
        .center();
    panel_frame(
        ctx,
        width,
        height,
        state,
        panel,
        compact,
        pointer(pos, true),
    );
    panel_frame(
        ctx,
        width,
        height,
        state,
        panel,
        compact,
        pointer(pos, false),
    );
}

fn app_frame(
    ctx: &egui::Context,
    app: &mut VfApp,
    width: f32,
    height: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut frame = eframe::Frame::_new_kittest();
    let mut out = ctx.run_ui(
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
    out.textures_delta.clear();
    out
}

fn settled_app_frame(
    ctx: &egui::Context,
    app: &mut VfApp,
    width: f32,
    height: f32,
) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = app_frame(ctx, app, width, height, Vec::new());
    }
    app_frame(ctx, app, width, height, Vec::new())
}

fn click_app_widget(ctx: &egui::Context, app: &mut VfApp, width: f32, height: f32, label: &str) {
    let out = app_frame(ctx, app, width, height, Vec::new());
    let pos = find(&nodes(&out), label)
        .unwrap_or_else(|| panic!("no app widget labelled {label:?}"))
        .rect
        .center();
    app_frame(ctx, app, width, height, pointer(pos, true));
    app_frame(ctx, app, width, height, pointer(pos, false));
}

fn conductor(radius: f64) -> MaxwellScene {
    MaxwellScene {
        case: MaxwellCase::Conductor2D,
        outline: ConductorOutline::Circle { radius },
        ..MaxwellScene::default()
    }
}

fn conductor_state(mode_3d: bool) -> State {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.set_mode(mode_3d);
    assert!(state.set_maxwell_scene(conductor(1.0)));
    state.refresh_maxwell_sampling();
    state
}

#[test]
fn maxwell_panel_exposes_case_geometry_and_actions() {
    for (width, height, compact) in [(1200.0, 900.0, false), (390.0, 720.0, true)] {
        let ctx = context();
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Maxwell);
        state.refresh_maxwell_sampling();
        let mut panel = MaxwellPanelState::default();
        panel.sync_from(&state);
        let out = settled_panel_frame(&ctx, width, height, &mut state, &mut panel, compact);
        let first = nodes(&out);
        for label in [
            "Maxwell",
            "Check the field",
            "Investigate",
            "Free explore",
            "Maxwell equations",
            "Plane wave",
        ] {
            assert!(
                has(&first, label) || has_containing(&first, label),
                "{width} pt is missing {label}"
            );
        }
        let top = |label: &str| {
            find_containing(&first, label)
                .unwrap_or_else(|| panic!("{width} pt is missing {label}"))
                .rect
                .top()
        };
        let edit = find_containing(&first, "Edit field model").expect("Edit field model header");
        assert!(
            edit.label.contains("Parallel plates"),
            "{width} pt: the closed editor summary names the committed case: {}",
            edit.label
        );
        let equations = top("Maxwell equations");
        assert!(
            top("Check the field") < top("Investigate"),
            "{width} pt: Check the field leads the Gauss actions"
        );
        assert!(
            top("Investigate") <= top("Free explore") && top("Free explore") < equations,
            "{width} pt: both Gauss actions lead the equations"
        );
        assert!(
            equations < edit.rect.top() && edit.rect.top() < top("Plane wave"),
            "{width} pt: equations, then Edit field model, then Plane wave"
        );
        for label in ["Case", "E0 (display)", "B0 (display)", "Fit"] {
            assert!(
                !has(&first, label),
                "{width} pt: {label} must stay inside the closed editor"
            );
        }
        assert!(
            !has(&first, "Enable plane wave"),
            "{width} pt: the wave editor starts closed"
        );

        // Open the real editor header and expose the committed case geometry.
        click_panel_widget(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            "Edit field model",
        );
        let out = panel_frame(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            Vec::new(),
        );
        let opened = nodes(&out);
        for label in [
            "Case",
            "Parallel plates",
            "E0 (display)",
            "B0 (display)",
            "Separation",
            "Fit",
        ] {
            assert!(
                has(&opened, label),
                "{width} pt: open editor is missing {label}"
            );
        }
        assert_eq!(
            find(&opened, "Fit").expect("Fit button").role,
            egui::Role::Button
        );

        // Close the editor again so the numerical disclosure stays on screen.
        click_panel_widget(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            "Edit field model",
        );

        // Open the real numerical disclosure to reach Reset.
        click_panel_widget(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            "Assumptions, accuracy & reset",
        );
        let out = panel_frame(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            Vec::new(),
        );
        let numerical = nodes(&out);
        assert!(
            has(&numerical, "Assumptions"),
            "{width} pt: the numerical disclosure exposes assumptions"
        );
        assert!(
            has(&numerical, "Reset Maxwell section"),
            "{width} pt: the numerical disclosure exposes Reset"
        );
        for node in &numerical {
            assert!(
                node.rect.min.x >= -1.0 && node.rect.max.x <= width + 1.0,
                "{width} pt: {:?} {:?} leaves the window",
                node.label,
                node.rect
            );
        }
    }
}

#[test]
fn conductor_controls_only_appear_for_conductor_case() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.refresh_maxwell_sampling();
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);

    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let parallel_nodes = nodes(&out);
    for label in ["Circle", "Square", "Elements", "Applied x", "Applied y"] {
        assert!(
            !has(&parallel_nodes, label),
            "parallel plates must not show the conductor control {label}"
        );
    }
    let texts = painted_texts(&out).join("\n");
    assert!(
        !texts.contains(MAXWELL_CONDUCTOR_NOTE),
        "the conductor note belongs only to Conductor2D"
    );

    assert!(state.set_maxwell_scene(conductor(1.0)));
    state.refresh_maxwell_sampling();
    panel.sync_from(&state);
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let committed = nodes(&out);
    assert!(
        has_containing(&committed, "Conductor2D"),
        "the committed Conductor2D status is visible"
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains(MAXWELL_CONDUCTOR_NOTE),
        "the infinite-cylinder applicability note is painted: {texts}"
    );

    click_panel_widget(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        "Edit field model",
    );
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let opened = nodes(&out);
    for label in [
        "Conductor2D",
        "Circle",
        "Square",
        "Elements",
        "Applied x",
        "Applied y",
        "Radius",
    ] {
        assert!(
            has(&opened, label) || has_containing(&opened, label),
            "Conductor2D is missing {label}"
        );
    }
}

#[test]
fn maxwell_wide_and_compact_panels_reflow() {
    for (width, height, compact) in [(1200.0, 900.0, false), (390.0, 720.0, true)] {
        let ctx = context();
        let mut state = conductor_state(false);
        let mut panel = MaxwellPanelState::default();
        panel.sync_from(&state);
        let out = settled_panel_frame(&ctx, width, height, &mut state, &mut panel, compact);
        let first = nodes(&out);
        for label in [
            "Maxwell",
            "Conductor2D",
            "Edit field model",
            "Plane wave",
            "Assumptions, accuracy & reset",
        ] {
            assert!(
                has(&first, label) || has_containing(&first, label),
                "{width} pt is missing {label}"
            );
        }
        for label in [
            "Circle",
            "Square",
            "Elements",
            "Applied x",
            "Applied y",
            "Fit",
        ] {
            assert!(
                !has(&first, label),
                "{width} pt: {label} must stay inside the closed editor"
            );
        }

        click_panel_widget(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            "Edit field model",
        );
        let out = panel_frame(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            Vec::new(),
        );
        let opened = nodes(&out);
        for label in [
            "Circle",
            "Square",
            "Elements",
            "Applied x",
            "Applied y",
            "Radius",
            "Fit",
        ] {
            assert!(
                has(&opened, label),
                "{width} pt: open editor is missing {label}"
            );
        }
        for node in &opened {
            assert!(
                node.rect.min.x >= -1.0 && node.rect.max.x <= width + 1.0,
                "{width} pt: {:?} {:?} leaves the window",
                node.label,
                node.rect
            );
        }
        click_panel_widget(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            "Edit field model",
        );

        click_panel_widget(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            "Assumptions, accuracy & reset",
        );
        let out = panel_frame(
            &ctx,
            width,
            height,
            &mut state,
            &mut panel,
            compact,
            Vec::new(),
        );
        let numerical = nodes(&out);
        for label in ["Assumptions", "Reset Maxwell section"] {
            assert!(
                has(&numerical, label),
                "{width} pt: numerical section is missing {label}"
            );
        }
        for node in &numerical {
            assert!(
                node.rect.min.x >= -1.0 && node.rect.max.x <= width + 1.0,
                "{width} pt: {:?} {:?} leaves the window",
                node.label,
                node.rect
            );
        }
    }
}

#[test]
fn invalid_maxwell_edit_retains_last_valid_scene() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.refresh_maxwell_sampling();
    let valid = state.maxwell.clone();
    let sampling = state.maxwell_sampling.clone();
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);
    panel.draft.outer_radius = panel.draft.radius;

    assert!(!panel.commit(&mut state), "outer_radius <= radius rejects");
    assert_eq!(state.maxwell, valid, "the last valid scene stays committed");
    assert_eq!(
        state.maxwell_sampling, sampling,
        "a rejected edit leaves the current sampling alone"
    );
    assert!(
        panel
            .error
            .as_deref()
            .unwrap_or("")
            .contains("outer radius"),
        "the panel keeps an actionable error: {:?}",
        panel.error
    );

    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let text = painted_texts(&out).join("\n");
    assert!(
        text.contains("outer radius must be greater than the inner radius"),
        "the rejected value's message is visible: {text}"
    );
}

#[test]
fn accuracy_optin_only_for_accuracy_not_met() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.refresh_maxwell_sampling();
    assert_eq!(
        state.maxwell_sampling.as_ref().map(|s| s.accuracy),
        Some(MaxwellStop::TargetMet),
        "the default analytic case meets its target"
    );
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);
    panel.advanced = true;
    assert!(!panel.draft.allow_inaccurate, "the opt-in starts off");

    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let checkbox = "Show finite results labelled \"accuracy not met\"";
    assert!(
        find(&nodes(&out), checkbox)
            .expect("accuracy opt-in")
            .disabled,
        "the opt-in is disabled unless a finite result misses its target"
    );

    state.maxwell_sampling.as_mut().expect("sampling").accuracy = MaxwellStop::AccuracyNotMet;
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    assert!(
        !find(&nodes(&out), checkbox)
            .expect("accuracy opt-in")
            .disabled,
        "a finite accuracy-not-met result enables the opt-in"
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("accuracy not met"),
        "the status labels the missed target: {texts}"
    );

    state.maxwell_sampling.as_mut().expect("sampling").accuracy = MaxwellStop::Unavailable;
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    assert!(
        find(&nodes(&out), checkbox)
            .expect("accuracy opt-in")
            .disabled,
        "an unavailable result cannot be opted into"
    );
}

#[test]
fn switch_to_2d_action_sets_2d_and_preserves_mode() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Maxwell);
    app.state.set_mode(true);
    assert!(app.state.set_maxwell_scene(conductor(1.0)));
    app.layout.maxwell_expanded = true;
    app.orbit.target = glam::Vec3::new(1.5, -2.0, 0.5);
    app.orbit.yaw = 1.1;
    app.orbit.pitch = 0.6;
    app.orbit.distance = 4.5;
    app.orbit.ortho_zoom = 2.5;
    let orbit = app.orbit;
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
    let _ = render(&mut app, Vec::new());
    let out = render(&mut app, Vec::new());
    let switch = find(&nodes(&out), "Switch to 2D")
        .expect("Switch to 2D")
        .rect
        .center();
    render(&mut app, pointer(switch, true));
    render(&mut app, pointer(switch, false));

    assert!(!app.state.mode_3d, "the action switches to the 2D view");
    assert_eq!(
        app.state.field_mode,
        FieldMode::Maxwell,
        "mode is preserved"
    );
    assert_eq!(
        app.state.maxwell.case,
        MaxwellCase::Conductor2D,
        "the case is untouched"
    );
    assert_eq!(app.orbit, orbit, "the camera is preserved");
}

#[test]
fn maxwell_reset_restores_the_scene_and_camera() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Maxwell);
    app.layout.maxwell_expanded = true;
    assert!(app.state.set_maxwell_scene(MaxwellScene {
        e0: 4.0,
        radius: 0.5,
        ..MaxwellScene::default()
    }));
    app.orbit.target = glam::Vec3::new(7.0, 8.0, 9.0);
    app.orbit.yaw = 2.0;
    app.orbit.pitch = 0.4;
    app.orbit.distance = 6.0;
    app.orbit.ortho_zoom = 4.0;

    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |app: &mut VfApp, events: Vec<egui::Event>| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 2000.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(app, ui, &mut frame),
        );
        out.textures_delta.clear();
        out
    };
    let _ = render(&mut app, Vec::new());
    let out = render(&mut app, Vec::new());
    let assumptions = find(&nodes(&out), "Assumptions, accuracy & reset")
        .expect("Assumptions, accuracy & reset")
        .rect;
    render(&mut app, pointer(assumptions.center(), true));
    render(&mut app, pointer(assumptions.center(), false));
    for _ in 0..5 {
        let _ = render(&mut app, Vec::new());
    }
    let out = render(&mut app, Vec::new());
    let reset = find(&nodes(&out), "Reset Maxwell section")
        .expect("Reset Maxwell section")
        .rect;
    render(&mut app, pointer(reset.center(), true));
    render(&mut app, pointer(reset.center(), false));

    assert_eq!(app.state.maxwell, MaxwellScene::default());
    assert_eq!(app.state.field_mode, FieldMode::Maxwell);
    assert_eq!(app.orbit.target, glam::Vec3::ZERO, "Reset refits the view");
    assert_eq!((app.orbit.yaw, app.orbit.pitch), (0.8, 0.9));
    assert_eq!(app.orbit.distance, 3.2);
    assert_eq!(app.orbit.ortho_zoom, 1.0);
}

#[test]
fn maxwell_advanced_warning_is_only_current_scene() {
    let ctx = context();
    let mut state = conductor_state(true);
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);
    panel.advanced = true;
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let first = painted_texts(&out).join("\n");
    assert!(
        first.contains(MAXWELL_SWITCH_2D_WARNING),
        "the current 3D applicability warning is shown: {first}"
    );

    panel.draft.case = MaxwellCase::ParallelPlates;
    assert!(panel.commit(&mut state));
    assert!(state.maxwell_sampling.is_none());
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let stale = painted_texts(&out).join("\n");
    assert!(
        !stale.contains(MAXWELL_SWITCH_2D_WARNING),
        "a prior scene's warning is never shown as current: {stale}"
    );
}

#[test]
fn maxwell_experiment_first_compares_exterior_flux_in_both_layouts() {
    for (width, compact) in [(1200.0, false), (390.0, true)] {
        let ctx = context();
        let mut app = VfApp::new();
        app.layout.help_visible = false;
        app.state.set_field_mode(FieldMode::Maxwell);
        app.bar.open_maxwell = true;
        if compact {
            app.sheet_expanded = SheetSize::Expanded;
        }
        let height = 3200.0;
        let out = settled_app_frame(&ctx, &mut app, width, height);
        if compact {
            assert_eq!(
                app.sheet,
                SheetState::Maxwell,
                "the Open Maxwell route opens the compact sheet"
            );
        } else {
            assert!(
                app.layout.maxwell_expanded,
                "the Open Maxwell route expands the wide rail"
            );
        }
        let painted = nodes(&out);
        assert!(
            has(&painted, "Check the field"),
            "{width} pt: the experiment leads the panel"
        );
        assert!(
            !has(&painted, "E0 (display)"),
            "{width} pt: the guided action must be reachable with the editor closed"
        );

        click_app_widget(&ctx, &mut app, width, height, "Investigate");
        let _ = settled_app_frame(&ctx, &mut app, width, height);
        assert_eq!(
            app.state.maxwell.case,
            MaxwellCase::HollowSphere,
            "{width} pt: the guided action loads the shipped Hollow sphere"
        );
        assert!(
            app.maxwell.gauss.active,
            "{width} pt: the guided investigation is active"
        );
        let shell_radius = app.state.maxwell.radius;

        let family = FieldFamily::Electric;
        let time = f64::from(app.state.time);
        let report = app
            .maxwell
            .gauss
            .report_for(&app.state.maxwell, family, time)
            .clone();
        let (flux_r, uncertainty_r) = report
            .at_radius
            .flux_estimate()
            .unwrap_or_else(|| panic!("{width} pt: the exterior r flux is finite"));
        let (flux_2r, uncertainty_2r) = report
            .at_double
            .flux_estimate()
            .unwrap_or_else(|| panic!("{width} pt: the exterior 2r flux is finite"));
        assert!(flux_r.is_finite() && flux_2r.is_finite());
        assert!(
            (flux_r - flux_2r).abs() <= uncertainty_r + uncertainty_2r + 1e-9,
            "{width} pt: exterior flux agrees within the reported uncertainty: \
             {flux_r} +/- {uncertainty_r} vs {flux_2r} +/- {uncertainty_2r}"
        );
        assert_eq!(
            app.state.maxwell.radius, shell_radius,
            "{width} pt: comparing r and 2r leaves the shell radius unchanged"
        );

        // On the ideal interface the reading is explicitly excluded rather than
        // presented as a numeric exterior estimate.
        app.maxwell.gauss.probe_radius = shell_radius;
        let interface = app
            .maxwell
            .gauss
            .report_for(&app.state.maxwell, family, time)
            .clone();
        assert!(
            matches!(
                interface.at_radius.kind,
                GaussShellReadingKind::Excluded { .. }
            ),
            "{width} pt: the interface sample is excluded"
        );
        assert!(
            interface.at_radius.flux_estimate().is_none(),
            "{width} pt: an interface sample never presents an exterior flux"
        );
        let out = app_frame(&ctx, &mut app, width, height, Vec::new());
        let texts = painted_texts(&out).join("\n");
        assert!(
            texts.contains(GAUSS_SHELL_INTERFACE_NOTE),
            "{width} pt: the interface reason is visible: {texts}"
        );

        // A pinned snapshot stays a snapshot: leaving the guided steps resets
        // the activity instead of keeping a pin as a live reading.
        app.maxwell.gauss.probe_radius = shell_radius * 1.5;
        let _ = settled_app_frame(&ctx, &mut app, width, height);
        click_app_widget(&ctx, &mut app, width, height, "Pin r reading");
        assert_eq!(
            app.maxwell.gauss.pinned().len(),
            1,
            "{width} pt: the r reading is pinned"
        );
        click_app_widget(&ctx, &mut app, width, height, "Free explore");
        assert!(
            !app.maxwell.gauss.active,
            "{width} pt: Free explore leaves the guided steps"
        );
        assert_eq!(
            app.state.maxwell.case,
            MaxwellCase::HollowSphere,
            "{width} pt: Free explore keeps the Hollow sphere loaded"
        );
        assert!(
            app.maxwell.gauss.pinned().is_empty(),
            "{width} pt: the pin is not turned into a live reading"
        );
        assert!(
            app.state.probe_surfaces().is_empty(),
            "{width} pt: the activity adds no durable probe surface"
        );
    }
}

#[test]
fn maxwell_status_tracks_committed_arrows_and_recovery() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.refresh_maxwell_sampling();
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);

    let out = settled_panel_frame(&ctx, 1200.0, 900.0, &mut state, &mut panel, false);
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("Field status: Parallel plates · E display"),
        "the closed panel names the committed case and family: {texts}"
    );
    assert!(
        texts.contains("Plane wave · Off"),
        "the closed wave summary says it is off: {texts}"
    );

    // Enable the wave through the real disclosure control.
    panel.wave_open = true;
    let _ = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    click_panel_widget(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        "Enable plane wave",
    );
    state.refresh_maxwell_sampling();
    assert!(
        state.maxwell_wave_sampling.is_some(),
        "the committed wave supplies arrows"
    );
    panel.wave_open = false;
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("Field status: Plane wave"),
        "the closed status identifies the wave field: {texts}"
    );
    assert!(
        texts.contains("outline remains drawn"),
        "the closed status retains the committed case outline: {texts}"
    );
    assert!(
        texts.contains("Plane wave · On"),
        "the closed wave summary says it is on: {texts}"
    );

    // Disable it again through the same control; the case supplies the field.
    panel.wave_open = true;
    let _ = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    click_panel_widget(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        "Enable plane wave",
    );
    state.refresh_maxwell_sampling();
    panel.wave_open = false;
    assert!(state.maxwell_wave_sampling.is_none());
    assert!(state.maxwell_sampling.is_some());
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("Field status: Parallel plates · E display"),
        "disabling restores the committed case/family status: {texts}"
    );
    assert!(
        texts.contains("Plane wave · Off"),
        "the closed wave summary is off again: {texts}"
    );

    // A rejected case draft keeps the committed identity and stays visible.
    let committed = state.maxwell.clone();
    panel.draft.outer_radius = panel.draft.radius;
    assert!(!panel.commit(&mut state));
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("outer radius must be greater than the inner radius"),
        "the rejected case error is visible with the editor closed: {texts}"
    );
    assert!(
        texts.contains("Field status: Parallel plates · E display"),
        "a rejected draft cannot relabel the committed field: {texts}"
    );
    assert_eq!(state.maxwell, committed, "the committed scene is unchanged");

    // A rejected wave draft also stays visible and cannot claim the arrows.
    panel.wave = Some(WaveSpec {
        amplitude: MAX_AMPLITUDE * 2.0,
        wavelength: 2.0,
        direction: glam::Vec3::X,
        polarization: glam::Vec3::Y,
        phase: 0.0,
    });
    assert!(!panel.commit_wave(&mut state));
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("amplitude must be finite and within +/-1000000"),
        "the rejected wave error is visible with the editor closed: {texts}"
    );
    assert!(
        !texts.contains("Field status: Plane wave"),
        "a rejected wave draft never claims the arrows: {texts}"
    );
    assert!(
        texts.contains("Field status: Parallel plates · E display"),
        "the committed field identity survives the rejected wave: {texts}"
    );

    // An unavailable committed result is named as unavailable, never as arrows.
    let sampling = state.maxwell_sampling.as_mut().expect("case sampling");
    sampling.accuracy = MaxwellStop::Unavailable;
    sampling.warning = Some("The BEM solution is unavailable.".to_owned());
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("Field status: Parallel plates · E display · unavailable"),
        "the unavailable result keeps its committed identity: {texts}"
    );
    assert!(
        texts.contains("no arrows are drawn"),
        "an unavailable result never claims arrows: {texts}"
    );
    assert!(
        !texts.contains("supplies the arrows"),
        "an unavailable result is not described as drawn: {texts}"
    );
}

#[test]
fn maxwell_zero_arrow_wave_status_agrees_with_field_status() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.refresh_maxwell_sampling();
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);

    // A committed zero-amplitude wave samples no vectors, so both E and B are
    // empty even though the wave itself is valid and committed.
    panel.wave = Some(WaveSpec {
        amplitude: 0.0,
        wavelength: 2.0,
        direction: glam::Vec3::X,
        polarization: glam::Vec3::Y,
        phase: 0.0,
    });
    assert!(panel.commit_wave(&mut state), "the zero wave commits");
    state.refresh_maxwell_sampling();
    let wave = state
        .maxwell_wave_sampling
        .as_ref()
        .expect("the committed wave is sampled");
    assert_eq!(
        wave.electric.len() + wave.magnetic.len(),
        0,
        "a zero-amplitude wave draws no arrows"
    );

    // The closed summary and field status must agree that no arrows are drawn.
    panel.wave_open = false;
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("Field status: Plane wave") && texts.contains("no arrows"),
        "the field status names the committed wave with no arrows: {texts}"
    );
    assert!(
        texts.contains("Plane wave · On — no arrows for the current plane/clock"),
        "the closed wave summary does not claim drawn arrows: {texts}"
    );
    assert!(
        !texts.contains("wave arrows drawn"),
        "the closed wave summary never claims arrows it does not draw: {texts}"
    );

    // Opening the disclosure repeats the same no-arrows claim.
    panel.wave_open = true;
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        &mut state,
        &mut panel,
        false,
        Vec::new(),
    );
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains(
            "Status: the committed wave draws no arrows for the current plane, clock or amplitude; \
             the case outline remains drawn."
        ),
        "the open wave status agrees with the field status: {texts}"
    );
    assert!(
        !texts.contains("Status: the committed wave draws the arrows"),
        "the open status does not claim drawn arrows: {texts}"
    );
}

#[test]
fn maxwell_mode_disables_features_and_cas() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    let mut controls = Controls::default();
    let out = run_frame(&ctx, 400.0, 1400.0, Vec::new(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            sidebar::show(
                ui,
                &mut state,
                &mut controls,
                &mut vector_field_explorer::seed_layout_library::SeedLayoutLibrary::default(),
            );
        });
    });
    let painted = nodes(&out);
    let streamlines = find(&painted, "Streamlines").expect("Streamlines control");
    assert!(
        streamlines.disabled,
        "feature controls are disabled in Maxwell"
    );
    assert!(
        has(&painted, MAXWELL_ONLY_NOTE),
        "the exact Maxwell features note is shown"
    );
    assert!(
        !has(&painted, "Coloring"),
        "Coloring is hidden in Maxwell mode"
    );
    assert!(has(&painted, "Domain"), "Domain stays available");

    #[cfg(not(target_arch = "wasm32"))]
    {
        use vector_field_explorer::ui::cas_panel::CasPanelState;
        let mut cas = CasPanelState::default();
        let out = run_frame(&ctx, 400.0, 900.0, Vec::new(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                vector_field_explorer::ui::cas_panel::show(ui, &mut state, &mut cas);
            });
        });
        assert!(
            has(
                &nodes(&out),
                "CAS edits the formula field; switch to Formula."
            ),
            "CAS keeps its exact disabled message in Maxwell"
        );
    }
}

#[test]
fn maxwell_help_rows_state_the_limits() {
    let text = maxwell_panel::maxwell_help_rows()
        .iter()
        .map(|row| format!("{} {}", row.input, row.action))
        .collect::<Vec<_>>()
        .join(" ");
    for needle in [
        "canonical",
        "ideal",
        "surface-current",
        "infinite-cylinder",
        "BEM",
        "no general solver",
        "accuracy not met",
        "display",
    ] {
        assert!(text.contains(needle), "help is missing {needle}");
    }
}

#[test]
fn formula_bar_selects_maxwell_and_hides_the_formula_editor() {
    let ctx = context();
    let mut state = State::new(true);
    let mut bar = FormulaBarState::default();
    let out = run_frame(&ctx, 1200.0, 200.0, Vec::new(), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false);
    });
    let selector = find(&nodes(&out), "Maxwell")
        .expect("Maxwell selector")
        .rect;
    run_frame(
        &ctx,
        1200.0,
        200.0,
        pointer(selector.center(), true),
        |ui| formula_bar::show(ui, &mut state, &mut bar, false),
    );
    let out = run_frame(
        &ctx,
        1200.0,
        200.0,
        pointer(selector.center(), false),
        |ui| formula_bar::show(ui, &mut state, &mut bar, false),
    );
    assert_eq!(state.field_mode, FieldMode::Maxwell);
    let nodes = nodes(&out);
    assert!(
        !has(&nodes, "Field formula"),
        "the formula editor is hidden"
    );
    assert!(has(&nodes, "Maxwell scene summary"));
    assert!(
        nodes
            .iter()
            .any(|node| node.label.contains("Parallel plates")),
        "the selected case shows"
    );
    let open = find(&nodes, "Open Maxwell")
        .expect("Open Maxwell button")
        .rect;
    run_frame(&ctx, 1200.0, 200.0, pointer(open.center(), true), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false)
    });
    run_frame(&ctx, 1200.0, 200.0, pointer(open.center(), false), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false)
    });
    assert!(bar.open_maxwell, "the button requests the panel");
}

#[test]
fn open_maxwell_reaches_the_wide_rail_or_compact_sheet() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Maxwell);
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
    app.bar.open_maxwell = true;
    render(&mut app, 1200.0);
    assert!(
        app.layout.maxwell_expanded,
        "the wide request expands the Maxwell rail"
    );

    app.layout.maxwell_expanded = false;
    app.bar.open_maxwell = true;
    render(&mut app, 390.0);
    assert_eq!(
        app.sheet,
        SheetState::Maxwell,
        "the compact request opens the Maxwell sheet"
    );
}
