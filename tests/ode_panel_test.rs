//! Task 3: the responsive ODE workbench panel, its charts, the fourth
//! formula-bar selector and the ODE help rows. Widget assertions use the same
//! headless-accesskit helpers as `induction_panel_test.rs`; the app checks
//! drive real `VfApp` frames at both layout widths.

use eframe::egui;

use crate::support;

use vector_field_explorer::ode::{ODE_STEP, OdeChart, OdeScene, OdeSource};
use vector_field_explorer::source_scene::FieldMode;
use vector_field_explorer::ui::formula_bar::{self, FormulaBarState};
use vector_field_explorer::ui::layout::{DEFAULT_ODE_WIDTH, LayoutState, SheetSize, SheetState};
use vector_field_explorer::ui::ode_panel::{self, OdePanelState, ode_help_rows};
use vector_field_explorer::ui::sidebar::{self, Controls};
use vector_field_explorer::viewmodel::State;

struct WidgetNode {
    role: egui::Role,
    label: String,
    value: String,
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
                value: node.value().unwrap_or_default().to_owned(),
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

fn checkbox<'a>(nodes: &'a [WidgetNode], label: &str) -> Option<&'a WidgetNode> {
    nodes
        .iter()
        .find(|node| node.role == egui::Role::CheckBox && node.label == label)
}

fn text_input<'a>(nodes: &'a [WidgetNode], value: &str) -> Option<&'a WidgetNode> {
    nodes
        .iter()
        .find(|node| node.role == egui::Role::TextInput && node.value == value)
}

fn has_containing(nodes: &[WidgetNode], needle: &str) -> bool {
    nodes.iter().any(|node| node.label.contains(needle))
}

/// Assert every painted node stays horizontally inside the panel body.
fn assert_within_panel(painted: &[WidgetNode], width: f32, panel_width: f32) {
    for node in painted {
        assert!(
            node.rect.max.x <= panel_width + 1.0 && node.rect.min.x >= -1.0,
            "{width} pt: `{}` leaves the {panel_width} pt panel: {:?}",
            node.label,
            node.rect
        );
        assert!(
            node.rect.width() <= panel_width + 1.0,
            "{width} pt: `{}` is wider than the panel: {:?}",
            node.label,
            node.rect
        );
    }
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

/// Draw the panel the way the wide rail (300 pt) or the compact sheet does.
fn panel_frame(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    events: Vec<egui::Event>,
    state: &mut State,
    panel: &mut OdePanelState,
    compact: bool,
) -> egui::FullOutput {
    run_frame(ctx, width, height, events, |ui| {
        if compact {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = ode_panel::show(ui, panel, state, true);
            });
        } else {
            egui::Panel::left("ode_test_panel")
                .exact_size(300.0)
                .resizable(false)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("ode_test_body")
                        .show(ui, |ui| {
                            let _ = ode_panel::show(ui, panel, state, false);
                        });
                });
        }
    })
}

fn click_panel(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    pos: egui::Pos2,
    state: &mut State,
    panel: &mut OdePanelState,
    compact: bool,
) {
    for pressed in [true, false] {
        panel_frame(
            ctx,
            width,
            height,
            pointer(pos, pressed),
            state,
            panel,
            compact,
        );
    }
}

fn app_frame(
    ctx: &egui::Context,
    app: &mut vector_field_explorer::VfApp,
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

/// Settle the app so the panel publishes accessibility nodes and solves any
/// pending ODE scene.
fn app_idle(
    ctx: &egui::Context,
    app: &mut vector_field_explorer::VfApp,
    width: f32,
    height: f32,
) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = app_frame(ctx, app, width, height, Vec::new());
    }
    app_frame(ctx, app, width, height, Vec::new())
}

fn click_app_pos(
    ctx: &egui::Context,
    app: &mut vector_field_explorer::VfApp,
    width: f32,
    height: f32,
    pos: egui::Pos2,
) {
    for pressed in [true, false] {
        let _ = app_frame(ctx, app, width, height, pointer(pos, pressed));
    }
}

