//! Issue #422: the reset menu actions must match their labels and scopes.
//!
//! These tests drive the real app seam and check the document/history
//! boundaries across modes, CAS, plot kinds, runtime state and saved scenes.

use eframe::egui;
use glam::Vec3;

use crate::support;

use vector_field_explorer::VfApp;
use vector_field_explorer::camera::OrbitCamera;
use vector_field_explorer::colormap::Colormap;
use vector_field_explorer::domain::Domain;
use vector_field_explorer::field_probe::{GaussianSurface, SurfaceKind};
use vector_field_explorer::fly_camera::FlyCamera;
use vector_field_explorer::induction::InductionScene;
use vector_field_explorer::material::MaterialScene;
use vector_field_explorer::maxwell::MaxwellScene;
use vector_field_explorer::ode::OdeScene;
use vector_field_explorer::parameters::{Parameter, ParameterSet};
use vector_field_explorer::plot::PlotKind;
use vector_field_explorer::plot_state::PlotState;
use vector_field_explorer::render::Camera;
use vector_field_explorer::scene_document::{SceneCamera, SceneDocument};
use vector_field_explorer::sim_clock::SimClock;
use vector_field_explorer::source_scene::FieldMode;
use vector_field_explorer::source_scene::{SourceKindTag, SourceScene};
use vector_field_explorer::ui::menu::{self, MenuAction};
use vector_field_explorer::ui::presets::PresetPanel;
use vector_field_explorer::viewmodel::{DEFAULT_DENSITY_2D, LeftClickAction, State};

const MODES: [FieldMode; 6] = [
    FieldMode::Formula,
    FieldMode::Sources,
    FieldMode::Induction,
    FieldMode::Ode,
    FieldMode::Materials,
    FieldMode::Maxwell,
];

const PLOT_KINDS: [PlotKind; 3] = [
    PlotKind::VectorField,
    PlotKind::Curve2D,
    PlotKind::Surface3D,
];

/// Every field-mode × plot-kind combination, all 18 of them. Entering Ode,
/// Materials or Maxwell from a scalar view defaults to VectorField, but the
/// always-present plot-kind selector can switch to Curve2D/Surface3D afterwards
/// while preserving the active adapter.
fn mode_kind_cases() -> Vec<(FieldMode, PlotKind)> {
    MODES
        .into_iter()
        .flat_map(|mode| PLOT_KINDS.map(move |kind| (mode, kind)))
        .collect()
}

/// Enter a field mode and then select the requested plot kind through the same
/// `set_plot_kind` call the always-present plot-kind selector makes. Setting
/// the kind after the mode keeps all 18 mode/kind combinations reachable even
/// for modes whose entry path defaults to the vector view.
fn prepare_mode_kind(app: &mut VfApp, mode: FieldMode, kind: PlotKind) {
    app.state.set_field_mode(mode);
    if app.state.plot.kind != kind {
        assert!(
            app.state.set_plot_kind(kind),
            "{mode:?} {kind:?} selects its plot kind"
        );
    }
}

fn frame(ctx: &egui::Context, app: &mut VfApp) -> egui::FullOutput {
    frame_events(ctx, app, Vec::new())
}

fn frame_events(
    ctx: &egui::Context,
    app: &mut VfApp,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut native = eframe::Frame::_new_kittest();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            events,
            ..Default::default()
        },
        |ui| eframe::App::ui(app, ui, &mut native),
    );
    output.textures_delta.clear();
    output
}

fn moved(pos: egui::Pos2) -> egui::Event {
    egui::Event::PointerMoved(pos)
}

fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

/// The accesskit node carrying `label`, in screen coordinates. A button wins
/// over a plain label with the same text.
fn labelled_rect(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let matches = |text: &str| {
                text == label
                    || text
                        .strip_prefix(label)
                        .is_some_and(|rest| rest.starts_with(' '))
            };
            if !node.label().is_some_and(matches) && !node.value().is_some_and(matches) {
                return None;
            }
            let bounds = node.bounds()?;
            Some((
                node.role() == egui::Role::Button,
                egui::Rect::from_min_max(
                    egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                    egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                ),
            ))
        })
        .min_by(|a, b| b.0.cmp(&a.0).then(a.1.left().total_cmp(&b.1.left())))
        .map(|(_, rect)| rect)
}

fn settle(ctx: &egui::Context, app: &mut VfApp) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = frame(ctx, app);
    }
    frame(ctx, app)
}

fn click(ctx: &egui::Context, app: &mut VfApp, pos: egui::Pos2) {
    let _ = frame_events(ctx, app, vec![moved(pos), pointer(pos, true)]);
    let _ = frame_events(ctx, app, vec![pointer(pos, false)]);
}

fn menu_action(ctx: &egui::Context, app: &mut VfApp, group: &str, item: &str) {
    let out = settle(ctx, app);
    let group = labelled_rect(&out, group)
        .unwrap_or_else(|| panic!("the menu bar paints the {group:?} button"));
    click(ctx, app, group.center());
    let out = settle(ctx, app);
    let item =
        labelled_rect(&out, item).unwrap_or_else(|| panic!("the {group:?} menu paints {item:?}"));
    click(ctx, app, item.center());
}

fn text_input_rect(output: &egui::FullOutput, value: &str) -> Option<egui::Rect> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    update.nodes.iter().find_map(|(_, node)| {
        if node.role() != egui::Role::TextInput || node.value() != Some(value) {
            return None;
        }
        let bounds = node.bounds()?;
        Some(egui::Rect::from_min_max(
            egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
            egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
        ))
    })
}

fn focus_formula_field(ctx: &egui::Context, app: &mut VfApp) {
    let out = settle(ctx, app);
    let field = text_input_rect(&out, app.state.active_source())
        .expect("the formula bar exposes its active text field");
    click(ctx, app, field.center());
}

fn replace_selected_text(text: &str) -> Vec<egui::Event> {
    vec![
        egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        },
        egui::Event::Text(text.to_owned()),
        egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        },
    ]
}

/// Run two frames so transition-owned camera mirrors and clock time settle
/// before a test reads the observable state.
fn idle(ctx: &egui::Context, app: &mut VfApp) {
    let _ = frame(ctx, app);
    let _ = frame(ctx, app);
}

fn action(ctx: &egui::Context, app: &mut VfApp, action: MenuAction) {
    app.apply_menu_action_for_test(action, ctx);
}

fn camera_pose(camera: &Camera) -> ([f32; 2], f32) {
    (camera.position, camera.scale)
}

fn sphere() -> GaussianSurface {
    GaussianSurface {
        kind: SurfaceKind::Sphere,
        center: Vec3::new(0.5, 0.0, 0.0),
        axis: Vec3::Z,
        size: Vec3::splat(0.5),
        segments: 8,
    }
}

fn custom_parameters() -> ParameterSet {
    ParameterSet {
        version: 1,
        entries: vec![Parameter {
            name: "k".into(),
            value: 2.0,
            min: Some(0.1),
            max: Some(9.0),
            step: 0.1,
        }],
    }
}