fn click_app_label(
    ctx: &egui::Context,
    app: &mut vector_field_explorer::VfApp,
    width: f32,
    height: f32,
    label: &str,
) {
    let out = app_idle(ctx, app, width, height);
    let painted = nodes(&out);
    // A button node wins over a plain text node with the same text.
    let pos = painted
        .iter()
        .filter(|node| node.label == label)
        .max_by_key(|node| node.role == egui::Role::Button)
        .unwrap_or_else(|| panic!("{label:?} is reachable"))
        .rect
        .center();
    click_app_pos(ctx, app, width, height, pos);
    let _ = app_idle(ctx, app, width, height);
}

fn replace_editor_text(
    ctx: &egui::Context,
    app: &mut vector_field_explorer::VfApp,
    width: f32,
    height: f32,
    previous: &str,
    replacement: &str,
) {
    let out = app_idle(ctx, app, width, height);
    let pos = text_input(&nodes(&out), previous)
        .unwrap_or_else(|| panic!("text field showing {previous:?} is reachable"))
        .rect
        .center();
    click_app_pos(ctx, app, width, height, pos);
    let key = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let _ = app_frame(
        ctx,
        app,
        width,
        height,
        vec![
            key(egui::Key::A, egui::Modifiers::COMMAND),
            egui::Event::Text(replacement.into()),
            key(egui::Key::Enter, egui::Modifiers::NONE),
        ],
    );
    let _ = app_idle(ctx, app, width, height);
}

#[test]
fn ode_panel_exposes_equations_seeds_and_actions() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);
    let mut panel = OdePanelState::default();
    let out = panel_frame(
        &ctx,
        1200.0,
        900.0,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    );
    let painted = nodes(&out);
    assert!(has(&painted, "ODE"));
    assert!(has(&painted, "Equations"));
    assert!(has(&painted, "Initial conditions"));
    assert!(has(&painted, "Total time"));
    assert!(has(&painted, "Trajectory"));
    assert!(has(&painted, "Step"));
    assert!(has(&painted, "Fit"));
    assert!(
        !has(&painted, "Reset ODE section"),
        "Reset is behind Solver details & reset"
    );
    assert!(
        find(&painted, "Step").expect("Step button").disabled,
        "Step is disabled without a solution"
    );

    let reset_header = find(&painted, "Solver details & reset")
        .expect("Solver details header")
        .rect
        .center();
    click_panel(
        &ctx,
        1200.0,
        900.0,
        reset_header,
        &mut state,
        &mut panel,
        false,
    );
    let painted = nodes(&panel_frame(
        &ctx,
        1200.0,
        900.0,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    let reset = find(&painted, "Reset ODE section").expect("Reset button after opening");
    assert!(!reset.disabled, "Reset stays available without a solution");
}

#[test]
fn ode_equation_edit_commits_valid_scene_only() {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);
    let original = state.ode.clone();
    let mut panel = OdePanelState::default();

    panel.draft.equations[1] = "y+".into();
    assert!(!panel.commit(&mut state));
    assert_eq!(state.ode, original, "invalid equations keep the old scene");
    assert!(
        panel
            .error
            .as_deref()
            .is_some_and(|error| error.contains("equation")),
        "the rejected equation is reported: {:?}",
        panel.error
    );

    panel.draft.equations[1] = "-x - 0.1*y".into();
    assert!(panel.commit(&mut state));
    assert_eq!(state.ode.equations[1], "-x - 0.1*y");
    assert!(panel.error.is_none());
}

#[test]
fn current_field_switch_adopts_the_durable_field_dimension() {
    let ctx = context();
    let mut state = State::new(true);
    assert!(state.set_formula("y, -x, 0".into()));
    assert_eq!(state.field.dimension, 3, "the durable field is 3D");
    state.set_field_mode(FieldMode::Ode);
    let mut panel = OdePanelState::default();
    assert_eq!(panel.draft.dimension, 2, "the draft starts in 2D");

    let width = 1200.0;
    let height = 900.0;
    let out = panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    );
    let current_field = find(&nodes(&out), "Current field")
        .expect("Current field selector")
        .rect
        .center();
    click_panel(
        &ctx,
        width,
        height,
        current_field,
        &mut state,
        &mut panel,
        false,
    );

    assert_eq!(
        panel.draft.dimension, 3,
        "selecting the current field adopts its dimension"
    );
    assert_eq!(state.ode.source, OdeSource::CurrentField);
    assert!(state.ode_error.is_none(), "{:?}", state.ode_error);
    assert_eq!(
        state
            .ode_solution
            .as_ref()
            .map(|solution| solution.dimension),
        Some(3),
        "the solved scene is three dimensional"
    );

    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert!(
        has(&painted, "Formula: y, -x, 0"),
        "the durable formula is shown: {:?}",
        painted.iter().map(|node| &node.label).collect::<Vec<_>>()
    );
    assert!(
        has(&painted, "Dimension: 3D"),
        "the actual field dimension is shown"
    );
    assert!(
        !has(&painted, "dx/dt ="),
        "Current field shows no typed derivative editors"
    );
    assert!(
        !has(&painted, "Variables"),
        "the variable selector appears only for Time series"
    );

    let time_series = find(&painted, "Time series")
        .expect("Time series selector")
        .rect
        .center();
    click_panel(
        &ctx,
        width,
        height,
        time_series,
        &mut state,
        &mut panel,
        false,
    );
    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert_eq!(state.ode_chart, OdeChart::TimeSeries);
    assert!(
        has(&painted, "Variables"),
        "the variable selector appears for Time series"
    );

    let phase = find(&painted, "Phase portrait")
        .expect("Phase portrait selector")
        .rect
        .center();
    click_panel(&ctx, width, height, phase, &mut state, &mut panel, false);

    let equations = find(
        &nodes(&panel_frame(
            &ctx,
            width,
            height,
            Vec::new(),
            &mut state,
            &mut panel,
            false,
        )),
        "Equations",
    )
    .expect("Equations selector")
    .rect
    .center();
    click_panel(
        &ctx, width, height, equations, &mut state, &mut panel, false,
    );
    assert_eq!(state.ode.source, OdeSource::Equations);
    assert_eq!(
        panel.draft.dimension, 3,
        "switching back to equations keeps the draft dimension"
    );
}

#[test]
fn ode_initial_conditions_are_bounded_and_distinct() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);
    let mut panel = OdePanelState::default();
    let width = 1200.0;
    let height = 2400.0;

    let out = panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    );
    let painted = nodes(&out);
    assert!(
        !has(&painted, "Add initial condition"),
        "initial conditions start collapsed"
    );
    let header = find(&painted, "Initial conditions")
        .expect("Initial conditions header")
        .rect
        .center();
    click_panel(&ctx, width, height, header, &mut state, &mut panel, false);

    for _ in 0..7 {
        let out = panel_frame(
            &ctx,
            width,
            height,
            Vec::new(),
            &mut state,
            &mut panel,
            false,
        );
        let add = find(&nodes(&out), "Add initial condition")
            .expect("Add initial condition")
            .rect
            .center();
        click_panel(&ctx, width, height, add, &mut state, &mut panel, false);
    }
    assert_eq!(state.ode.seeds.len(), 8, "eight seeds are accepted");
    let seeds = state.ode.seeds.clone();
    for (index, seed) in seeds.iter().enumerate() {
        assert!(
            seeds[..index].iter().all(|earlier| earlier != seed),
            "seeds are distinct: {seeds:?}"
        );
    }

    let out = panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    );
    let painted = nodes(&out);
    let add = find(&painted, "Add initial condition").expect("Add initial condition");
    assert!(add.disabled, "the ninth seed cannot be added");
    click_panel(
        &ctx,
        width,
        height,
        add.rect.center(),
        &mut state,
        &mut panel,
        false,
    );
    assert_eq!(state.ode.seeds.len(), 8, "the bound holds at eight");

    let remove = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ))
    .into_iter()
    .find(|node| node.label == "Remove")
    .expect("Remove button")
    .rect
    .center();
    click_panel(&ctx, width, height, remove, &mut state, &mut panel, false);
    assert_eq!(state.ode.seeds.len(), 7, "a seed row can be removed");
}