/// Dirty every durable mode scene, document field, plot draft/setting, display
/// control, camera pose and CAS input. Field mode is left at Formula so each
/// test can enter the mode it is exercising truthfully.
fn dirty_document(app: &mut VfApp) {
    assert!(app.state.set_formula("x, y, z".into()));
    assert!(app.state.commit_parameters(custom_parameters()).is_ok());
    assert!(app.state.set_density(16));
    assert!(app.state.set_colormap(Colormap::Turbo));
    assert!(app.state.set_domain(Vec3::splat(-2.0), Vec3::splat(3.0)));
    assert!(app.state.set_mode(true));
    assert!(app.state.add_probe_surface(sphere()).is_ok());
    assert!(app.state.set_arrow_scale(2.0));
    assert!(
        app.state
            .set_left_click_action(LeftClickAction::AddParticles)
    );
    assert!(app.state.set_particles(true));
    assert!(app.state.set_streamlines(true));
    assert!(app.state.set_scalar_grid_side(32).is_ok());
    assert!(app.state.set_scalar_contour_levels(4).is_ok());

    let mut sources = SourceScene::default();
    sources
        .add(SourceKindTag::PointCharge.default_source())
        .expect("source scene accepts one charge");
    assert!(app.state.set_source_scene(sources));
    assert!(app.state.set_induction_scene(InductionScene {
        radius: 1.75,
        ..InductionScene::default()
    }));
    assert!(
        app.state
            .set_ode_scene(OdeScene {
                duration: 3.0,
                ..OdeScene::default()
            })
            .is_ok()
    );
    assert!(
        app.state
            .set_material_scene(MaterialScene {
                radius: 2.25,
                ..MaterialScene::default()
            })
            .is_ok()
    );
    assert!(app.state.set_maxwell_scene(MaxwellScene {
        elements: 64,
        ..MaxwellScene::default()
    }));

    app.state
        .restore_plot_drafts("cos(x)".into(), "sin(x) * cos(y)".into());
    assert!(app.state.set_plot_kind(PlotKind::Surface3D));
    assert!(app.state.set_plot_samples(512));
    assert!(app.state.set_plot_resolution(80));
    assert!(app.state.set_plot_width(0.05));
    assert!(app.state.set_plot_auto_height(false));
    assert!(app.state.set_plot_height_range(0.0, 2.0));

    app.controls.density = 16;
    app.controls.colormap = Colormap::Turbo;
    app.controls.domain_min = Vec3::splat(-2.0);
    app.controls.domain_max = Vec3::splat(3.0);
    app.controls.arrow_scale = 2.0;
    app.controls.left_click_action = LeftClickAction::AddParticles;
    app.controls.particles = true;
    app.controls.streamlines = true;
    app.controls.scalar_grid_side = 32;
    app.controls.scalar_contour_levels = 4;
    app.orbit.yaw = 1.1;
    app.orbit.pitch = 0.4;
    app.orbit.target = Vec3::new(1.0, 2.0, 3.0);
    app.camera.position = [4.0, -2.0];
    app.camera.scale = 0.5;
    #[cfg(not(target_arch = "wasm32"))]
    {
        app.cas.input = "z^2".into();
    }
}

fn dirty_clock(app: &mut VfApp) {
    app.clock.set_speed(2.5);
    app.clock.advance(0.5);
    app.clock.set_playing(false);
    app.clock.loop_period = Some(3.0);
    app.state.set_time(app.clock.time);
}

/// Prime live 3D Formula runtime state: particles, trails, a click seed and a
/// non-default clock. Live runtime particles exist only in Formula/vector view,
/// so this fixture asserts that truthful precondition. Controls mirror the
/// toggles so a frame does not overwrite them.
fn prime_runtime(app: &mut VfApp) -> (usize, usize) {
    assert_eq!(
        app.state.field_mode,
        FieldMode::Formula,
        "live runtime particles require Formula mode"
    );
    assert_eq!(
        app.state.plot.kind,
        PlotKind::VectorField,
        "live runtime particles require the vector view"
    );
    app.state.set_particles(true);
    app.state.set_streamlines(true);
    app.controls.particles = true;
    app.controls.streamlines = true;
    let (particles, seeds) = {
        let mut harness = app.test_harness();
        harness.advance_clock(0.5);
        harness.advance_simulation();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 200.0));
        harness.apply_click(
            LeftClickAction::SeedStreamline,
            rect.center(),
            rect,
            1.0,
            0.0,
        );
        (harness.particle_snapshot().3, harness.click_seed_count())
    };
    app.clock.set_speed(2.5);
    app.clock.set_playing(false);
    app.clock.loop_period = Some(3.0);
    assert!(particles > 0, "runtime fixture needs live particles");
    assert!(seeds > 0, "runtime fixture needs a click seed");
    (particles, seeds)
}

fn loaded_scene_app() -> (tempfile::TempDir, VfApp, SceneDocument) {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = VfApp::new();
    app.presets = PresetPanel::new_with_dir(dir.path().to_path_buf()).expect("panel");
    let document = SceneDocument::capture(
        "Saved experiment",
        vector_field_explorer::persistence::ViewRecord::capture(&app.state),
        app.state.parameters.clone(),
        SceneCamera::default(),
    );
    app.presets
        .insert_scene(document.clone())
        .expect("saved scene stores");
    app.presets.bind_active_scene(document.clone());
    (dir, app, document)
}

#[test]
fn reset_simulation_is_runtime_only_and_undo_free_in_every_mode_and_kind() {
    let ctx = support::context();
    for (mode, kind) in mode_kind_cases() {
        let mut app = VfApp::new();
        dirty_document(&mut app);
        prepare_mode_kind(&mut app, mode, kind);
        let live = if mode == FieldMode::Formula && kind == PlotKind::VectorField {
            Some(prime_runtime(&mut app))
        } else {
            dirty_clock(&mut app);
            None
        };
        idle(&ctx, &mut app);
        let history = app.history_len();
        let document_before = app.capture_document_for_test();
        let formula = app.state.formula.clone();
        let parameters = app.state.parameters.clone();
        let plot_kind = app.state.plot.kind;
        let controls_density = app.controls.density;
        let orbit = app.orbit;
        let camera = camera_pose(&app.camera);
        #[cfg(not(target_arch = "wasm32"))]
        let cas_input = app.cas.input.clone();

        action(&ctx, &mut app, MenuAction::ResetSimulation);

        assert_eq!(
            app.history_len(),
            history,
            "{mode:?}/{kind:?}: runtime reset is not undoable"
        );
        assert_eq!(
            app.capture_document_for_test(),
            document_before,
            "{mode:?}/{kind:?}"
        );
        assert_eq!(
            app.clock,
            SimClock::default(),
            "{mode:?}/{kind:?}: fresh clock"
        );
        assert_eq!(app.state.time, 0.0, "{mode:?}/{kind:?}");
        let snapshot = app.test_harness().particle_snapshot();
        assert_eq!(snapshot.3, 0, "{mode:?}/{kind:?}: particle cloud clears");
        assert!(snapshot.0.is_empty(), "{mode:?}/{kind:?}");
        assert_eq!(
            app.test_harness().click_seed_count(),
            0,
            "{mode:?}/{kind:?}: seeds clear"
        );
        if let Some((particles, seeds)) = live {
            assert!(particles > 0 && seeds > 0, "{mode:?}/{kind:?}");
        }
        assert_eq!(app.state.formula, formula, "{mode:?}/{kind:?}");
        assert_eq!(app.state.parameters, parameters, "{mode:?}/{kind:?}");
        assert_eq!(app.state.field_mode, mode, "{mode:?}/{kind:?}");
        assert_eq!(app.state.plot.kind, plot_kind, "{mode:?}/{kind:?}");
        assert_eq!(app.controls.density, controls_density, "{mode:?}/{kind:?}");
        assert_eq!(app.orbit, orbit, "{mode:?}/{kind:?}");
        assert_eq!(camera_pose(&app.camera), camera, "{mode:?}/{kind:?}");
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(
            app.cas.input, cas_input,
            "{mode:?}/{kind:?}: CAS session is unrelated to runtime"
        );
    }
}