#[test]
fn time_series_variables_reject_all_false() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);
    let mut panel = OdePanelState::default();
    let width = 1200.0;
    let height = 1600.0;

    let time_series = find(
        &nodes(&panel_frame(
            &ctx,
            width,
            height,
            Vec::new(),
            &mut state,
            &mut panel,
            false,
        )),
        "Time series",
    )
    .expect("Time series selector")
    .rect
    .center();
    click_panel(
        &ctx,
        width,
        height,
        time_series,
        &mut state,
        &mut panel,
        false,
    );
    assert_eq!(state.ode_chart, OdeChart::TimeSeries);

    for label in ["x", "y"] {
        let out = panel_frame(
            &ctx,
            width,
            height,
            Vec::new(),
            &mut state,
            &mut panel,
            false,
        );
        let pos = checkbox(&nodes(&out), label)
            .unwrap_or_else(|| panic!("{label} checkbox"))
            .rect
            .center();
        click_panel(&ctx, width, height, pos, &mut state, &mut panel, false);
    }
    assert!(
        state.ode_variables.iter().any(|enabled| *enabled),
        "at least one variable stays selected"
    );
    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert!(
        has(&painted, "Select at least one variable."),
        "the all-off attempt is explained inline"
    );
}

#[test]
fn ode_compact_and_wide_panels_reflow() {
    for (width, compact, panel_width) in [(1200.0, false, 300.0), (390.0, true, 390.0)] {
        let ctx = context();
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Ode);
        let mut panel = OdePanelState::default();
        let out = panel_frame(
            &ctx,
            width,
            900.0,
            Vec::new(),
            &mut state,
            &mut panel,
            compact,
        );
        let painted = nodes(&out);
        for label in [
            "ODE",
            "Equations",
            "Total time",
            "Initial conditions",
            "Trajectory",
            "Phase portrait",
            "Time series",
            "Step",
            "Fit",
            "Frozen line vs trajectory",
            "Solver details & reset",
        ] {
            assert!(has(&painted, label), "{width} pt is missing {label}");
        }
        let total = find(&painted, "Total time").expect("Total time").rect;
        let trajectory = find(&painted, "Trajectory").expect("Trajectory").rect;
        assert!(
            total.bottom() <= trajectory.top(),
            "{width} pt: Total time must sit above Trajectory"
        );
        let phase = find(&painted, "Phase portrait")
            .expect("Phase portrait")
            .rect;
        let step = find(&painted, "Step").expect("Step").rect;
        let fit = find(&painted, "Fit").expect("Fit").rect;
        assert!(
            step.top() > phase.top(),
            "{width} pt: Step must sit with the chart"
        );
        assert!(
            fit.top() > phase.top(),
            "{width} pt: Fit must sit with the chart"
        );
        assert!(
            step.top() <= fit.bottom() && fit.top() <= step.bottom(),
            "{width} pt: Step and Fit share a row"
        );

        for label in [
            "Add initial condition",
            "Use v = (1, t) reference",
            "Use v = (1, 0) reference",
            "Pick seed in viewport",
            "Reset ODE section",
        ] {
            assert!(
                !has(&painted, label),
                "{width} pt: {label} must stay behind its disclosure"
            );
        }

        assert_within_panel(&painted, width, panel_width);

        for (header, revealed) in [
            ("Initial conditions", "Add initial condition"),
            ("Frozen line vs trajectory", "Use v = (1, t) reference"),
            ("Solver details & reset", "Reset ODE section"),
        ] {
            let pos = find(
                &nodes(&panel_frame(
                    &ctx,
                    width,
                    1400.0,
                    Vec::new(),
                    &mut state,
                    &mut panel,
                    compact,
                )),
                header,
            )
            .unwrap_or_else(|| panic!("{width} pt: {header} header"))
            .rect
            .center();
            click_panel(&ctx, width, 1400.0, pos, &mut state, &mut panel, compact);
            let painted = nodes(&panel_frame(
                &ctx,
                width,
                1400.0,
                Vec::new(),
                &mut state,
                &mut panel,
                compact,
            ));
            assert!(
                has(&painted, revealed),
                "{width} pt: opening {header} reveals {revealed}"
            );
            assert_within_panel(&painted, width, panel_width);
        }
    }
}

#[test]
fn ode_chart_switch_commits_state() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);
    let mut panel = OdePanelState::default();
    let width = 1200.0;
    let height = 1200.0;

    let time_series = find(
        &nodes(&panel_frame(
            &ctx,
            width,
            height,
            Vec::new(),
            &mut state,
            &mut panel,
            false,
        )),
        "Time series",
    )
    .expect("Time series selector")
    .rect
    .center();
    click_panel(
        &ctx,
        width,
        height,
        time_series,
        &mut state,
        &mut panel,
        false,
    );
    assert_eq!(state.ode_chart, OdeChart::TimeSeries);

    let phase = find(
        &nodes(&panel_frame(
            &ctx,
            width,
            height,
            Vec::new(),
            &mut state,
            &mut panel,
            false,
        )),
        "Phase portrait",
    )
    .expect("Phase portrait selector")
    .rect
    .center();
    click_panel(&ctx, width, height, phase, &mut state, &mut panel, false);
    assert_eq!(state.ode_chart, OdeChart::Phase);
}

#[test]
fn ode_mode_disables_features_and_cas() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);

    let mut controls = Controls::default();
    let output = run_frame(&ctx, 400.0, 2400.0, Vec::new(), |ui| {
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
        "Features controls are disabled in Ode"
    );
    assert!(
        has(
            &painted,
            "Streamlines, particles and click seeding stay off in Ode.",
        ),
        "the Ode Features note is shown"
    );

    #[cfg(not(target_arch = "wasm32"))]
    {
        use vector_field_explorer::ui::cas_panel::{CasPanelState, Operation};
        let mut panel = CasPanelState::default();
        panel.input = "x".into();
        panel.operation = Operation::Gradient;
        panel.refresh(2);
        let output = run_frame(&ctx, 460.0, 1200.0, Vec::new(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                vector_field_explorer::ui::cas_panel::show(ui, &mut state, &mut panel);
            });
        });
        let painted = nodes(&output);
        let apply = find(&painted, "Replace field").expect("CAS Replace field button");
        assert!(apply.disabled, "CAS Apply is disabled in Ode");
        assert!(
            has(&painted, "CAS edits the formula field; switch to Formula."),
            "the shared CAS scope message is shown"
        );
    }
}

#[test]
fn formula_bar_selects_ode_and_hides_the_editor() {
    let ctx = context();
    let mut state = State::new(true);
    let mut bar = FormulaBarState::default();
    let mut output = run_frame(&ctx, 1200.0, 200.0, Vec::new(), |ui| {
        formula_bar::show(ui, &mut state, &mut bar, false);
    });
    let selector = find(&nodes(&output), "ODE")
        .expect("ODE selector")
        .rect
        .center();
    for pressed in [true, false] {
        output = run_frame(&ctx, 1200.0, 200.0, pointer(selector, pressed), |ui| {
            formula_bar::show(ui, &mut state, &mut bar, false);
        });
    }
    assert_eq!(state.field_mode, FieldMode::Ode);
    let painted = nodes(&output);
    assert!(!has(&painted, "Field formula"), "the editor is hidden");
    assert!(has(&painted, "ODE scene summary"));
    assert!(has(&painted, "Open ODE"));
}