#[test]
fn reset_all_controls_resets_display_only_once_per_mode() {
    let ctx = support::context();
    for (mode, kind) in mode_kind_cases() {
        let mut app = VfApp::new();
        dirty_document(&mut app);
        prepare_mode_kind(&mut app, mode, kind);
        let live = if mode == FieldMode::Formula && kind == PlotKind::VectorField {
            Some(prime_runtime(&mut app))
        } else {
            dirty_clock(&mut app);
            None
        };
        idle(&ctx, &mut app);
        let history = app.history_len();
        let formula = app.state.formula.clone();
        let parameters = app.state.parameters.clone();
        let sources = app.state.sources.clone();
        let induction = app.state.induction.clone();
        let ode = app.state.ode.clone();
        let material = app.state.material.clone();
        let maxwell = app.state.maxwell.clone();
        let plot_kind = app.state.plot.kind;
        let curve_source = app.state.plot.curve.source.clone();
        let surface_source = app.state.plot.surface.source.clone();
        let plot_settings = (
            app.state.plot.settings.curve_samples,
            app.state.plot.settings.surface_resolution,
            app.state.plot.settings.line_width,
            app.state.plot.settings.auto_height,
            app.state.plot.settings.height_min,
            app.state.plot.settings.height_max,
        );
        let probes = app.state.probe_surfaces().len();
        let orbit = app.orbit;
        let camera = camera_pose(&app.camera);
        let clock = app.clock;
        let time = app.state.time;
        let pre_density = app.state.density;
        let pre_colormap = app.state.colormap;
        let seeds = app.test_harness().click_seed_count();
        #[cfg(not(target_arch = "wasm32"))]
        let cas_input = app.cas.input.clone();
        let (pre_particles, pre_seeds) = live.unwrap_or((0, 0));
        let expected_density = if mode == FieldMode::Induction && app.state.is_3d() {
            vector_field_explorer::induction::MAX_INDUCTION_DENSITY_3D
        } else {
            DEFAULT_DENSITY_2D
        };
        if live.is_some() {
            assert!(pre_particles > 0 && pre_seeds > 0, "{mode:?}");
            assert_eq!(
                app.test_harness().particle_snapshot().3,
                pre_particles,
                "{mode:?}: live cloud exists before reset"
            );
            assert_eq!(
                app.test_harness().click_seed_count(),
                pre_seeds,
                "{mode:?}: live seed exists before reset"
            );
        }

        action(&ctx, &mut app, MenuAction::ResetAllControls);
        idle(&ctx, &mut app);

        assert_eq!(
            app.state.density, expected_density,
            "{mode:?}: density returns to the mode-capped default"
        );
        assert_eq!(app.state.colormap, Colormap::Viridis, "{mode:?}");
        assert_eq!(app.state.domain.min, Vec3::splat(-1.0), "{mode:?}");
        assert_eq!(app.controls.density, expected_density, "{mode:?}");
        assert_eq!(app.controls.colormap, Colormap::Viridis, "{mode:?}");
        assert_eq!(app.controls.arrow_scale, 1.0, "{mode:?}");
        assert_eq!(
            app.controls.left_click_action,
            LeftClickAction::SeedStreamline,
            "{mode:?}"
        );
        assert!(
            !app.controls.particles,
            "{mode:?}: particle display resets off"
        );
        assert!(!app.controls.streamlines, "{mode:?}: streams reset off");
        assert!(!app.state.particles, "{mode:?}");
        assert!(!app.state.streamlines, "{mode:?}");
        assert_eq!(app.history_len(), history + 1, "{mode:?}: one undo entry");
        assert_eq!(
            app.next_undo_label(),
            Some("reset all controls"),
            "{mode:?}"
        );
        assert_eq!(app.state.formula, formula, "{mode:?}");
        assert_eq!(app.state.parameters, parameters, "{mode:?}");
        assert_eq!(
            app.state.field_mode, mode,
            "{mode:?}: mode scene and mode survive"
        );
        assert_eq!(app.state.sources, sources, "{mode:?}");
        assert_eq!(app.state.induction, induction, "{mode:?}");
        assert_eq!(app.state.ode, ode, "{mode:?}");
        assert_eq!(app.state.material, material, "{mode:?}");
        assert_eq!(app.state.maxwell, maxwell, "{mode:?}");
        assert_eq!(app.state.plot.kind, plot_kind, "{mode:?}");
        assert_eq!(app.state.plot.curve.source, curve_source, "{mode:?}");
        assert_eq!(app.state.plot.surface.source, surface_source, "{mode:?}");
        assert_eq!(
            (
                app.state.plot.settings.curve_samples,
                app.state.plot.settings.surface_resolution,
                app.state.plot.settings.line_width,
                app.state.plot.settings.auto_height,
                app.state.plot.settings.height_min,
                app.state.plot.settings.height_max,
            ),
            plot_settings,
            "{mode:?}: plot settings survive"
        );
        assert_eq!(
            app.state.probe_surfaces().len(),
            probes,
            "{mode:?}: overlays survive"
        );
        assert_eq!(app.orbit, orbit, "{mode:?}: camera pose survives");
        assert_eq!(camera_pose(&app.camera), camera, "{mode:?}");
        assert_eq!(app.clock, clock, "{mode:?}: clock survives");
        assert_eq!(app.state.time, time, "{mode:?}: simulation time survives");
        assert_eq!(
            app.test_harness().click_seed_count(),
            seeds,
            "{mode:?}: click seeds survive"
        );
        if live.is_some() {
            assert!(pre_particles > 0 && pre_seeds > 0, "{mode:?}");
            let snapshot = app.test_harness().particle_snapshot();
            assert_eq!(
                snapshot.3, 0,
                "{mode:?}: resetting Particles off clears the live cloud"
            );
            assert!(snapshot.0.is_empty(), "{mode:?}");
        } else {
            assert_eq!(
                app.test_harness().particle_snapshot().3,
                0,
                "{mode:?}: no runtime cloud existed"
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(app.cas.input, cas_input, "{mode:?}: CAS session survives");
        assert!(app.undo_document(&ctx), "{mode:?}: undo is available");
        assert_eq!(
            app.state.density, pre_density,
            "{mode:?}: undo restores controls state"
        );
        assert_eq!(app.state.colormap, pre_colormap, "{mode:?}");
        assert_eq!(
            app.state.field_mode, mode,
            "{mode:?}/{kind:?}: undo restores the mode"
        );
        assert_eq!(
            app.state.plot.kind, kind,
            "{mode:?}/{kind:?}: undo restores the plot kind"
        );
        assert!(
            app.state.particles,
            "{mode:?}: undo restores particle toggle"
        );
        assert!(
            app.state.streamlines,
            "{mode:?}: undo restores stream toggle"
        );
    }
}

#[test]
fn reset_workspace_clears_scenes_plot_and_cas_once() {
    let ctx = support::context();
    let mut app = VfApp::new();
    dirty_document(&mut app);
    app.state.set_field_mode(FieldMode::Formula);
    assert!(app.state.set_plot_kind(PlotKind::VectorField));
    let (particles, seeds) = prime_runtime(&mut app);
    // Dirty a scalar plot kind and pause there so the reset must also restore
    // the vector view while preserving the live runtime cloud and seeds.
    assert!(app.state.set_plot_kind(PlotKind::Surface3D));
    idle(&ctx, &mut app);
    let history = app.history_len();
    let formula = app.state.formula.clone();
    let parameters = app.state.parameters.clone();
    let controls_density = app.controls.density;
    let controls_colormap = app.controls.colormap;
    let controls_particles = app.controls.particles;
    let controls_streamlines = app.controls.streamlines;
    let orbit = app.orbit;
    let camera = camera_pose(&app.camera);
    let clock = app.clock;
    let time = app.state.time;
    let probes = app.state.probe_surfaces().len();
    let fly = FlyCamera::from_orbit(&app.orbit, 1.0);
    app.fly = Some(fly);
    let surface_dirty = app.state.plot.surface.source.clone();
    assert_ne!(surface_dirty, "exp(-(x^2+y^2))");

    action(&ctx, &mut app, MenuAction::ResetWorkspace);
    idle(&ctx, &mut app);

    assert_eq!(app.history_len(), history + 1);
    assert_eq!(app.next_undo_label(), Some("reset workspace"));
    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert!(app.state.sources.entries.is_empty());
    assert_eq!(app.state.induction, InductionScene::default());
    assert_eq!(app.state.ode, OdeScene::default());
    assert_eq!(app.state.material, MaterialScene::default());
    assert_eq!(app.state.maxwell, MaxwellScene::default());
    assert_eq!(app.state.plot.kind, PlotKind::VectorField);
    let defaults = PlotState::default();
    assert_eq!(app.state.plot.curve.source, defaults.curve.source);
    assert_eq!(app.state.plot.surface.source, defaults.surface.source);
    assert_eq!(
        app.state.plot.settings.curve_samples,
        defaults.settings.curve_samples
    );
    assert_eq!(
        app.state.plot.settings.surface_resolution,
        defaults.settings.surface_resolution
    );
    assert_eq!(
        app.state.plot.settings.line_width,
        defaults.settings.line_width
    );
    assert_eq!(
        app.state.plot.settings.auto_height,
        defaults.settings.auto_height
    );
    assert_eq!(
        app.state.plot.settings.height_min,
        defaults.settings.height_min
    );
    assert_eq!(
        app.state.plot.settings.height_max,
        defaults.settings.height_max
    );
    assert_eq!(app.bar.text, formula);
    assert_eq!(
        app.state.formula, formula,
        "workspace reset preserves formula"
    );
    assert_eq!(app.state.parameters, parameters);
    assert_eq!(app.controls.density, controls_density, "controls survive");
    assert_eq!(app.controls.colormap, controls_colormap);
    assert_eq!(app.controls.particles, controls_particles);
    assert_eq!(app.controls.streamlines, controls_streamlines);
    assert_eq!(app.orbit, orbit, "camera survives");
    assert_eq!(camera_pose(&app.camera), camera);
    assert_eq!(app.fly, Some(fly), "fly mode survives workspace reset");
    assert_eq!(app.clock, clock, "runtime clock survives workspace reset");
    assert_eq!(
        app.state.time, time,
        "simulation time survives workspace reset"
    );
    assert_eq!(app.state.probe_surfaces().len(), probes, "overlays survive");
    assert_eq!(app.test_harness().particle_snapshot().3, particles);
    assert_eq!(app.test_harness().click_seed_count(), seeds);
    assert!(particles > 0 && seeds > 0);
    #[cfg(not(target_arch = "wasm32"))]
    assert_eq!(app.cas.input, "x", "native CAS session clears");

    assert!(app.undo_document(&ctx));
    assert_eq!(app.state.plot.kind, PlotKind::Surface3D);
    assert_eq!(app.state.plot.surface.source, surface_dirty);
    assert!(!app.state.sources.entries.is_empty());
    assert_eq!(app.state.formula, formula);
    #[cfg(not(target_arch = "wasm32"))]
    assert_eq!(app.cas.input, "x", "undo restores the document, not CAS");
}

#[test]
fn reset_workspace_returns_to_formula_from_every_mode_and_kind_once() {
    let ctx = support::context();
    for (mode, kind) in mode_kind_cases() {
        let mut app = VfApp::new();
        dirty_document(&mut app);
        prepare_mode_kind(&mut app, mode, kind);
        dirty_clock(&mut app);
        idle(&ctx, &mut app);
        assert_eq!(app.state.plot.kind, kind, "{mode:?}/{kind:?}");
        let history = app.history_len();
        let formula = app.state.formula.clone();
        let parameters = app.state.parameters.clone();
        let controls_density = app.controls.density;
        let controls_colormap = app.controls.colormap;
        let orbit = app.orbit;
        let camera = camera_pose(&app.camera);
        let clock = app.clock;
        let time = app.state.time;
        let plot_kind = app.state.plot.kind;
        let sources = app.state.sources.clone();
        let surface_dirty = app.state.plot.surface.source.clone();
        let probes = app.state.probe_surfaces().len();

        action(&ctx, &mut app, MenuAction::ResetWorkspace);
        idle(&ctx, &mut app);

        assert_eq!(app.history_len(), history + 1, "{mode:?}: one undo entry");
        assert_eq!(app.next_undo_label(), Some("reset workspace"), "{mode:?}");
        assert_eq!(app.state.field_mode, FieldMode::Formula, "{mode:?}");
        assert!(app.state.sources.entries.is_empty(), "{mode:?}");
        assert_eq!(app.state.induction, InductionScene::default(), "{mode:?}");
        assert_eq!(app.state.ode, OdeScene::default(), "{mode:?}");
        assert_eq!(app.state.material, MaterialScene::default(), "{mode:?}");
        assert_eq!(app.state.maxwell, MaxwellScene::default(), "{mode:?}");
        assert_eq!(app.state.plot.kind, PlotKind::VectorField, "{mode:?}");
        assert_eq!(
            app.state.plot.surface.source,
            PlotState::default().surface.source,
            "{mode:?}"
        );
        assert_eq!(app.state.formula, formula, "{mode:?}");
        assert_eq!(app.state.parameters, parameters, "{mode:?}");
        assert_eq!(app.controls.density, controls_density, "{mode:?}");
        assert_eq!(app.controls.colormap, controls_colormap, "{mode:?}");
        assert_eq!(app.state.probe_surfaces().len(), probes, "{mode:?}");
        assert_eq!(app.orbit, orbit, "{mode:?}");
        assert_eq!(camera_pose(&app.camera), camera, "{mode:?}");
        assert_eq!(app.clock, clock, "{mode:?}");
        assert_eq!(app.state.time, time, "{mode:?}");
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(app.cas.input, "x", "{mode:?}: native CAS clears");

        assert!(app.undo_document(&ctx), "{mode:?}: undo restores workspace");
        assert_eq!(app.state.field_mode, mode, "{mode:?}: mode returns");
        assert_eq!(
            app.state.plot.kind, plot_kind,
            "{mode:?}: plot kind returns"
        );
        assert_eq!(app.state.plot.surface.source, surface_dirty, "{mode:?}");
        assert_eq!(app.state.sources, sources, "{mode:?}");
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(app.cas.input, "x", "{mode:?}: CAS stays cleared after undo");
        if matches!(
            mode,
            FieldMode::Ode | FieldMode::Materials | FieldMode::Maxwell
        ) && kind != PlotKind::VectorField
        {
            assert!(
                app.redo_document(&ctx),
                "{mode:?}/{kind:?}: redo restores the workspace reset"
            );
            assert_eq!(app.state.field_mode, FieldMode::Formula);
            assert_eq!(app.state.plot.kind, PlotKind::VectorField);
            assert!(app.state.sources.entries.is_empty());
            assert_eq!(
                app.state.plot.surface.source,
                PlotState::default().surface.source
            );
        }
    }
}

#[test]
fn reset_document_resets_durable_state_once_and_keeps_cas_clock_and_seeds() {
    let ctx = support::context();
    for (mode, kind) in mode_kind_cases() {
        let mut app = VfApp::new();
        dirty_document(&mut app);
        prepare_mode_kind(&mut app, mode, kind);
        let live = if mode == FieldMode::Formula && kind == PlotKind::VectorField {
            Some(prime_runtime(&mut app))
        } else {
            dirty_clock(&mut app);
            None
        };
        idle(&ctx, &mut app);
        assert_eq!(app.state.plot.kind, kind, "{mode:?}/{kind:?}: fixture kind");
        let history = app.history_len();
        let orbit = app.orbit;
        let camera = camera_pose(&app.camera);
        let clock = app.clock;
        let time = app.state.time;
        let seeds = app.test_harness().click_seed_count();
        let pre_plot_kind = app.state.plot.kind;
        let pre_surface = app.state.plot.surface.source.clone();
        let pre_curve = app.state.plot.curve.source.clone();
        let pre_probes = app.state.probe_surfaces().len();
        #[cfg(not(target_arch = "wasm32"))]
        let cas_input = app.cas.input.clone();
        if let Some((particles, live_seeds)) = live {
            assert!(particles > 0 && live_seeds > 0, "{mode:?}");
            assert_eq!(
                app.test_harness().particle_snapshot().3,
                particles,
                "{mode:?}: live cloud exists before reset"
            );
            assert_eq!(
                app.test_harness().click_seed_count(),
                live_seeds,
                "{mode:?}: live seed exists before reset"
            );
        }

        action(&ctx, &mut app, MenuAction::ResetDocument);
        idle(&ctx, &mut app);

        assert_eq!(app.history_len(), history + 1, "{mode:?}: one undo entry");
        assert_eq!(app.next_undo_label(), Some("reset document"), "{mode:?}");
        let fresh = State::new(false);
        assert_eq!(app.state.formula, fresh.formula, "{mode:?}");
        assert_eq!(app.state.parameters, fresh.parameters, "{mode:?}");
        assert_eq!(app.state.field_mode, FieldMode::Formula, "{mode:?}");
        assert!(app.state.sources.entries.is_empty(), "{mode:?}");
        assert_eq!(app.state.induction, InductionScene::default(), "{mode:?}");
        assert_eq!(app.state.ode, OdeScene::default(), "{mode:?}");
        assert_eq!(app.state.material, MaterialScene::default(), "{mode:?}");
        assert_eq!(app.state.maxwell, MaxwellScene::default(), "{mode:?}");
        assert_eq!(app.state.plot.kind, PlotKind::VectorField, "{mode:?}");
        assert_eq!(
            app.state.plot.surface.source,
            PlotState::default().surface.source,
            "{mode:?}"
        );
        assert_eq!(
            app.state.plot.curve.source,
            PlotState::default().curve.source,
            "{mode:?}"
        );
        assert!(
            app.state.probe_surfaces().is_empty(),
            "{mode:?}: overlays reset"
        );
        assert_eq!(app.state.probe_loops().len(), 0, "{mode:?}");
        assert_eq!(app.controls.density, DEFAULT_DENSITY_2D, "{mode:?}");
        assert_eq!(app.controls.colormap, Colormap::Viridis, "{mode:?}");
        assert!(!app.state.particles, "{mode:?}");
        assert!(!app.state.streamlines, "{mode:?}");
        assert_eq!(app.orbit, OrbitCamera::default(), "{mode:?}");
        assert_eq!(
            camera_pose(&app.camera),
            camera_pose(&Camera::default()),
            "{mode:?}"
        );
        assert_ne!(orbit, app.orbit, "{mode:?}");
        assert_ne!(camera, camera_pose(&app.camera), "{mode:?}");
        assert_eq!(app.clock, clock, "{mode:?}: clock is runtime, not document");
        assert_eq!(app.clock.time, clock.time, "{mode:?}");
        assert_eq!(app.state.time, time, "{mode:?}: state time mirrors runtime");
        assert_eq!(
            app.test_harness().click_seed_count(),
            seeds,
            "{mode:?}: click seeds are runtime and survive"
        );
        if let Some((particles, live_seeds)) = live {
            assert!(particles > 0 && live_seeds > 0, "{mode:?}");
            let snapshot = app.test_harness().particle_snapshot();
            assert_eq!(
                snapshot.3, 0,
                "{mode:?}: resetting the document turns Particles off, clearing the cloud"
            );
            assert!(snapshot.0.is_empty(), "{mode:?}");
        } else {
            assert_eq!(app.test_harness().particle_snapshot().3, 0, "{mode:?}");
        }
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(
            app.cas.input, cas_input,
            "{mode:?}: CAS session is preserved"
        );

        assert!(app.undo_document(&ctx), "{mode:?}: undo is available");
        assert_eq!(app.state.formula, "x, y, z", "{mode:?}");
        assert_eq!(app.state.parameters, custom_parameters(), "{mode:?}");
        assert_eq!(app.state.field_mode, mode, "{mode:?}");
        assert_eq!(app.state.plot.kind, pre_plot_kind, "{mode:?}");
        assert_eq!(app.state.plot.surface.source, pre_surface, "{mode:?}");
        assert_eq!(app.state.plot.curve.source, pre_curve, "{mode:?}");
        assert_eq!(app.state.probe_surfaces().len(), pre_probes, "{mode:?}");
        if matches!(
            mode,
            FieldMode::Ode | FieldMode::Materials | FieldMode::Maxwell
        ) && kind != PlotKind::VectorField
        {
            assert!(
                app.redo_document(&ctx),
                "{mode:?}/{kind:?}: redo restores the document reset"
            );
            assert_eq!(app.state.field_mode, FieldMode::Formula);
            assert_eq!(app.state.plot.kind, PlotKind::VectorField);
            assert_eq!(app.state.formula, State::new(false).formula);
            assert_eq!(
                app.state.plot.surface.source,
                PlotState::default().surface.source
            );
        }
    }
}

#[test]
fn reset_colour_scope_changes_colour_only_once_across_modes_and_kinds() {
    let ctx = support::context();
    for (mode, kind) in mode_kind_cases() {
        let mut app = VfApp::new();
        dirty_document(&mut app);
        prepare_mode_kind(&mut app, mode, kind);
        dirty_clock(&mut app);
        idle(&ctx, &mut app);
        let history = app.history_len();
        let formula = app.state.formula.clone();
        let parameters = app.state.parameters.clone();
        let density = app.state.density;
        let domain = app.state.domain;
        let probes = app.state.probe_surfaces().len();
        let orbit = app.orbit;
        let camera = camera_pose(&app.camera);
        let clock = app.clock;
        #[cfg(not(target_arch = "wasm32"))]
        let cas_input = app.cas.input.clone();

        action(&ctx, &mut app, MenuAction::ResetColorScope);
        idle(&ctx, &mut app);

        assert_eq!(app.state.colormap, Colormap::Viridis, "{mode:?}/{kind:?}");
        assert_eq!(
            app.history_len(),
            history + 1,
            "{mode:?}/{kind:?}: one undo entry"
        );
        assert_eq!(
            app.next_undo_label(),
            Some("reset colour"),
            "{mode:?}/{kind:?}"
        );
        assert_eq!(app.state.field_mode, mode, "{mode:?}/{kind:?}");
        assert_eq!(app.state.plot.kind, kind, "{mode:?}/{kind:?}");
        assert_eq!(app.state.formula, formula, "{mode:?}/{kind:?}");
        assert_eq!(app.state.parameters, parameters, "{mode:?}/{kind:?}");
        assert_eq!(app.state.density, density, "{mode:?}/{kind:?}");
        assert_eq!(app.state.domain, domain, "{mode:?}/{kind:?}");
        assert_eq!(
            app.state.probe_surfaces().len(),
            probes,
            "{mode:?}/{kind:?}"
        );
        assert_eq!(app.orbit, orbit, "{mode:?}/{kind:?}");
        assert_eq!(camera_pose(&app.camera), camera, "{mode:?}/{kind:?}");
        assert_eq!(app.clock, clock, "{mode:?}/{kind:?}");
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(app.cas.input, cas_input, "{mode:?}/{kind:?}");
        assert!(app.undo_document(&ctx), "{mode:?}/{kind:?}");
        assert_eq!(app.state.colormap, Colormap::Turbo, "{mode:?}/{kind:?}");
        assert_eq!(app.state.field_mode, mode, "{mode:?}/{kind:?}");
        assert_eq!(app.state.plot.kind, kind, "{mode:?}/{kind:?}");
    }
}

#[test]
fn reset_camera_resets_only_the_camera_pose_once() {
    let ctx = support::context();
    for (mode, kind) in mode_kind_cases() {
        let mut app = VfApp::new();
        dirty_document(&mut app);
        prepare_mode_kind(&mut app, mode, kind);
        dirty_clock(&mut app);
        idle(&ctx, &mut app);
        let fly = FlyCamera::from_orbit(&app.orbit, 1.0);
        app.fly = Some(fly);
        let changed_orbit = app.orbit;
        let changed_camera = camera_pose(&app.camera);
        let changed_plot_camera = app.test_harness().plot_camera().target;
        let history = app.history_len();
        let formula = app.state.formula.clone();
        let parameters = app.state.parameters.clone();
        let density = app.state.density;
        let colormap = app.state.colormap;
        let probes = app.state.probe_surfaces().len();
        let clock = app.clock;
        #[cfg(not(target_arch = "wasm32"))]
        let cas_input = app.cas.input.clone();

        action(&ctx, &mut app, MenuAction::ResetCamera);
        idle(&ctx, &mut app);

        assert_eq!(app.orbit, OrbitCamera::default(), "{mode:?}/{kind:?}");
        assert_eq!(
            camera_pose(&app.camera),
            camera_pose(&Camera::default()),
            "{mode:?}/{kind:?}"
        );
        assert!(app.fly.is_none(), "{mode:?}/{kind:?}: leaves fly");
        assert_eq!(app.history_len(), history + 1, "{mode:?}/{kind:?}");
        assert_eq!(
            app.next_undo_label(),
            Some("reset camera"),
            "{mode:?}/{kind:?}"
        );
        assert_eq!(app.state.field_mode, mode, "{mode:?}/{kind:?}");
        assert_eq!(app.state.plot.kind, kind, "{mode:?}/{kind:?}");
        assert_eq!(
            app.test_harness().plot_camera().target,
            changed_plot_camera,
            "{mode:?}/{kind:?}: scalar plot camera is untouched"
        );
        assert_eq!(app.state.formula, formula, "{mode:?}/{kind:?}");
        assert_eq!(app.state.parameters, parameters, "{mode:?}/{kind:?}");
        assert_eq!(app.state.density, density, "{mode:?}/{kind:?}");
        assert_eq!(app.state.colormap, colormap, "{mode:?}/{kind:?}");
        assert_eq!(
            app.state.probe_surfaces().len(),
            probes,
            "{mode:?}/{kind:?}"
        );
        assert_eq!(app.clock, clock, "{mode:?}/{kind:?}");
        #[cfg(not(target_arch = "wasm32"))]
        assert_eq!(app.cas.input, cas_input, "{mode:?}/{kind:?}");
        assert!(app.undo_document(&ctx), "{mode:?}/{kind:?}");
        assert_eq!(app.orbit, changed_orbit, "{mode:?}/{kind:?}");
        assert_eq!(
            camera_pose(&app.camera),
            changed_camera,
            "{mode:?}/{kind:?}"
        );
        assert_eq!(app.state.field_mode, mode, "{mode:?}/{kind:?}");
        assert_eq!(app.state.plot.kind, kind, "{mode:?}/{kind:?}");
    }
}

#[test]
fn document_resets_unbind_saved_scene_and_leave_it_untouched() {
    let ctx = support::context();
    for action_kind in [
        MenuAction::ResetColorScope,
        MenuAction::ResetCamera,
        MenuAction::ResetAllControls,
        MenuAction::ResetWorkspace,
        MenuAction::ResetDocument,
    ] {
        for synced_before_reset in [false, true] {
            let (_dir, mut app, document) = loaded_scene_app();
            let saved_formula = document.view.formula.clone();
            // Make the live document differ from the bound baseline and dirty
            // the scope the action resets.
            assert!(app.state.set_formula("x + y".into()));
            assert!(app.state.set_colormap(Colormap::Turbo));
            app.controls.colormap = Colormap::Turbo;
            app.controls.density = 48;
            assert!(app.state.set_density(48));
            app.orbit.yaw = 1.2;
            app.state.set_field_mode(FieldMode::Sources);
            if synced_before_reset {
                // Normal autosave: the live edit becomes the saved scene's
                // content. Reset must still not write its own defaults back.
                idle(&ctx, &mut app);
            }
            assert_eq!(app.presets.active_scene(), Some("Saved experiment"));
            let expected_saved = app
                .presets
                .scenes()
                .get("Saved experiment")
                .cloned()
                .expect("saved scene exists before reset");
            if !synced_before_reset {
                assert_eq!(
                    expected_saved.view.formula, saved_formula,
                    "unsynced fixture keeps the original saved formula"
                );
            } else {
                assert_eq!(
                    expected_saved.view.formula, "x + y",
                    "autosaved fixture records the live edit"
                );
            }

            action(&ctx, &mut app, action_kind);
            assert_eq!(
                app.presets.active_scene(),
                None,
                "{action_kind:?} must unbind the saved scene (synced={synced_before_reset})"
            );
            idle(&ctx, &mut app);

            assert_eq!(
                app.presets.scenes().get("Saved experiment"),
                Some(&expected_saved),
                "{action_kind:?} must not overwrite the saved scene (synced={synced_before_reset})"
            );
        }
    }
}

#[test]
fn simulation_reset_keeps_saved_scene_binding() {
    let ctx = support::context();
    let (_dir, mut app, document) = loaded_scene_app();
    let saved_formula = document.view.formula.clone();
    action(&ctx, &mut app, MenuAction::ResetSimulation);
    idle(&ctx, &mut app);
    assert_eq!(app.presets.active_scene(), Some("Saved experiment"));
    assert_eq!(
        app.presets
            .scenes()
            .get("Saved experiment")
            .map(|s| s.view.formula.clone()),
        Some(saved_formula)
    );
}

#[test]
fn simulation_reset_preserves_a_synced_saved_scene_binding() {
    let ctx = support::context();
    let (_dir, mut app, _document) = loaded_scene_app();
    assert!(app.state.set_formula("x + y".into()));
    idle(&ctx, &mut app);
    assert_eq!(app.presets.active_scene(), Some("Saved experiment"));
    let synced_before = app
        .presets
        .scenes()
        .get("Saved experiment")
        .cloned()
        .expect("synced saved scene");
    assert_eq!(synced_before.view.formula, "x + y");

    action(&ctx, &mut app, MenuAction::ResetSimulation);
    idle(&ctx, &mut app);

    assert_eq!(app.presets.active_scene(), Some("Saved experiment"));
    assert_eq!(
        app.presets.scenes().get("Saved experiment"),
        Some(&synced_before),
        "simulation reset keeps syncing the untouched document to its scene"
    );
    assert_eq!(app.state.formula, "x + y");
}

#[test]
fn noop_document_resets_keep_saved_scene_binding_and_record_nothing() {
    let ctx = support::context();
    for action_kind in [
        MenuAction::ResetColorScope,
        MenuAction::ResetCamera,
        MenuAction::ResetAllControls,
        MenuAction::ResetWorkspace,
        MenuAction::ResetDocument,
    ] {
        let (_dir, mut app, _document) = loaded_scene_app();
        settle(&ctx, &mut app);
        assert_eq!(app.presets.active_scene(), Some("Saved experiment"));
        let history = app.history_len();
        let saved = app
            .presets
            .scenes()
            .get("Saved experiment")
            .cloned()
            .expect("saved scene exists before reset");

        action(&ctx, &mut app, action_kind);

        assert_eq!(
            app.presets.active_scene(),
            Some("Saved experiment"),
            "{action_kind:?}: a no-op reset must not unbind the saved scene"
        );
        assert_eq!(
            app.history_len(),
            history,
            "{action_kind:?}: a no-op reset records no undo entry"
        );
        assert!(
            app.status.receipt.is_none(),
            "{action_kind:?}: a no-op reset publishes no receipt and clears any stale one"
        );
        idle(&ctx, &mut app);
        assert_eq!(app.presets.active_scene(), Some("Saved experiment"));
        assert_eq!(
            app.presets.scenes().get("Saved experiment"),
            Some(&saved),
            "{action_kind:?}: a no-op reset leaves the saved scene intact"
        );
    }
}

#[test]
fn reset_receipts_name_the_scope_and_match_undo_availability() {
    let ctx = support::context();
    for (reset_action, undoable) in [
        (MenuAction::ResetColorScope, true),
        (MenuAction::ResetCamera, true),
        (MenuAction::ResetAllControls, true),
        (MenuAction::ResetWorkspace, true),
        (MenuAction::ResetDocument, true),
        (MenuAction::ResetSimulation, false),
    ] {
        let mut app = VfApp::new();
        dirty_document(&mut app);
        idle(&ctx, &mut app);
        let history = app.history_len();

        action(&ctx, &mut app, reset_action);

        let receipt = app
            .status
            .receipt
            .clone()
            .expect("reset publishes a receipt");
        assert_eq!(
            receipt.summary,
            menu::reset_receipt_text(reset_action, false, undoable)
                .expect("reset has receipt text"),
            "{reset_action:?}"
        );
        if undoable {
            let label =
                menu::reset_history_label(reset_action).expect("undoable reset has a label");
            assert_eq!(
                receipt.undo_label.as_deref(),
                Some(label),
                "{reset_action:?}"
            );
            assert!(
                receipt.undo_token.is_some(),
                "{reset_action:?}: receipt targets its recorded history entry"
            );
            assert_eq!(app.next_undo_label(), Some(label), "{reset_action:?}");
            assert_eq!(
                app.history_len(),
                history + 1,
                "{reset_action:?}: one undo entry"
            );
            assert!(
                app.undo_document(&ctx),
                "{reset_action:?}: undo is available"
            );
            assert!(
                app.status.receipt.is_none(),
                "{reset_action:?}: undo clears the receipt"
            );
        } else {
            assert_eq!(receipt.undo_label, None, "{reset_action:?}: not undoable");
            assert_eq!(
                app.history_len(),
                history,
                "{reset_action:?}: no undo entry"
            );
        }
    }

    // A real document reset that drops an active scene names that consequence.
    let (_dir, mut app, _document) = loaded_scene_app();
    assert!(app.state.set_colormap(Colormap::Turbo));
    app.controls.colormap = Colormap::Turbo;
    assert!(app.state.set_density(48));
    app.controls.density = 48;
    action(&ctx, &mut app, MenuAction::ResetAllControls);
    assert!(
        app.status
            .receipt
            .as_ref()
            .is_some_and(|receipt| receipt.summary.ends_with("Saved scene unbound.")),
        "receipt discloses the saved-scene unbind"
    );
}

#[test]
fn receipt_is_dismissed_after_a_later_committed_edit() {
    let ctx = support::context();
    ctx.enable_accesskit();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    dirty_document(&mut app);
    prepare_mode_kind(&mut app, FieldMode::Formula, PlotKind::VectorField);
    settle(&ctx, &mut app);

    action(&ctx, &mut app, MenuAction::ResetAllControls);
    let out = settle(&ctx, &mut app);
    assert!(app.status.receipt.is_some());
    assert!(
        labelled_rect(&out, "Undo").is_some(),
        "the reset receipt is actionable before a later edit"
    );
    let history = app.history_len();

    // Commit a later edit in the same scope family without touching Undo.
    assert!(app.state.set_density(30));
    app.controls.density = 30;
    settle(&ctx, &mut app);
    assert_eq!(app.history_len(), history + 1, "the later edit committed");
    assert_eq!(app.next_undo_label(), Some("change density"));

    let out = settle(&ctx, &mut app);
    assert!(
        app.status.receipt.is_none(),
        "a later committed edit dismisses the reset receipt"
    );
    assert!(
        labelled_rect(&out, "Undo").is_none(),
        "the stale receipt Undo affordance is absent"
    );
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn default_open_cas_panel_is_a_true_noop_for_reset_workspace() {
    let ctx = support::context();
    let mut app = VfApp::new();
    app.layout.cas_expanded = true;
    settle(&ctx, &mut app);
    assert!(
        app.cas.preview.is_some(),
        "an open default CAS panel refreshes its derived preview"
    );
    let history = app.history_len();

    action(&ctx, &mut app, MenuAction::ResetWorkspace);

    assert_eq!(
        app.history_len(),
        history,
        "no document change or undo entry"
    );
    assert!(
        app.status.receipt.is_none(),
        "a default open CAS panel is not a CAS-only scope change"
    );
}

#[test]
fn non_document_reset_scope_changes_publish_receipt_without_document_undo() {
    let ctx = support::context();
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut app = VfApp::new();
        app.cas.input = "z^2".into();
        settle(&ctx, &mut app);
        let history = app.history_len();

        action(&ctx, &mut app, MenuAction::ResetWorkspace);

        assert_eq!(app.cas.input, "x", "workspace reset clears the CAS session");
        assert_eq!(
            app.history_len(),
            history,
            "CAS is outside the document snapshot, so no undo entry is recorded"
        );
        let receipt = app
            .status
            .receipt
            .as_ref()
            .expect("a CAS-only workspace reset publishes a receipt");
        assert_eq!(receipt.undo_label, None, "no document entry to undo");
        assert_eq!(receipt.undo_token, None, "no document entry to undo");
        assert!(
            receipt
                .summary
                .ends_with("Document unchanged; no undo entry."),
            "receipt states the document was unchanged: {}",
            receipt.summary
        );
    }

    for reset_action in [
        MenuAction::ResetAllControls,
        MenuAction::ResetCamera,
        MenuAction::ResetDocument,
    ] {
        let mut app = VfApp::new();
        app.fly = Some(FlyCamera::default());
        let history = app.history_len();

        action(&ctx, &mut app, reset_action);

        assert!(
            app.fly.is_none(),
            "{reset_action:?}: the stated fly-mode scope is cleared"
        );
        assert_eq!(
            app.history_len(),
            history,
            "{reset_action:?}: fly is runtime state and records no document undo"
        );
        let receipt = app
            .status
            .receipt
            .as_ref()
            .unwrap_or_else(|| panic!("{reset_action:?}: fly-only reset publishes a receipt"));
        assert_eq!(receipt.undo_label, None, "{reset_action:?}");
        assert_eq!(receipt.undo_token, None, "{reset_action:?}");
        assert!(
            receipt
                .summary
                .ends_with("Document unchanged; no undo entry."),
            "{reset_action:?}: {}",
            receipt.summary
        );
    }
}

#[test]
fn receipt_undo_reverts_reset_after_uncommitted_formula_typing() {
    let ctx = support::context();
    ctx.enable_accesskit();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    dirty_document(&mut app);
    prepare_mode_kind(&mut app, FieldMode::Formula, PlotKind::VectorField);
    settle(&ctx, &mut app);

    let starting = app.capture_document_for_test();
    let starting_domain = app.state.domain;
    let starting_density = app.state.density;
    let starting_formula = app.state.formula.clone();
    let history = app.history_len();

    action(&ctx, &mut app, MenuAction::ResetAllControls);
    settle(&ctx, &mut app);
    assert_eq!(app.history_len(), history + 1);
    assert!(app.status.receipt.is_some());

    focus_formula_field(&ctx, &mut app);
    let _ = frame_events(&ctx, &mut app, replace_selected_text("(x, y, z + 1)"));
    assert_eq!(app.state.formula, "(x, y, z + 1)");
    assert_eq!(
        app.history_len(),
        history + 1,
        "typing stays in the open formula session until committed"
    );

    let out = settle(&ctx, &mut app);
    assert!(
        app.status.receipt.is_some(),
        "the active typing session keeps the reset receipt available"
    );
    let undo = labelled_rect(&out, "Undo")
        .expect("the receipt still offers Undo while the formula session is open");

    click(&ctx, &mut app, undo.center());
    let _ = settle(&ctx, &mut app);

    assert_eq!(app.state.domain, starting_domain, "reset was undone");
    assert_eq!(app.state.density, starting_density, "reset was undone");
    assert_eq!(
        app.state.formula, starting_formula,
        "receipt Undo restores the starting experiment, not just the typing preview"
    );
    assert_eq!(app.capture_document_for_test(), starting);
    assert!(app.status.receipt.is_none(), "Undo clears the receipt");
}

#[test]
fn reset_document_through_a_real_frame_restores_document_and_camera() {
    let ctx = support::context();
    ctx.enable_accesskit();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    dirty_document(&mut app);
    prepare_mode_kind(&mut app, FieldMode::Formula, PlotKind::VectorField);
    settle(&ctx, &mut app);

    let starting = app.capture_document_for_test();
    let starting_orbit = app.orbit;
    let starting_camera = camera_pose(&app.camera);
    let history = app.history_len();

    menu_action(&ctx, &mut app, "Edit", "Reset document");
    let out = settle(&ctx, &mut app);

    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.domain, Domain::default());
    assert_eq!(app.state.formula, State::new(false).formula);
    assert_eq!(app.orbit, OrbitCamera::default());
    assert_eq!(camera_pose(&app.camera), camera_pose(&Camera::default()));
    assert!(app.fly.is_none());
    assert_eq!(app.history_len(), history + 1, "one undo entry");
    assert_eq!(app.next_undo_label(), Some("reset document"));
    let undo = labelled_rect(&out, "Undo").expect("the Reset document receipt offers Undo");

    click(&ctx, &mut app, undo.center());
    let _ = settle(&ctx, &mut app);
    assert_eq!(app.capture_document_for_test(), starting);
    assert_eq!(app.orbit, starting_orbit, "Undo restores the starting view");
    assert_eq!(
        camera_pose(&app.camera),
        starting_camera,
        "Undo restores the starting 2D camera mirror"
    );
}

#[test]
fn reset_all_controls_through_a_real_frame_keeps_camera_and_redo_snapshots() {
    let ctx = support::context();
    ctx.enable_accesskit();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    dirty_document(&mut app);
    prepare_mode_kind(&mut app, FieldMode::Formula, PlotKind::VectorField);
    settle(&ctx, &mut app);

    let starting = app.capture_document_for_test();
    let starting_orbit = app.orbit;
    let starting_camera = camera_pose(&app.camera);
    let history = app.history_len();
    assert_ne!(app.state.domain, Domain::default());

    menu_action(&ctx, &mut app, "Edit", "Reset all controls");
    let out = settle(&ctx, &mut app);

    assert_eq!(app.state.domain, Domain::default());
    assert_eq!(
        app.orbit, starting_orbit,
        "Reset all controls keeps the camera pose through the real frame path"
    );
    assert_eq!(camera_pose(&app.camera), starting_camera);
    assert_eq!(app.history_len(), history + 1, "one undo entry");
    assert_eq!(app.next_undo_label(), Some("reset all controls"));
    let after_reset = app.capture_document_for_test();
    assert_eq!(
        after_reset.camera.target,
        starting_orbit.target.to_array(),
        "the recorded reset snapshot keeps the observed camera pose"
    );
    let undo =
        labelled_rect(&out, "Undo").expect("the post-reset receipt offers an Undo affordance");

    click(&ctx, &mut app, undo.center());
    let _ = settle(&ctx, &mut app);
    assert_eq!(app.capture_document_for_test(), starting);
    assert_eq!(app.orbit, starting_orbit, "Undo restores the starting view");

    menu_action(&ctx, &mut app, "Edit", "Redo");
    let _ = settle(&ctx, &mut app);
    assert_eq!(
        app.capture_document_for_test(),
        after_reset,
        "Redo restores the observed post-reset state"
    );
    assert_eq!(app.orbit, starting_orbit);
}