#[test]
fn open_ode_reaches_the_wide_rail_or_compact_sheet() {
    let ctx = context();
    let mut app = vector_field_explorer::VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Ode);
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |app: &mut vector_field_explorer::VfApp, width: f32, events| {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(app, ui, &mut frame),
        );
        out.textures_delta.clear();
        out
    };

    let mut out = render(&mut app, 1200.0, Vec::new());
    for _ in 0..3 {
        out = render(&mut app, 1200.0, Vec::new());
    }
    let open = find(&nodes(&out), "Open ODE")
        .expect("Open ODE button on the wide bar")
        .rect
        .center();
    render(&mut app, 1200.0, pointer(open, true));
    render(&mut app, 1200.0, pointer(open, false));
    assert!(
        app.layout.ode_expanded,
        "the wide button expands the ODE rail"
    );

    app.layout.ode_expanded = false;
    let mut out = render(&mut app, 390.0, Vec::new());
    for _ in 0..3 {
        out = render(&mut app, 390.0, Vec::new());
    }
    let open = find(&nodes(&out), "Open ODE")
        .expect("Open ODE button on the compact bar")
        .rect
        .center();
    render(&mut app, 390.0, pointer(open, true));
    render(&mut app, 390.0, pointer(open, false));
    assert_eq!(
        app.sheet,
        SheetState::Ode,
        "the compact button opens the ODE sheet"
    );
}

#[test]
fn ode_comparison_disclosure_preserves_state() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);
    let mut panel = OdePanelState::default();
    let width = 1200.0;
    let height = 1600.0;

    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    for label in [
        "Use v = (1, t) reference",
        "Use v = (1, 0) reference",
        "Pick seed in viewport",
        "Restore previous formula",
    ] {
        assert!(!has(&painted, label), "the closed comparison hides {label}");
    }
    let toggle = checkbox(&painted, "Show frozen line vs trajectory")
        .expect("comparison toggle is always reachable")
        .rect
        .center();
    click_panel(&ctx, width, height, toggle, &mut state, &mut panel, false);
    assert!(panel.compare.enabled, "the real toggle enables compare");

    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert!(
        has(&painted, "Use v = (1, t) reference"),
        "enabling exposes the reference actions"
    );

    assert!(
        panel.use_time_dependent_reference(&mut state),
        "the reference applies"
    );
    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert!(
        has(&painted, "Restore previous formula"),
        "an applied reference exposes Restore"
    );

    let pick = find(&painted, "Pick seed in viewport")
        .expect("Pick seed action")
        .rect
        .center();
    click_panel(&ctx, width, height, pick, &mut state, &mut panel, false);
    assert!(panel.compare.arm_seed, "the real pick action arms the seed");

    let enabled_before = panel.compare.enabled;
    let armed_before = panel.compare.arm_seed;
    let seed_before = panel.compare.seed;
    let reference_time_before = panel.compare.reference_time;
    let header = find(
        &nodes(&panel_frame(
            &ctx,
            width,
            height,
            Vec::new(),
            &mut state,
            &mut panel,
            false,
        )),
        "Frozen line vs trajectory",
    )
    .expect("comparison header")
    .rect
    .center();
    click_panel(&ctx, width, height, header, &mut state, &mut panel, false);

    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert_eq!(
        panel.compare.enabled, enabled_before,
        "closing does not disable the comparison"
    );
    assert_eq!(
        panel.compare.arm_seed, armed_before,
        "closing does not rearm or cancel the seed pick"
    );
    assert_eq!(
        panel.compare.seed, seed_before,
        "closing keeps the comparison seed"
    );
    assert_eq!(
        panel.compare.reference_time, reference_time_before,
        "closing keeps the frozen reference time"
    );
    assert!(
        !has(&painted, "Use v = (1, t) reference"),
        "closing hides the reference actions"
    );
    assert!(
        has(&painted, "Frozen-line comparison active"),
        "the closed disclosure shows its active indicator"
    );

    let header = find(&painted, "Frozen line vs trajectory")
        .expect("comparison header after closing")
        .rect
        .center();
    click_panel(&ctx, width, height, header, &mut state, &mut panel, false);
    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert_eq!(panel.compare.enabled, enabled_before);
    assert_eq!(panel.compare.arm_seed, armed_before);
    assert_eq!(
        panel.compare.seed, seed_before,
        "reopening keeps the comparison seed"
    );
    assert_eq!(
        panel.compare.reference_time, reference_time_before,
        "reopening keeps the frozen reference time"
    );
    assert!(
        has(&painted, "Restore previous formula"),
        "reopening still exposes Restore"
    );
    assert!(has(&painted, "Use v = (1, 0) reference"));
}

/// Disabling the comparison returns its disclosure to the default-closed body
/// even when it was open while enabled.
#[test]
fn ode_disabling_comparison_closes_the_body() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Ode);
    let mut panel = OdePanelState::default();
    let width = 1200.0;
    let height = 1600.0;

    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    let toggle = checkbox(&painted, "Show frozen line vs trajectory")
        .expect("comparison toggle")
        .rect
        .center();
    click_panel(&ctx, width, height, toggle, &mut state, &mut panel, false);
    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert!(panel.compare.enabled);
    assert!(
        has(&painted, "Use v = (1, t) reference"),
        "enabling opens the comparison body"
    );

    let toggle = checkbox(&painted, "Show frozen line vs trajectory")
        .expect("comparison toggle while enabled")
        .rect
        .center();
    click_panel(&ctx, width, height, toggle, &mut state, &mut panel, false);
    let painted = nodes(&panel_frame(
        &ctx,
        width,
        height,
        Vec::new(),
        &mut state,
        &mut panel,
        false,
    ));
    assert!(!panel.compare.enabled, "the toggle disables compare");
    assert!(
        !has(&painted, "Use v = (1, t) reference"),
        "disabling returns the body to its default-closed state"
    );
    assert!(
        !has(&painted, "Frozen-line comparison active"),
        "the active indicator clears with the comparison"
    );
}

fn marker_y(app: &vector_field_explorer::VfApp) -> f64 {
    app.state
        .ode_solution
        .as_ref()
        .expect("solved scene")
        .markers_at(app.state.time as f64)[0][1]
}

fn step_from_zero(
    ctx: &egui::Context,
    app: &mut vector_field_explorer::VfApp,
    width: f32,
    height: f32,
) {
    app.clock.seek(0.0);
    app.state.set_time(0.0);
    click_app_label(ctx, app, width, height, "Step");
}

fn run_ode_model_edit_case(width: f32, compact: bool) {
    let ctx = context();
    let mut app = vector_field_explorer::VfApp::new();
    app.layout.help_visible = false;

    let scene = OdeScene {
        equations: ["-y".into(), "x".into(), "0".into()],
        ..OdeScene::default()
    };
    app.state
        .set_ode_scene(scene)
        .expect("starter scene solves");
    app.state.set_field_mode(FieldMode::Ode);

    let _ = app_idle(&ctx, &mut app, width, 1500.0);
    click_app_label(&ctx, &mut app, width, 1500.0, "Open ODE");
    if compact {
        app.sheet_expanded = SheetSize::Expanded;
        assert_eq!(app.sheet, SheetState::Ode);
    } else {
        assert!(app.layout.ode_expanded, "the wide rail opens");
    }
    let out = app_idle(&ctx, &mut app, width, 1500.0);
    assert!(
        app.state.ode_solution.is_some(),
        "the starter scene is solved"
    );
    assert!(
        !find(&nodes(&out), "Step").expect("Step control").disabled,
        "Step is available with a solution"
    );

    step_from_zero(&ctx, &mut app, width, 1500.0);
    assert!(
        marker_y(&app) > 0.0,
        "{width} pt: dx/dt = -y starts toward positive y: {}",
        marker_y(&app)
    );
    assert!(
        (app.state.time as f64 - ODE_STEP).abs() < 1e-5,
        "{width} pt: one Step advances the shared clock"
    );
    let out = app_idle(&ctx, &mut app, width, 1500.0);
    assert!(
        has(
            &nodes(&out),
            &format!("Shared clock t = {:.2} s", app.state.time)
        ),
        "the trajectory readout follows the shared clock"
    );

    replace_editor_text(&ctx, &mut app, width, 1500.0, "-y", "y");
    assert_eq!(app.state.ode.equations[0], "y", "the dx editor commits");
    replace_editor_text(&ctx, &mut app, width, 1500.0, "x", "-x");
    assert_eq!(
        app.state.ode.equations,
        ["y".to_owned(), "-x".to_owned(), "0".to_owned()],
        "the edited model is committed"
    );
    let _ = app_idle(&ctx, &mut app, width, 1500.0);

    step_from_zero(&ctx, &mut app, width, 1500.0);
    assert!(
        marker_y(&app) < 0.0,
        "{width} pt: dx/dt = y reverses the motion: {}",
        marker_y(&app)
    );
    assert!(
        (app.state.time as f64 - ODE_STEP).abs() < 1e-5,
        "{width} pt: Step still advances the same shared clock"
    );

    let original = ["-y".to_owned(), "x".to_owned(), "0".to_owned()];
    let mut undos = 0;
    while app.state.ode.equations != original && undos < 4 {
        assert!(app.undo_document(&ctx), "{width} pt: the edit is undoable");
        let _ = app_idle(&ctx, &mut app, width, 1500.0);
        undos += 1;
    }
    assert_eq!(
        app.state.ode.equations, original,
        "{width} pt: undo restores the original equations"
    );
    assert_eq!(
        app.ode.draft.equations, original,
        "{width} pt: undo rebinds the panel draft"
    );
    let out = app_idle(&ctx, &mut app, width, 1500.0);
    let painted = nodes(&out);
    assert!(
        text_input(&painted, "-y").is_some(),
        "{width} pt: the original dx text returns"
    );
    assert!(
        text_input(&painted, "x").is_some(),
        "{width} pt: the original dy text returns"
    );

    step_from_zero(&ctx, &mut app, width, 1500.0);
    assert!(
        marker_y(&app) > 0.0,
        "{width} pt: undoing restores positive motion: {}",
        marker_y(&app)
    );

    replace_editor_text(&ctx, &mut app, width, 1500.0, "-y", "y+");
    let out = app_idle(&ctx, &mut app, width, 1500.0);
    let painted = nodes(&out);
    assert_eq!(
        app.state.ode.equations, original,
        "{width} pt: an invalid equation keeps the committed model"
    );
    assert!(
        has_containing(&painted, "equation"),
        "{width} pt: the validation error is visible: {:?}",
        painted.iter().map(|node| &node.label).collect::<Vec<_>>()
    );
    assert!(
        has(
            &painted,
            "ODE solution unavailable; fix the scene to draw a chart."
        ),
        "{width} pt: the chart honestly reports the rejected draft"
    );
}

#[test]
fn ode_model_edit_reverses_motion_and_undo_restores_it() {
    run_ode_model_edit_case(1200.0, false);
    run_ode_model_edit_case(390.0, true);
}

#[test]
fn ode_help_rows_state_the_model_limits() {
    let text = ode_help_rows()
        .iter()
        .map(|row| format!("{} {}", row.input, row.action))
        .collect::<Vec<_>>()
        .join(" ");
    for needle in [
        "fixed-step RK4",
        "no private timer",
        "bounded",
        "phase portrait",
        "current formula field",
    ] {
        assert!(text.contains(needle), "ODE help is missing {needle}");
    }
}

#[test]
fn ode_layout_defaults_are_collapsed_and_sanitized() {
    let layout = LayoutState::default();
    assert!(
        !layout.ode_expanded,
        "the ODE panel starts collapsed to its rail"
    );
    assert_eq!(layout.ode_width, DEFAULT_ODE_WIDTH);

    let mut layout = LayoutState {
        ode_width: f32::NAN,
        ..Default::default()
    }
    .sanitized();
    assert_eq!(layout.ode_width, DEFAULT_ODE_WIDTH);
    layout.toggle_ode();
    assert!(layout.ode_expanded);

    let mut sheet = SheetState::default();
    sheet.open(SheetState::Ode);
    assert!(sheet.shows(SheetState::Ode));
}
