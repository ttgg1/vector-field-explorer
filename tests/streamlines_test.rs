//! Streamline tracing coverage: RK4 integration, jittered seed grids, the
//! camera-ray and mode-aware click seeds, and click bursts.
//!
//! Moved out of `src/streamlines.rs`'s inline module (ticket 13). Every test
//! body is unchanged; only the imports moved from `super::*` / `crate::` to
//! `vector_field_explorer::`.

use crate::support;
use eframe::egui;
use glam::{UVec3, Vec2, Vec3};
use vector_field_explorer::VfApp;
use vector_field_explorer::camera::{OrbitCamera, ViewCamera};
use vector_field_explorer::color_mapping::{ColorQuantity, ColorSample, ColorStats};
use vector_field_explorer::domain::Domain;
use vector_field_explorer::field::FieldExpr;
use vector_field_explorer::flow::{Flow, PlaneFlow};
use vector_field_explorer::plane::{PlaneAxis, PlaneFrame, PlaneView};
use vector_field_explorer::streamlines::{
    CLICK_BURST_REACH, CLICK_BURST_SEEDS, StreamlineOpts, burst_seeds, click_seed, ray_seed,
    seed_grid, trace, trace_at,
};
use vector_field_explorer::viewmodel::State;

fn app_output(
    ctx: &egui::Context,
    app: &mut VfApp,
    size: egui::Vec2,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut native = eframe::Frame::_new_kittest();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ui| eframe::App::ui(app, ui, &mut native),
    );
    output.textures_delta.clear();
    output
}

fn click_app_checkbox(ctx: &egui::Context, app: &mut VfApp, label: &str) {
    let size = egui::vec2(1280.0, 1000.0);
    let mut output = app_output(ctx, app, size, Vec::new());
    let mut bounds = checkbox_bounds(&output, label)
        .unwrap_or_else(|| panic!("checkbox {label:?} is visible in the Controls panel"));
    for _ in 0..12 {
        if bounds.min.y >= 120.0 && bounds.max.y <= size.y - 120.0 {
            break;
        }
        let scroll = egui::pos2(100.0, size.y - 100.0);
        output = app_output(
            ctx,
            app,
            size,
            vec![
                egui::Event::PointerMoved(scroll),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        bounds = checkbox_bounds(&output, label)
            .unwrap_or_else(|| panic!("checkbox {label:?} remains in the Controls panel"));
    }
    let position = bounds.center();
    for pressed in [true, false] {
        let _ = app_output(
            ctx,
            app,
            size,
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
    }
}

fn checkbox_bounds(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    output
        .platform_output
        .accesskit_update
        .as_ref()?
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.role() == egui::Role::CheckBox && node.label() == Some(label))
                .then(|| node.bounds())
                .flatten()
                .map(|bounds| {
                    egui::Rect::from_min_max(
                        egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                        egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                    )
                })
        })
}

fn app_idle(ctx: &egui::Context, app: &mut VfApp, frames: usize) -> egui::FullOutput {
    let size = egui::vec2(1280.0, 1000.0);
    let mut output = egui::FullOutput::default();
    for _ in 0..frames {
        output = app_output(ctx, app, size, Vec::new());
    }
    output
}

fn painted_texts(output: &egui::FullOutput) -> Vec<String> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) => Some(shape.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

/// Inclusive axis-aligned containment (Domain has no `contains` method).
fn inside(d: &Domain, p: Vec3) -> bool {
    p.x >= d.min.x
        && p.x <= d.max.x
        && p.y >= d.min.y
        && p.y <= d.max.y
        && p.z >= d.min.z
        && p.z <= d.max.z
}

#[test]
fn automatic_seed_geometry_is_byte_identical_with_an_empty_layout() {
    let mut state = State::new(false);
    state.set_density(6);
    state.set_streamlines(true);
    let baseline = format!("{:?}", state.streamlines_snapshot(&[]));
    assert!(!baseline.is_empty(), "the automatic grid paints lines");

    state
        .commit_seed_layout(vector_field_explorer::seed_layout::SeedLayout::default())
        .expect("an empty layout is a validated no-op");
    assert_eq!(
        format!("{:?}", state.streamlines_snapshot(&[])),
        baseline,
        "an empty layout leaves the automatic grid byte-identical"
    );

    state.reset_seed_layout();
    assert_eq!(
        format!("{:?}", state.streamlines_snapshot(&[])),
        baseline,
        "clearing an empty layout leaves the automatic grid byte-identical"
    );
}

#[test]
fn sources_magnetic_wire_streamlines_follow_the_selected_wire_and_current_sign() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let mut state = State::new(true);
    state.set_formula("0, 0, -1".into());
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Magnetic;
    scene.softening = 1.0;
    let mut wire = SourceKindTag::StraightWire.default_source();
    wire.kind = SourceKind::StraightWire { current: 1.0 };
    scene.add(wire).unwrap();
    state.set_source_scene(scene.clone());
    state.set_streamlines(true);
    let seed = Vec3::new(1.0, 0.0, 0.0);
    state.apply_generated_seeds(&[seed]).unwrap();

    let field = state.scene_flow().eval(seed, 17.0).unwrap();
    assert!((field - Vec3::Y).length() < 1e-6);
    let snapshot = state.snapshot();
    let line = snapshot
        .lines
        .iter()
        .find(|line| Vec3::from_slice(&line.a) == seed)
        .expect("the explicit wire seed produces a line");
    let tangent = Vec3::from_slice(&line.b) - Vec3::from_slice(&line.a);
    assert!(tangent.normalize().dot(Vec3::Y) > 0.999);

    scene.entries[0].source.kind = SourceKind::StraightWire { current: -1.0 };
    state.set_source_scene(scene.clone());
    let reversed = state.scene_flow().eval(seed, 99.0).unwrap();
    assert!((reversed + Vec3::Y).length() < 1e-6);
    let snapshot = state.snapshot();
    let line = snapshot
        .lines
        .iter()
        .find(|line| Vec3::from_slice(&line.a) == seed)
        .expect("reversing current keeps the explicit seed line");
    let tangent = Vec3::from_slice(&line.b) - Vec3::from_slice(&line.a);
    assert!(tangent.normalize().dot(-Vec3::Y) > 0.999);

    scene.display = SourceDisplay::Both;
    state.set_source_scene(scene.clone());
    assert!(state.scene_flow().eval(seed, 0.0).is_none());
}

#[test]
fn sources_finite_line_electric_streamlines_follow_committed_sources() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let mut state = State::new(true);
    state.set_formula("0, 0, -1".into());
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    let mut line = SourceKindTag::FiniteLineCharge.default_source();
    line.kind = SourceKind::FiniteLineCharge {
        charge: 1.0,
        length: 2.0,
    };
    scene.add(line).unwrap();
    state.set_source_scene(scene.clone());
    state.set_streamlines(true);
    let seed = Vec3::new(1.0, 0.0, 0.0);
    state.apply_generated_seeds(&[seed]).unwrap();

    let flow = state.scene_flow();
    let value = flow
        .eval(seed, 17.0)
        .expect("finite-line Electric flow is available");
    assert!(
        value.x > 0.0,
        "the field points away from a positive line: {value:?}"
    );
    assert!(value.y.abs() < 1e-6 && value.z.abs() < 1e-6);
    assert_eq!(
        flow.eval(seed, -9.0),
        Some(value),
        "the source field is static"
    );

    let snapshot = state.snapshot();
    let segment = snapshot
        .lines
        .iter()
        .find(|line| Vec3::from_slice(&line.a) == seed || Vec3::from_slice(&line.b) == seed)
        .expect("the explicit finite-line seed produces a visible path");
    let tangent = if Vec3::from_slice(&segment.a) == seed {
        Vec3::from_slice(&segment.b) - seed
    } else {
        seed - Vec3::from_slice(&segment.a)
    };
    assert!(tangent.normalize().dot(value.normalize()) > 0.999);
}

#[test]
fn finite_line_flow_matches_the_public_sources_evaluator_off_axis() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;
    use vector_field_explorer::sources::{
        EvalOptions, Evaluator, FamilyResult, SourceSet, WorkLimits,
    };

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 0.4;
    let mut line = SourceKindTag::FiniteLineCharge.default_source();
    line.center = glam::DVec3::new(0.2, -0.3, 0.1);
    line.axis = glam::DVec3::new(0.0, 0.0, 1.0);
    line.kind = SourceKind::FiniteLineCharge {
        charge: 1.7,
        length: 1.6,
    };
    scene.add(line).unwrap();
    state.set_source_scene(scene.clone());

    let point = Vec3::new(1.1, 0.4, 0.7);
    let actual = state.scene_flow().eval(point, 19.0).unwrap();
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let options = EvalOptions {
        softening: scene.softening,
        limits,
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    let expected = match evaluator.evaluate(point.as_dvec3(), &|| false).electric {
        FamilyResult::TargetMet(estimate) => estimate.value.as_vec3(),
        other => panic!("expected a target-met evaluator result, got {other:?}"),
    };
    assert!((actual - expected).length() < 1e-6);
    assert_eq!(state.scene_flow().eval(point, -23.0), Some(actual));
}

#[test]
fn mixed_sphere_sources_remain_unavailable_in_normal_app_ui() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.sources_expanded = true;
    app.layout.controls_expanded = true;
    app.state.set_mode(true);
    app.state.set_field_mode(FieldMode::Sources);
    app.state.set_formula("0, 0, -1".into());
    let mut scene = app.state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    let mut sphere = SourceKindTag::SolidSphere.default_source();
    sphere.kind = SourceKind::SolidSphere {
        charge: 1.0,
        radius: 1.0,
    };
    scene.add(sphere).unwrap();
    scene
        .add(SourceKindTag::PointCharge.default_source())
        .unwrap();
    app.state.set_source_scene(scene.clone());
    app.state
        .apply_generated_seeds(&[Vec3::X])
        .expect("a sphere streamline seed is valid");
    // Keep the feature enabled as if the user switched to this source scene
    // after turning tracing on. The app must either trace it or show its exact
    // Sources-panel refusal; today it refuses the sphere and paints no path.
    app.state.set_streamlines(true);
    let output = app_idle(&ctx, &mut app, 3);
    let labels = painted_texts(&output).join("\n");
    assert!(
        labels.contains("Streamlines unavailable"),
        "normal Sources panel reports mixed-source unavailability: {labels}"
    );
    assert_eq!(app.state.field_mode, FieldMode::Sources);
    assert_eq!(
        app.state.sources, scene,
        "the committed sphere source is preserved"
    );
    assert_eq!(app.state.formula, "0, 0, -1", "Formula remains dormant");
    assert!(
        app.state.snapshot().lines.is_empty(),
        "mixed source families remain unavailable in the normal app"
    );
}

#[test]
fn magnetic_solenoid_streamlines_can_be_enabled_from_normal_controls_ui() {
    use vector_field_explorer::source_scene::FieldMode;

    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.sources_expanded = true;
    app.layout.controls_expanded = true;
    app.state.set_mode(true);
    app.state.set_field_mode(FieldMode::Sources);
    app.state.set_formula("0, 0, -1".into());
    let scene = magnetic_solenoid_scene();
    app.state.set_source_scene(scene.clone());
    app.state
        .apply_generated_seeds(&[Vec3::new(1.0, 0.0, 0.4)])
        .expect("a solenoid streamline seed is valid");
    let seeds = app.state.seed_layout().clone();

    let before = app_idle(&ctx, &mut app, 3);
    let checkbox_disabled = before
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                    .then(|| node.is_disabled())
            })
        })
        .expect("normal Controls panel exposes Streamlines");
    assert!(
        !checkbox_disabled,
        "valid homogeneous solenoids enable the normal Controls checkbox"
    );
    click_app_checkbox(&ctx, &mut app, "Streamlines");
    let after = app_idle(&ctx, &mut app, 3);
    assert!(app.state.streamlines);
    assert_eq!(app.state.sources, scene);
    assert_eq!(app.state.seed_layout(), &seeds);
    assert_eq!(app.state.formula, "0, 0, -1");
    assert!(!app.state.snapshot().lines.is_empty());
    assert!(
        painted_texts(&after)
            .iter()
            .any(|text| text.contains("continuous winding"))
    );
}

fn magnetic_solenoid_scene() -> vector_field_explorer::source_scene::SourceScene {
    use vector_field_explorer::source_scene::{SourceDisplay, SourceKindTag, SourceScene};

    let mut scene = SourceScene {
        display: SourceDisplay::Magnetic,
        softening: 1.0,
        ..SourceScene::default()
    };
    scene.add(SourceKindTag::Solenoid.default_source()).unwrap();
    scene
}

#[test]
fn magnetic_solenoid_flow_matches_public_evaluator_in_world_and_active_plane() {
    use vector_field_explorer::source_scene::FieldMode;
    use vector_field_explorer::sources::{
        EvalOptions, Evaluator, FamilyResult, SourceKind, SourceSet, WorkLimits,
    };

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = magnetic_solenoid_scene();
    scene.entries[0].source.center = glam::DVec3::new(0.25, -0.5, 0.125);
    scene.entries[0].source.axis = glam::DVec3::Y;
    let center = scene.entries[0].source.center.as_vec3();
    let enabled: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits::default();
    let set = SourceSet::new(&enabled, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            ..EvalOptions::default()
        },
        &|| false,
    )
    .unwrap();
    let mut magnetic = |point: Vec3| {
        let result = evaluator.evaluate(point.as_dvec3(), &|| false).magnetic;
        let FamilyResult::TargetMet(estimate) = result else {
            panic!("expected target-met magnetic field at {point:?}: {result:?}");
        };
        estimate.value.as_vec3()
    };
    state.set_source_scene(scene.clone());

    let axial_seed = center + 0.5 * Vec3::Y;
    let axial = magnetic(axial_seed);
    let opts = StreamlineOpts {
        max_len: 4,
        step_scale: 0.005,
        both_directions: false,
    };
    let tangent = |state: &State, seed| {
        let line = trace_at(&state.scene_flow(), seed, &state.scene_domain(), &opts, 0.0);
        assert!(line.len() > 1, "expected a path from {seed:?}");
        (line[1] - line[0]).normalize()
    };
    assert!(tangent(&state, axial_seed).dot(axial.normalize()) > 0.999);

    let off_axis = center + Vec3::new(0.5, 0.25, 0.375);
    let field = magnetic(off_axis);
    for time in [0.0, 17.0] {
        let actual = state.scene_flow().eval(off_axis, time).unwrap();
        assert!((actual - field).length() < 1e-6);
    }
    assert!(tangent(&state, off_axis).dot(field.normalize()) > 0.995);

    let mut reversed = scene.clone();
    let SourceKind::Solenoid {
        current,
        radius,
        length,
        turns,
    } = reversed.entries[0].source.kind
    else {
        unreachable!();
    };
    reversed.entries[0].source.kind = SourceKind::Solenoid {
        current: -current,
        radius,
        length,
        turns,
    };
    state.set_source_scene(reversed);
    assert!(tangent(&state, off_axis).dot(field.normalize()) < -0.995);

    state.set_source_scene(scene);
    state.set_plane_enabled(true);
    state.set_plane_axis(PlaneAxis::X);
    state.set_mode(false);
    let frame = state.plane_frame().unwrap();
    let plane_seed = Vec3::new(0.25, 0.375, 0.0);
    let world_field = magnetic(frame.to_world(plane_seed));
    let expected = frame.project(world_field);
    assert!(world_field.dot(frame.normal).abs() > 1e-4);
    let actual = state.scene_flow().eval(plane_seed, 0.0).unwrap();
    assert!((actual - expected).length() < 1e-6);
    assert!(tangent(&state, plane_seed).dot(expected.normalize()) > 0.995);
}

#[test]
fn magnetic_current_loop_streamlines_can_be_enabled_from_normal_controls_ui() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.sources_expanded = true;
    app.layout.controls_expanded = true;
    app.state.set_mode(true);
    app.state.set_field_mode(FieldMode::Sources);
    app.state.set_formula("0, 0, -1".into());
    let mut scene = app.state.sources.clone();
    scene.display = SourceDisplay::Magnetic;
    scene.softening = 1.0;
    let mut current_loop = SourceKindTag::CurrentLoop.default_source();
    current_loop.kind = SourceKind::CurrentLoop {
        current: 1.0,
        radius: 1.0,
    };
    scene.add(current_loop).unwrap();
    app.state.set_source_scene(scene.clone());
    app.state
        .apply_generated_seeds(&[Vec3::new(1.0, 0.0, 0.4)])
        .expect("a current loop streamline seed is valid");
    let seeds = app.state.seed_layout().clone();

    let before = app_idle(&ctx, &mut app, 3);
    let checkbox_disabled = before
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                    .then(|| node.is_disabled())
            })
        })
        .expect("normal Controls panel exposes Streamlines");
    assert!(
        !checkbox_disabled,
        "valid homogeneous current loops enable the normal Controls checkbox"
    );
    click_app_checkbox(&ctx, &mut app, "Streamlines");
    let after = app_idle(&ctx, &mut app, 3);
    assert!(app.state.streamlines, "the checkbox enables streamlines");
    assert_eq!(
        app.state.sources, scene,
        "the committed current loop source is preserved"
    );
    assert_eq!(app.state.formula, "0, 0, -1", "Formula remains dormant");
    assert_eq!(
        app.state.seed_layout(),
        &seeds,
        "explicit seeds are preserved"
    );
    assert!(
        !app.state.snapshot().lines.is_empty(),
        "the normal app traces the active current loop scene"
    );
    assert!(
        painted_texts(&after)
            .iter()
            .any(|text| text
                .contains("series for δ ≤ 1/8 and bounded adaptive quadrature otherwise")),
        "the normal Sources panel explains axial and off-axis current loop evaluation"
    );

    click_app_checkbox(&ctx, &mut app, "Streamlines");
    let disabled = app_idle(&ctx, &mut app, 3);
    assert!(!app.state.streamlines, "the checkbox disables streamlines");
    assert!(
        app.state.snapshot().lines.is_empty(),
        "disabling Streamlines hides the current loop trace"
    );
    assert_eq!(
        app.state.sources, scene,
        "the committed current loop source is preserved"
    );
    assert_eq!(app.state.formula, "0, 0, -1", "Formula remains dormant");
    assert_eq!(
        app.state.seed_layout(),
        &seeds,
        "explicit seeds are preserved"
    );
    assert!(
        painted_texts(&disabled)
            .iter()
            .any(|text| text
                .contains("series for δ ≤ 1/8 and bounded adaptive quadrature otherwise")),
        "the model explanation remains visible when tracing is off"
    );
}

fn magnetic_current_loop_scene() -> vector_field_explorer::source_scene::SourceScene {
    use vector_field_explorer::source_scene::{SourceDisplay, SourceKindTag, SourceScene};

    let mut scene = SourceScene {
        display: SourceDisplay::Magnetic,
        softening: 1.0,
        ..SourceScene::default()
    };
    scene
        .add(SourceKindTag::CurrentLoop.default_source())
        .unwrap();
    scene
}

#[test]
fn magnetic_current_loop_traces_match_world_and_projected_evaluator_tangents() {
    use vector_field_explorer::source_scene::{FieldMode, SourceEntry, SourceKindTag};
    use vector_field_explorer::sources::{
        EvalOptions, Evaluator, FamilyResult, SourceKind, SourceSet, WorkLimits,
    };

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = magnetic_current_loop_scene();
    let source = &mut scene.entries[0].source;
    source.center = glam::DVec3::new(0.25, -0.5, 0.125);
    source.axis = glam::DVec3::Y;
    let center = source.center.as_vec3();
    scene.entries.push(SourceEntry {
        source: SourceKindTag::Solenoid.default_source(),
        enabled: false,
    });
    let enabled: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits::default();
    let set = SourceSet::new(&enabled, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            ..EvalOptions::default()
        },
        &|| false,
    )
    .unwrap();
    let mut magnetic = |point: Vec3| {
        let result = evaluator.evaluate(point.as_dvec3(), &|| false).magnetic;
        let FamilyResult::TargetMet(estimate) = result else {
            panic!("expected target-met magnetic field at {point:?}: {result:?}");
        };
        estimate.value.as_vec3()
    };
    state.set_source_scene(scene.clone());
    let axial_seed = center + 0.5 * Vec3::Y;
    let axial = magnetic(axial_seed);
    let expected_axial = std::f64::consts::TAU / (1.0 + 0.25 + scene.softening.powi(2)).powf(1.5);
    assert!((f64::from(axial.y) - expected_axial).abs() < 1e-6);
    assert_eq!(axial.x, 0.0);
    assert_eq!(axial.z, 0.0);

    let opts = StreamlineOpts {
        max_len: 4,
        step_scale: 0.005,
        both_directions: false,
    };
    let tangent = |state: &State, seed| {
        let line = trace_at(&state.scene_flow(), seed, &state.scene_domain(), &opts, 0.0);
        assert!(line.len() > 1, "expected a path from {seed:?}");
        (line[1] - line[0]).normalize()
    };
    assert!(tangent(&state, axial_seed).dot(axial.normalize()) > 0.999);

    let off_axis = center + Vec3::new(0.5, 0.25, 0.375);
    let field = magnetic(off_axis);
    for time in [0.0, 17.0] {
        let actual = state.scene_flow().eval(off_axis, time).unwrap();
        assert!((actual - field).length() < 1e-6);
    }
    assert!(tangent(&state, off_axis).dot(field.normalize()) > 0.995);

    let mut reversed = scene.clone();
    reversed.entries[0].source.kind = SourceKind::CurrentLoop {
        current: -1.0,
        radius: 1.0,
    };
    state.set_source_scene(reversed);
    assert!(tangent(&state, off_axis).dot(field.normalize()) < -0.995);

    state.set_source_scene(scene);
    state.set_plane_enabled(true);
    state.set_plane_axis(PlaneAxis::X);
    state.set_mode(false);
    let frame = state.plane_frame().unwrap();
    let plane_seed = Vec3::new(0.25, 0.375, 0.0);
    let world_field = magnetic(frame.to_world(plane_seed));
    let expected = frame.project(world_field);
    assert!(world_field.dot(frame.normal).abs() > 1e-4);
    let actual = state.scene_flow().eval(plane_seed, 0.0).unwrap();
    assert!((actual - expected).length() < 1e-6);
    assert!(tangent(&state, plane_seed).dot(expected.normalize()) > 0.995);
}

#[test]
fn magnetic_current_loop_respects_accuracy_query_and_strict_snapshot_limits() {
    use vector_field_explorer::flow::CurrentLoopFlow;
    use vector_field_explorer::sources::{
        AccuracyRequest, EvalOptions, Evaluator, FamilyResult, SourceSet, WorkLimits,
    };

    let mut scene = magnetic_current_loop_scene();
    let query = Vec3::new(0.0, 0.0, 0.5);
    let strict = AccuracyRequest {
        epsilon: 1e-30,
        ..AccuracyRequest::default()
    };
    let enabled: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        ..WorkLimits::default()
    };
    let set = SourceSet::new(&enabled, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            accuracy: strict,
            limits,
        },
        &|| false,
    )
    .unwrap();
    let sample = evaluator.evaluate(query.as_dvec3(), &|| false).magnetic;
    let FamilyResult::AccuracyNotMet(estimate, _) = sample else {
        panic!("expected a complete estimate without meeting the target, got {sample:?}");
    };
    let flow = CurrentLoopFlow::with_policy_for_tests(&scene, strict, 8, 2_000_000).unwrap();
    assert_eq!(flow.eval(query, 0.0), None);
    scene.allow_inaccurate = true;
    let one_query = CurrentLoopFlow::with_policy_for_tests(&scene, strict, 1, 2_000_000).unwrap();
    assert_eq!(one_query.eval(query, 0.0), Some(estimate.value.as_vec3()));
    assert_eq!(one_query.eval(query, 0.0), None);

    let accuracy = AccuracyRequest::default();
    let short = CurrentLoopFlow::with_policy_for_tests(&scene, accuracy, 8, 2_047).unwrap();
    assert_eq!(short.eval(Vec3::ZERO, 0.0), None);
    let one_reservation =
        CurrentLoopFlow::with_policy_for_tests(&scene, accuracy, 8, 2_048).unwrap();
    assert!(one_reservation.eval(Vec3::ZERO, 0.0).is_some());
    assert_eq!(one_reservation.eval(Vec3::ZERO, 0.0), None);
    let unavailable = CurrentLoopFlow::with_policy_for_tests(&scene, accuracy, 8, 2_048).unwrap();
    assert_eq!(unavailable.eval(Vec3::splat(f32::NAN), 0.0), None);
    assert_eq!(unavailable.eval(Vec3::ZERO, 0.0), None);
}

#[test]
fn magnetic_solenoid_respects_accuracy_query_and_strict_snapshot_limits() {
    use vector_field_explorer::flow::SolenoidFlow;
    use vector_field_explorer::sources::{
        AccuracyRequest, EvalOptions, Evaluator, FamilyResult, SourceSet, WorkLimits,
    };

    let mut scene = magnetic_solenoid_scene();
    let query = Vec3::new(0.0, 0.0, 0.5);
    let strict = AccuracyRequest {
        epsilon: 1e-30,
        ..AccuracyRequest::default()
    };
    let enabled: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        ..WorkLimits::default()
    };
    let set = SourceSet::new(&enabled, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            accuracy: strict,
            limits,
        },
        &|| false,
    )
    .unwrap();
    let sample = evaluator.evaluate(query.as_dvec3(), &|| false).magnetic;
    let FamilyResult::AccuracyNotMet(estimate, _) = sample else {
        panic!("expected a complete estimate without meeting the target, got {sample:?}");
    };
    let flow = SolenoidFlow::with_policy_for_tests(&scene, strict, 8, 2_000_000).unwrap();
    assert_eq!(flow.eval(query, 0.0), None);
    scene.allow_inaccurate = true;
    let one_query = SolenoidFlow::with_policy_for_tests(&scene, strict, 1, 2_000_000).unwrap();
    assert_eq!(one_query.eval(query, 0.0), Some(estimate.value.as_vec3()));
    assert_eq!(one_query.eval(query, 0.0), None);

    let accuracy = AccuracyRequest::default();
    let short = SolenoidFlow::with_policy_for_tests(&scene, accuracy, 8, 2_047).unwrap();
    assert_eq!(short.eval(Vec3::ZERO, 0.0), None);
    let one_reservation = SolenoidFlow::with_policy_for_tests(&scene, accuracy, 8, 2_048).unwrap();
    assert!(one_reservation.eval(Vec3::ZERO, 0.0).is_some());
    assert_eq!(one_reservation.eval(Vec3::ZERO, 0.0), None);
    let unavailable = SolenoidFlow::with_policy_for_tests(&scene, accuracy, 8, 2_048).unwrap();
    assert_eq!(unavailable.eval(Vec3::splat(f32::NAN), 0.0), None);
    assert_eq!(unavailable.eval(Vec3::ZERO, 0.0), None);
}

#[test]
fn charged_disc_streamlines_can_be_enabled_from_normal_controls_ui() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.sources_expanded = true;
    app.layout.controls_expanded = true;
    app.state.set_mode(true);
    app.state.set_field_mode(FieldMode::Sources);
    app.state.set_formula("0, 0, -1".into());
    let mut scene = app.state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    let mut disc = SourceKindTag::ChargedDisc.default_source();
    disc.kind = SourceKind::ChargedDisc {
        charge: 1.0,
        radius: 1.0,
    };
    scene.add(disc).unwrap();
    app.state.set_source_scene(scene.clone());
    app.state
        .apply_generated_seeds(&[Vec3::new(1.0, 0.0, 0.4)])
        .expect("a disc streamline seed is valid");
    let seeds = app.state.seed_layout().clone();

    let before = app_idle(&ctx, &mut app, 3);
    let checkbox_disabled = before
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                    .then(|| node.is_disabled())
            })
        })
        .expect("normal Controls panel exposes Streamlines");
    assert!(
        !checkbox_disabled,
        "valid homogeneous charged discs enable the normal Controls checkbox"
    );
    click_app_checkbox(&ctx, &mut app, "Streamlines");
    let after = app_idle(&ctx, &mut app, 3);
    assert!(app.state.streamlines, "the checkbox enables streamlines");
    assert_eq!(
        app.state.sources, scene,
        "the committed disc source is preserved"
    );
    assert_eq!(app.state.formula, "0, 0, -1", "Formula remains dormant");
    assert_eq!(
        app.state.seed_layout(),
        &seeds,
        "explicit seeds are preserved"
    );
    assert!(
        !app.state.snapshot().lines.is_empty(),
        "the normal app traces the active disc scene"
    );
    assert!(
        painted_texts(&after)
            .iter()
            .any(|text| text.contains("exact axial field and adaptive off-axis evaluation")),
        "the normal Sources panel explains axial and off-axis disc evaluation"
    );

    click_app_checkbox(&ctx, &mut app, "Streamlines");
    let disabled = app_idle(&ctx, &mut app, 3);
    assert!(!app.state.streamlines, "the checkbox disables streamlines");
    assert!(
        app.state.snapshot().lines.is_empty(),
        "disabling Streamlines hides the disc trace"
    );
    assert_eq!(
        app.state.sources, scene,
        "the committed disc source is preserved"
    );
    assert_eq!(app.state.formula, "0, 0, -1", "Formula remains dormant");
    assert_eq!(
        app.state.seed_layout(),
        &seeds,
        "explicit seeds are preserved"
    );
    assert!(
        painted_texts(&disabled)
            .iter()
            .any(|text| text.contains("exact axial field and adaptive off-axis evaluation")),
        "the model explanation remains visible when tracing is off"
    );
}

#[test]
fn charged_disc_flow_matches_public_evaluator_preserves_formula_and_projects_plane_paths() {
    use vector_field_explorer::source_scene::{
        FieldMode, SourceDisplay, SourceKindTag, SourceScene,
    };
    use vector_field_explorer::sources::SourceKind;
    use vector_field_explorer::sources::{
        EvalOptions, Evaluator, FamilyResult, SourceSet, WorkLimits,
    };

    let mut state = State::new(true);
    state.set_mode(true);
    state.set_formula("0, 0, -1".into());
    state.set_field_mode(FieldMode::Sources);
    let formula = state.formula.clone();
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 0.4;
    for (center, charge, radius) in [
        (glam::DVec3::new(0.2, -0.3, 0.1), 1.7, 0.8),
        (glam::DVec3::new(-0.4, 0.5, 0.2), -0.6, 1.1),
    ] {
        let mut disc = SourceKindTag::ChargedDisc.default_source();
        disc.center = center;
        disc.kind = SourceKind::ChargedDisc { charge, radius };
        scene.add(disc).unwrap();
    }
    let mut disabled_point = SourceKindTag::PointCharge.default_source();
    disabled_point.kind = SourceKind::PointCharge { charge: 50.0 };
    scene
        .entries
        .push(vector_field_explorer::source_scene::SourceEntry {
            source: disabled_point,
            enabled: false,
        });
    assert!(state.set_source_scene(scene.clone()));
    state.set_streamlines(true);

    let point = Vec3::new(0.7, 0.1, 0.9);
    let actual = state
        .scene_flow()
        .eval(point, 19.0)
        .unwrap_or_else(|| panic!("disc scene flow unavailable at point {point:?}"));
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            limits,
            ..EvalOptions::default()
        },
        &|| false,
    )
    .unwrap();
    let expected = match evaluator.evaluate(point.as_dvec3(), &|| false).electric {
        FamilyResult::TargetMet(estimate) => estimate.value.as_vec3(),
        other => panic!("expected a target-met evaluator result, got {other:?}"),
    };
    assert!((actual - expected).length() < 1e-6);
    assert_eq!(state.scene_flow().eval(point, -23.0), Some(actual));
    assert_eq!(
        state.formula, formula,
        "Sources ignores dormant Formula text"
    );

    let mut axial_scene = SourceScene {
        display: SourceDisplay::Electric,
        softening: 0.4,
        ..SourceScene::default()
    };
    let mut axial_disc = SourceKindTag::ChargedDisc.default_source();
    axial_disc.center = glam::DVec3::new(-0.2, 0.4, 0.1);
    axial_disc.kind = SourceKind::ChargedDisc {
        charge: 2.2,
        radius: 0.8,
    };
    axial_scene.add(axial_disc).unwrap();
    let mut axial_state = State::new(true);
    axial_state.set_field_mode(FieldMode::Sources);
    axial_state.set_source_scene(axial_scene);
    let axial_point = Vec3::new(-0.2, 0.4, 0.8);
    let axial = axial_state
        .scene_flow()
        .eval(axial_point, 19.0)
        .expect("the exact axial disc field is available");
    let axial_distance = 0.7_f64;
    let softening = 0.4_f64;
    let radius = 0.8_f64;
    let b = (axial_distance.powi(2) + softening.powi(2)).sqrt();
    let d = (radius.powi(2) + axial_distance.powi(2) + softening.powi(2)).sqrt();
    let expected_axial = 2.0 * 2.2 * axial_distance / (b * d * (d + b));
    assert!((f64::from(axial.z) - expected_axial).abs() < 1e-6);
    assert!(axial.x.abs() < 1e-7 && axial.y.abs() < 1e-7);

    let mut reversed_scene = scene.clone();
    for entry in &mut reversed_scene.entries[..2] {
        if let SourceKind::ChargedDisc { charge, radius } = entry.source.kind {
            entry.source.kind = SourceKind::ChargedDisc {
                charge: -charge,
                radius,
            };
        }
    }
    assert!(state.set_source_scene(reversed_scene));
    let reversed = state.scene_flow().eval(point, 0.0).unwrap();
    assert!(reversed.normalize().dot(actual.normalize()) < -0.999);

    state.set_source_scene(scene.clone());
    let seed = point;
    state.apply_generated_seeds(&[seed]).unwrap();
    let snapshot = state.snapshot();
    let segment = snapshot
        .lines
        .iter()
        .find(|line| Vec3::from_slice(&line.a) == seed || Vec3::from_slice(&line.b) == seed)
        .expect("Sources traces the explicit charged-disc seed");
    let tangent = if Vec3::from_slice(&segment.a) == seed {
        Vec3::from_slice(&segment.b) - seed
    } else {
        seed - Vec3::from_slice(&segment.a)
    };
    assert!(tangent.normalize().dot(actual.normalize()) > 0.995);

    use vector_field_explorer::plane::PlaneAxis;
    let mut plane_state = State::new(true);
    plane_state.set_field_mode(FieldMode::Sources);
    plane_state.set_streamlines(true);
    plane_state.set_plane_enabled(true);
    plane_state.set_plane_axis(PlaneAxis::X);
    plane_state.set_mode(false);
    let frame = plane_state.plane_frame().unwrap();
    let mut plane_scene = scene;
    plane_scene.softening = 1.0;
    plane_scene.entries.truncate(1);
    plane_scene.entries[0].source.center = frame.to_world(Vec3::X).as_dvec3();
    plane_scene.entries[0].source.axis = frame.normal.as_dvec3();
    plane_scene.entries[0].source.kind = SourceKind::ChargedDisc {
        charge: 1.0,
        radius: 1.0,
    };
    plane_state.set_source_scene(plane_scene);
    let plane_seed = Vec3::ZERO;
    plane_state.apply_generated_seeds(&[plane_seed]).unwrap();
    let projected = plane_state.scene_flow().eval(plane_seed, 0.0).unwrap();
    assert!(projected.normalize().dot(-Vec3::X) > 0.999);
    let path = plane_state.snapshot();
    let segment = path
        .lines
        .iter()
        .find(|line| {
            Vec3::from_slice(&line.a) == plane_seed || Vec3::from_slice(&line.b) == plane_seed
        })
        .expect("Sources traces the charged disc in the active plane");
    let tangent = if Vec3::from_slice(&segment.a) == plane_seed {
        Vec3::from_slice(&segment.b) - plane_seed
    } else {
        plane_seed - Vec3::from_slice(&segment.a)
    };
    assert!(tangent.normalize().dot(-Vec3::X) > 0.999);
}

#[test]
fn charged_disc_flow_respects_accuracy_availability_and_resource_limits() {
    use vector_field_explorer::flow::{ChargedDiscFlow, Flow, SceneFlow};
    use vector_field_explorer::source_scene::{
        FieldMode, SourceDisplay, SourceKindTag, SourceScene,
    };
    use vector_field_explorer::sources::{
        AccuracyRequest, EvalOptions, Evaluator, FamilyResult, SourceKind, SourceSet, WorkLimits,
    };

    let mut scene = SourceScene {
        display: SourceDisplay::Electric,
        softening: 1.0,
        ..SourceScene::default()
    };
    let mut disc = SourceKindTag::ChargedDisc.default_source();
    disc.kind = SourceKind::ChargedDisc {
        charge: 1.0,
        radius: 1.0,
    };
    scene.add(disc).unwrap();
    let query = Vec3::new(1.3, 0.2, 0.4);
    let inaccurate = AccuracyRequest {
        epsilon: 1e-30,
        ..AccuracyRequest::default()
    };
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            accuracy: inaccurate,
            limits,
        },
        &|| false,
    )
    .unwrap();
    assert!(matches!(
        evaluator.evaluate(query.as_dvec3(), &|| false).electric,
        FamilyResult::AccuracyNotMet(_, _)
    ));

    let denied = ChargedDiscFlow::with_policy_for_tests(&scene, inaccurate, 65_536, 2_000_000)
        .expect("valid charged-disc flow");
    assert_eq!(denied.eval(query, 0.0), None);

    scene.allow_inaccurate = true;
    let allowed = ChargedDiscFlow::with_policy_for_tests(&scene, inaccurate, 65_536, 2_000_000)
        .expect("valid charged-disc flow");
    assert!(allowed.eval(query, 0.0).is_some());

    let query_limited = ChargedDiscFlow::with_policy_for_tests(&scene, inaccurate, 1, 2_000_000)
        .expect("valid charged-disc flow");
    let axial_query = Vec3::new(0.0, 0.0, 1.0);
    assert!(query_limited.eval(axial_query, 0.0).is_some());
    assert_eq!(query_limited.eval(axial_query, 0.0), None);

    let work_limited =
        ChargedDiscFlow::with_policy_for_tests(&scene, AccuracyRequest::default(), 65_536, 1)
            .expect("valid charged-disc flow");
    assert!(work_limited.eval(axial_query, 0.0).is_some());
    assert_eq!(work_limited.eval(axial_query, 0.0), None);

    let unavailable = ChargedDiscFlow::with_policy_for_tests(
        &scene,
        AccuracyRequest::default(),
        65_536,
        2_000_000,
    )
    .expect("valid charged-disc flow");
    assert_eq!(unavailable.eval(Vec3::splat(f32::NAN), 0.0), None);
    assert!(unavailable.eval(axial_query, 0.0).is_some());

    let mut out_of_range = scene.clone();
    out_of_range.softening = 1e-12;
    out_of_range.entries[0].source.kind = SourceKind::ChargedDisc {
        charge: 1e100,
        radius: 1.0,
    };
    let out_of_range_flow = ChargedDiscFlow::with_policy_for_tests(
        &out_of_range,
        AccuracyRequest::default(),
        65_536,
        2_000_000,
    )
    .expect("finite validated disc parameters can prepare a bounded flow");
    assert_eq!(
        out_of_range_flow.eval(Vec3::new(1e-12, 0.0, 0.0), 0.0),
        None
    );

    let mut mixed = scene.clone();
    let mut wire = SourceKindTag::StraightWire.default_source();
    wire.kind = SourceKind::StraightWire { current: 1.0 };
    mixed.add(wire).unwrap();
    assert!(
        ChargedDiscFlow::with_policy_for_tests(
            &mixed,
            AccuracyRequest::default(),
            65_536,
            2_000_000,
        )
        .is_none()
    );

    let make_state = |scene: SourceScene| {
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Sources);
        state.set_source_scene(scene);
        state
    };
    assert!(!matches!(
        make_state(scene.clone()).scene_flow(),
        SceneFlow::Unavailable
    ));
    for (mut unsupported, display) in [
        (scene.clone(), SourceDisplay::Both),
        (scene.clone(), SourceDisplay::Magnetic),
    ] {
        unsupported.display = display;
        assert!(matches!(
            make_state(unsupported).scene_flow(),
            SceneFlow::Unavailable
        ));
    }
    let mut mixed_wire = scene.clone();
    let mut wire = SourceKindTag::StraightWire.default_source();
    wire.kind = SourceKind::StraightWire { current: 1.0 };
    mixed_wire.add(wire).unwrap();
    assert!(matches!(
        make_state(mixed_wire).scene_flow(),
        SceneFlow::Unavailable
    ));
    let mut mixed_point = scene.clone();
    mixed_point
        .add(SourceKindTag::PointCharge.default_source())
        .unwrap();
    assert!(matches!(
        make_state(mixed_point).scene_flow(),
        SceneFlow::Unavailable
    ));
    let mut invalid = scene.clone();
    invalid.softening = f64::NAN;
    assert!(matches!(
        make_state(invalid).scene_flow(),
        SceneFlow::Unavailable
    ));
    let empty = SourceScene {
        display: SourceDisplay::Electric,
        ..SourceScene::default()
    };
    assert!(matches!(
        make_state(empty).scene_flow(),
        SceneFlow::Unavailable
    ));
}

#[test]
fn solid_sphere_streamlines_can_be_enabled_from_normal_controls_ui() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.sources_expanded = true;
    app.layout.controls_expanded = true;
    app.state.set_mode(true);
    app.state.set_field_mode(FieldMode::Sources);
    app.state.set_formula("0, 0, -1".into());
    let mut scene = app.state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    let mut sphere = SourceKindTag::SolidSphere.default_source();
    sphere.kind = SourceKind::SolidSphere {
        charge: 1.0,
        radius: 1.0,
    };
    scene.add(sphere).unwrap();
    app.state.set_source_scene(scene.clone());
    app.state
        .apply_generated_seeds(&[Vec3::X])
        .expect("a sphere streamline seed is valid");

    let before = app_idle(&ctx, &mut app, 3);
    let checkbox_disabled = before
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                    .then(|| node.is_disabled())
            })
        })
        .expect("normal Controls panel exposes Streamlines");
    assert!(
        !checkbox_disabled,
        "valid homogeneous solid spheres enable the normal Controls checkbox"
    );
    click_app_checkbox(&ctx, &mut app, "Streamlines");
    let after = app_idle(&ctx, &mut app, 3);
    assert!(app.state.streamlines, "the checkbox enables streamlines");
    assert_eq!(
        app.state.sources, scene,
        "the committed sphere source is preserved"
    );
    assert_eq!(app.state.formula, "0, 0, -1", "Formula remains dormant");
    assert!(
        !app.state.snapshot().lines.is_empty(),
        "the normal app traces the active sphere scene"
    );
    assert!(
        painted_texts(&after)
            .iter()
            .any(|text| text.contains("adaptive solid-sphere evaluation")),
        "the normal Sources panel explains its bounded evaluator"
    );

    click_app_checkbox(&ctx, &mut app, "Streamlines");
    let disabled = app_idle(&ctx, &mut app, 3);
    assert!(!app.state.streamlines, "the checkbox disables streamlines");
    assert!(
        app.state.snapshot().lines.is_empty(),
        "disabling Streamlines stops drawing the sphere trace"
    );
    assert_eq!(
        app.state.sources, scene,
        "the committed sphere source is preserved"
    );
    assert_eq!(app.state.formula, "0, 0, -1", "Formula remains dormant");
    assert!(
        painted_texts(&disabled)
            .iter()
            .any(|text| text.contains("adaptive solid-sphere evaluation")),
        "the active model explanation remains visible when tracing is off"
    );
}

#[test]
fn applied_material_streamlines_are_exposed_in_normal_controls() {
    use vector_field_explorer::material::{MaterialCase, MaterialScene, MaterialView};
    use vector_field_explorer::source_scene::FieldMode;

    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.controls_expanded = true;
    app.state.set_mode(true);
    app.state.set_field_mode(FieldMode::Materials);
    for case in [
        MaterialCase::DielectricSphere,
        MaterialCase::DielectricBoundary,
        MaterialCase::PermeableSphere,
        MaterialCase::PermeableBoundary,
    ] {
        let scene = MaterialScene {
            case,
            view: MaterialView::Applied,
            ..MaterialScene::default()
        };
        app.state.set_material_scene(scene).unwrap();
        let frame = app_idle(&ctx, &mut app, 3);
        let disabled = frame
            .platform_output
            .accesskit_update
            .as_ref()
            .and_then(|update| {
                update.nodes.iter().find_map(|(_, node)| {
                    (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                        .then(|| node.is_disabled())
                })
            })
            .expect("normal Controls panel exposes Streamlines for Applied Materials");
        assert!(!disabled, "valid Applied {case:?} enables streamlines");
        let outline_only = app.state.snapshot().lines.len();
        assert!(
            outline_only > 0,
            "Applied {case:?} still paints its case outline"
        );
        let committed = app.state.material.clone();
        let formula = app.state.formula.clone();
        click_app_checkbox(&ctx, &mut app, "Streamlines");
        app_idle(&ctx, &mut app, 3);
        assert!(app.state.streamlines);
        assert_eq!(
            app.state.material, committed,
            "the material experiment is preserved"
        );
        assert_eq!(app.state.formula, formula, "dormant Formula is preserved");
        let traced = app.state.snapshot();
        assert!(
            traced.lines.len() > outline_only,
            "the normal app appends trace segments for Applied {case:?}: \
             outline {outline_only}, total {}",
            traced.lines.len()
        );
        let trace = &traced.lines[outline_only..];
        assert!(
            trace.iter().any(|line| {
                let a = Vec3::new(line.a[0], line.a[1], line.a[2]);
                let b = Vec3::new(line.b[0], line.b[1], line.b[2]);
                a.is_finite() && b.is_finite() && a != b
            }),
            "Applied {case:?} adds a finite non-degenerate trace segment"
        );
        click_app_checkbox(&ctx, &mut app, "Streamlines");
        app_idle(&ctx, &mut app, 3);
        assert!(!app.state.streamlines);
        assert_eq!(
            app.state.snapshot().lines.len(),
            outline_only,
            "disabling Streamlines returns Applied {case:?} to its outline only"
        );
    }
    for view in [MaterialView::Total, MaterialView::Response] {
        app.state
            .set_material_scene(MaterialScene {
                case: MaterialCase::PermeableBoundary,
                view,
                ..MaterialScene::default()
            })
            .unwrap();
        let frame = app_idle(&ctx, &mut app, 3);
        let disabled = frame
            .platform_output
            .accesskit_update
            .as_ref()
            .and_then(|update| {
                update.nodes.iter().find_map(|(_, node)| {
                    (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                        .then(|| node.is_disabled())
                })
            })
            .expect("Controls keeps the Streamlines checkbox visible");
        assert!(disabled, "{view:?} streamlines remain disabled");
        assert!(painted_texts(&frame).iter().any(|text| {
            text.contains("discontinuous at the material interface")
                && text.contains("fixed-step tracer")
        }));
    }
    for applied in [[1e100, 0.0, 0.0], [1e-100, 0.0, 0.0]] {
        app.state
            .set_material_scene(MaterialScene {
                case: MaterialCase::DielectricSphere,
                applied,
                view: MaterialView::Applied,
                ..MaterialScene::default()
            })
            .unwrap();
        let frame = app_idle(&ctx, &mut app, 3);
        let disabled = frame
            .platform_output
            .accesskit_update
            .as_ref()
            .and_then(|update| {
                update.nodes.iter().find_map(|(_, node)| {
                    (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                        .then(|| node.is_disabled())
                })
            })
            .expect("Controls keeps the Streamlines checkbox visible");
        assert!(
            disabled,
            "unrepresentable Applied vector {applied:?} is refused"
        );
        assert!(
            painted_texts(&frame)
                .iter()
                .any(|text| text.contains("conversion to f32"))
        );
    }
    app.state
        .set_material_scene(MaterialScene {
            case: MaterialCase::DielectricSphere,
            applied: [1e20, 1e20, 0.0],
            view: MaterialView::Applied,
            ..MaterialScene::default()
        })
        .unwrap();
    let frame = app_idle(&ctx, &mut app, 3);
    let disabled = frame
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.role() == egui::Role::CheckBox && node.label() == Some("Streamlines"))
                    .then(|| node.is_disabled())
            })
        })
        .expect("Controls keeps the Streamlines checkbox visible");
    assert!(
        !disabled,
        "componentwise finite fields remain traceable when the f32 norm overflows"
    );
    click_app_checkbox(&ctx, &mut app, "Streamlines");
    app_idle(&ctx, &mut app, 3);
    let lines = &app.state.snapshot().lines;
    assert!(
        !lines.is_empty(),
        "the accepted large vector produces a trace"
    );
    assert!(
        lines.iter().any(|line| {
            let a = Vec3::new(line.a[0], line.a[1], line.a[2]);
            let b = Vec3::new(line.b[0], line.b[1], line.b[2]);
            a.is_finite() && b.is_finite() && a != b
        }),
        "the trace has a finite extended segment"
    );
}

#[test]
fn material_applied_streamlines_use_the_committed_family_and_refuse_interface_views() {
    use vector_field_explorer::material::{MaterialCase, MaterialScene, MaterialView};
    use vector_field_explorer::source_scene::FieldMode;

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Materials);
    for (case, expected) in [
        (MaterialCase::DielectricSphere, Vec3::X),
        (MaterialCase::DielectricBoundary, Vec3::X),
        (MaterialCase::PermeableSphere, Vec3::Z),
        (MaterialCase::PermeableBoundary, Vec3::Z),
    ] {
        let scene = MaterialScene {
            case,
            applied: expected.to_array().map(f64::from),
            view: MaterialView::Applied,
            ..MaterialScene::default()
        };
        state.set_material_scene(scene.clone()).unwrap();
        assert_eq!(
            state.scene_flow().eval(Vec3::new(0.2, 0.3, 0.4), 12.0),
            Some(expected)
        );
        let mut refused = scene.clone();
        refused.view = MaterialView::Total;
        state.set_material_scene(refused).unwrap();
        assert!(matches!(
            state.scene_flow(),
            vector_field_explorer::flow::SceneFlow::Unavailable
        ));
        let mut refused = scene;
        refused.view = MaterialView::Response;
        state.set_material_scene(refused).unwrap();
        assert!(matches!(
            state.scene_flow(),
            vector_field_explorer::flow::SceneFlow::Unavailable
        ));
    }
}

#[test]
fn material_applied_streamlines_project_onto_plane_and_stop_for_normal_field() {
    use vector_field_explorer::material::{MaterialCase, MaterialScene, MaterialView};
    use vector_field_explorer::source_scene::FieldMode;

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Materials);
    state.set_plane_enabled(true);
    state.set_plane_axis(PlaneAxis::X);
    state.set_mode(false);
    let scene = MaterialScene {
        case: MaterialCase::DielectricBoundary,
        applied: [1.0, 2.0, 3.0],
        view: MaterialView::Applied,
        ..MaterialScene::default()
    };
    state.set_material_scene(scene.clone()).unwrap();
    let frame = state.plane_frame().unwrap();
    let seed = Vec3::new(0.25, 0.375, 0.0);
    assert_eq!(
        state.scene_flow().eval(seed, 17.0),
        Some(frame.project(Vec3::new(1.0, 2.0, 3.0)))
    );

    // The normal snapshot route appends the plane-projected Applied trace after
    // the case outline; the streamlines toggle is the only thing that changes.
    state.refresh_material_sampling();
    assert!(!state.streamlines, "the fixture starts with tracing off");
    let outline_only = state.snapshot().lines.len();
    assert!(outline_only > 0, "the plane slice still paints its outline");
    state.set_streamlines(true);
    let traced = state.snapshot();
    assert!(
        traced.lines.len() > outline_only,
        "enabling Streamlines appends plane trace segments: outline {outline_only}, total {}",
        traced.lines.len()
    );
    let projected = frame.project(Vec3::new(1.0, 2.0, 3.0)).normalize();
    assert!(
        traced.lines[outline_only..].iter().any(|line| {
            let a = Vec3::new(line.a[0], line.a[1], line.a[2]);
            let b = Vec3::new(line.b[0], line.b[1], line.b[2]);
            let direction = (b - a).normalize();
            a.is_finite()
                && b.is_finite()
                && a != b
                && direction.is_finite()
                && direction.dot(projected).abs() > 0.99
        }),
        "the plane trace follows the projected Applied flow"
    );

    let normal_scene = MaterialScene {
        applied: frame.normal.to_array().map(f64::from),
        ..scene
    };
    state.set_material_scene(normal_scene).unwrap();
    assert_eq!(state.scene_flow().eval(seed, 0.0), Some(Vec3::ZERO));
    let line = trace_at(
        &state.scene_flow(),
        seed,
        &state.scene_domain(),
        &StreamlineOpts {
            max_len: 16,
            step_scale: 0.01,
            both_directions: true,
        },
        0.0,
    );
    assert!(
        line.len() <= 1,
        "normal-only applied field has no extended trace"
    );
}

#[test]
fn solid_sphere_flow_matches_public_evaluator_and_ignores_dormant_formula() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;
    use vector_field_explorer::sources::{
        EvalOptions, Evaluator, FamilyResult, SourceSet, WorkLimits,
    };

    let mut state = State::new(true);
    state.set_mode(true);
    state.set_formula("0, 0, -1".into());
    state.set_field_mode(FieldMode::Sources);
    let formula = state.formula.clone();
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 0.4;
    for (center, charge, radius) in [
        (glam::DVec3::new(0.2, -0.3, 0.1), 1.7, 0.8),
        (glam::DVec3::new(-0.4, 0.5, 0.2), -0.6, 1.1),
    ] {
        let mut sphere = SourceKindTag::SolidSphere.default_source();
        sphere.center = center;
        sphere.kind = SourceKind::SolidSphere { charge, radius };
        scene.add(sphere).unwrap();
    }
    let mut disabled_point = SourceKindTag::PointCharge.default_source();
    disabled_point.kind = SourceKind::PointCharge { charge: 50.0 };
    scene
        .entries
        .push(vector_field_explorer::source_scene::SourceEntry {
            source: disabled_point,
            enabled: false,
        });
    assert!(state.set_source_scene(scene.clone()));
    state.set_streamlines(true);

    let point = Vec3::new(0.7, 0.1, 0.9);
    let actual = state
        .scene_flow()
        .eval(point, 19.0)
        .unwrap_or_else(|| panic!("sphere scene flow unavailable at point {point:?}"));
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let options = EvalOptions {
        softening: scene.softening,
        limits,
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    let expected = match evaluator.evaluate(point.as_dvec3(), &|| false).electric {
        FamilyResult::TargetMet(estimate) => estimate.value.as_vec3(),
        other => panic!("expected a target-met evaluator result, got {other:?}"),
    };
    assert!((actual - expected).length() < 1e-6);
    assert_eq!(state.scene_flow().eval(point, -23.0), Some(actual));
    assert_eq!(state.formula, formula);

    let mut reversed_scene = scene.clone();
    for entry in &mut reversed_scene.entries[..2] {
        if let SourceKind::SolidSphere { charge, radius } = entry.source.kind {
            entry.source.kind = SourceKind::SolidSphere {
                charge: -charge,
                radius,
            };
        }
    }
    assert!(state.set_source_scene(reversed_scene));
    let reversed = state.scene_flow().eval(point, 0.0).unwrap();
    assert!(reversed.normalize().dot(actual.normalize()) < -0.999);

    use vector_field_explorer::plane::PlaneAxis;
    let mut plane_state = State::new(true);
    plane_state.set_field_mode(FieldMode::Sources);
    plane_state.set_streamlines(true);
    plane_state.set_plane_enabled(true);
    plane_state.set_plane_axis(PlaneAxis::X);
    plane_state.set_mode(false);
    let frame = plane_state.plane_frame().unwrap();
    let mut plane_scene = scene;
    plane_scene.softening = 1.0;
    plane_scene.entries.truncate(1);
    plane_scene.entries[0].source.center = frame.to_world(Vec3::X).as_dvec3();
    plane_scene.entries[0].source.kind = SourceKind::SolidSphere {
        charge: 1.0,
        radius: 1.0,
    };
    plane_state.set_source_scene(plane_scene);
    let seed = Vec3::ZERO;
    plane_state.apply_generated_seeds(&[seed]).unwrap();
    let projected = plane_state.scene_flow().eval(seed, 0.0).unwrap();
    assert!(projected.normalize().dot(-Vec3::X) > 0.999);
    let path = plane_state.snapshot();
    let segment = path
        .lines
        .iter()
        .find(|line| Vec3::from_slice(&line.a) == seed || Vec3::from_slice(&line.b) == seed)
        .expect("the Sources panel traces the sphere in the active plane");
    let tangent = if Vec3::from_slice(&segment.a) == seed {
        Vec3::from_slice(&segment.b) - seed
    } else {
        seed - Vec3::from_slice(&segment.a)
    };
    assert!(tangent.normalize().dot(-Vec3::X) > 0.999);
}

#[test]
fn solid_sphere_flow_respects_accuracy_availability_and_resource_limits() {
    use vector_field_explorer::flow::SolidSphereFlow;
    use vector_field_explorer::source_scene::{SourceDisplay, SourceKindTag, SourceScene};
    use vector_field_explorer::sources::{
        AccuracyRequest, EvalOptions, Evaluator, FamilyResult, SourceKind, SourceSet, WorkLimits,
    };

    let mut scene = SourceScene {
        display: SourceDisplay::Electric,
        softening: 1.0,
        ..SourceScene::default()
    };
    let mut sphere = SourceKindTag::SolidSphere.default_source();
    sphere.kind = SourceKind::SolidSphere {
        charge: 1.0,
        radius: 1.0,
    };
    scene.add(sphere).unwrap();
    let query = Vec3::new(1.3, 0.2, 0.4);
    let inaccurate = AccuracyRequest {
        epsilon: 1e-30,
        ..AccuracyRequest::default()
    };
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            accuracy: inaccurate,
            limits,
        },
        &|| false,
    )
    .unwrap();
    assert!(matches!(
        evaluator.evaluate(query.as_dvec3(), &|| false).electric,
        FamilyResult::AccuracyNotMet(_, _)
    ));

    let denied = SolidSphereFlow::with_policy_for_tests(&scene, inaccurate, 65_536, 2_000_000)
        .expect("valid solid-sphere flow");
    assert_eq!(denied.eval(query, 0.0), None);

    scene.allow_inaccurate = true;
    let allowed = SolidSphereFlow::with_policy_for_tests(&scene, inaccurate, 65_536, 2_000_000)
        .expect("valid solid-sphere flow");
    assert!(allowed.eval(query, 0.0).is_some());

    let query_limited = SolidSphereFlow::with_policy_for_tests(&scene, inaccurate, 1, 2_000_000)
        .expect("valid solid-sphere flow");
    assert!(query_limited.eval(Vec3::new(0.0, 0.0, 1.0), 0.0).is_some());
    assert_eq!(query_limited.eval(Vec3::new(0.0, 0.0, 1.0), 0.0), None);

    let work_limited =
        SolidSphereFlow::with_policy_for_tests(&scene, AccuracyRequest::default(), 65_536, 1)
            .expect("valid solid-sphere flow");
    assert!(work_limited.eval(Vec3::new(0.0, 0.0, 1.0), 0.0).is_some());
    assert_eq!(work_limited.eval(Vec3::new(0.0, 0.0, 1.0), 0.0), None);

    let unavailable = SolidSphereFlow::with_policy_for_tests(
        &scene,
        AccuracyRequest::default(),
        65_536,
        2_000_000,
    )
    .expect("valid solid-sphere flow");
    assert_eq!(unavailable.eval(Vec3::splat(f32::NAN), 0.0), None);
    assert!(unavailable.eval(Vec3::new(0.0, 0.0, 1.0), 0.0).is_some());

    let mut out_of_range = scene.clone();
    out_of_range.softening = 1e-12;
    out_of_range.entries[0].source.kind = SourceKind::SolidSphere {
        charge: 1e100,
        radius: 1e-12,
    };
    let out_of_range_flow = SolidSphereFlow::with_policy_for_tests(
        &out_of_range,
        AccuracyRequest::default(),
        65_536,
        2_000_000,
    )
    .expect("finite validated sphere parameters can prepare a bounded flow");
    assert_eq!(
        out_of_range_flow.eval(Vec3::new(1e-12, 0.0, 0.0), 0.0),
        None
    );

    let mut mixed = scene.clone();
    mixed
        .add(SourceKindTag::PointCharge.default_source())
        .unwrap();
    assert!(
        SolidSphereFlow::with_policy_for_tests(
            &mixed,
            AccuracyRequest::default(),
            65_536,
            2_000_000,
        )
        .is_none()
    );
}

#[test]
fn charged_ring_flow_matches_public_evaluator_and_ignores_dormant_formula() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;
    use vector_field_explorer::sources::{
        EvalOptions, Evaluator, FamilyResult, SourceSet, WorkLimits,
    };

    let mut state = State::new(true);
    state.set_mode(true);
    state.set_formula("0, 0, -1".into());
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 0.4;
    let mut ring = SourceKindTag::ChargedRing.default_source();
    ring.center = glam::DVec3::new(0.2, -0.3, 0.1);
    ring.axis = glam::DVec3::new(0.0, 0.0, 1.0);
    ring.kind = SourceKind::ChargedRing {
        charge: 1.7,
        radius: 1.2,
    };
    scene.add(ring).unwrap();
    state.set_source_scene(scene.clone());
    state.set_streamlines(true);
    let point = Vec3::new(0.2, -0.3, 0.8);
    let actual = state
        .scene_flow()
        .eval(point, 19.0)
        .unwrap_or_else(|| panic!("ring scene flow unavailable at point {point:?}"));
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let options = EvalOptions {
        softening: scene.softening,
        limits,
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    let expected = match evaluator.evaluate(point.as_dvec3(), &|| false).electric {
        FamilyResult::TargetMet(estimate) => estimate.value.as_vec3(),
        other => panic!("expected a target-met evaluator result, got {other:?}"),
    };
    assert!((actual - expected).length() < 1e-6);
    assert_eq!(state.scene_flow().eval(point, -23.0), Some(actual));

    let mut reversed_scene = scene.clone();
    reversed_scene.entries[0].source.kind = SourceKind::ChargedRing {
        charge: -1.7,
        radius: 1.2,
    };
    state.set_source_scene(reversed_scene);
    let reversed = state.scene_flow().eval(point, 19.0).unwrap();
    assert!(reversed.normalize().dot(actual.normalize()) < -0.999);
    state.set_source_scene(scene.clone());

    let seed = point;
    state.apply_generated_seeds(&[seed]).unwrap();
    let snapshot = state.snapshot();
    let segment = snapshot
        .lines
        .iter()
        .find(|line| Vec3::from_slice(&line.a) == seed || Vec3::from_slice(&line.b) == seed)
        .expect("Sources panel composition traces the explicit ring seed");
    let tangent = if Vec3::from_slice(&segment.a) == seed {
        Vec3::from_slice(&segment.b) - seed
    } else {
        seed - Vec3::from_slice(&segment.a)
    };
    assert!(tangent.normalize().dot(Vec3::Z) > 0.999);

    use vector_field_explorer::plane::PlaneAxis;
    let mut plane_state = State::new(true);
    plane_state.set_field_mode(FieldMode::Sources);
    plane_state.set_streamlines(true);
    plane_state.set_plane_enabled(true);
    plane_state.set_plane_axis(PlaneAxis::X);
    plane_state.set_mode(false);
    let frame = plane_state.plane_frame().unwrap();
    let mut plane_scene = scene;
    plane_scene.softening = 1.0;
    plane_scene.entries[0].source.kind = SourceKind::ChargedRing {
        charge: 1.0,
        radius: 1.0,
    };
    plane_scene.entries[0].source.center = frame.to_world(Vec3::X).as_dvec3();
    plane_scene.entries[0].source.axis = frame.normal.as_dvec3();
    plane_state.set_source_scene(plane_scene);
    let plane_seed = Vec3::ZERO;
    plane_state.apply_generated_seeds(&[plane_seed]).unwrap();
    let projected = plane_state.scene_flow().eval(plane_seed, 0.0).unwrap();
    assert!(projected.normalize().dot(-Vec3::X) > 0.999);
    let projected_path = plane_state.snapshot();
    let segment = projected_path
        .lines
        .iter()
        .find(|line| {
            Vec3::from_slice(&line.a) == plane_seed || Vec3::from_slice(&line.b) == plane_seed
        })
        .expect("the Sources panel traces the ring in the active plane");
    let tangent = if Vec3::from_slice(&segment.a) == plane_seed {
        Vec3::from_slice(&segment.b) - plane_seed
    } else {
        plane_seed - Vec3::from_slice(&segment.a)
    };
    assert!(tangent.normalize().dot(-Vec3::X) > 0.999);
}

#[test]
fn charged_ring_flow_respects_accuracy_availability_and_resource_limits() {
    use vector_field_explorer::flow::ChargedRingFlow;
    use vector_field_explorer::source_scene::{SourceDisplay, SourceKindTag, SourceScene};
    use vector_field_explorer::sources::{
        AccuracyRequest, EvalOptions, Evaluator, FamilyResult, SourceKind, SourceSet, WorkLimits,
    };

    let mut scene = SourceScene {
        display: SourceDisplay::Electric,
        softening: 1.0,
        ..SourceScene::default()
    };
    let mut ring = SourceKindTag::ChargedRing.default_source();
    ring.kind = SourceKind::ChargedRing {
        charge: 1.0,
        radius: 1.0,
    };
    scene.add(ring).unwrap();
    let query = Vec3::new(1.3, 0.2, 0.4);
    let inaccurate = AccuracyRequest {
        epsilon: 1e-30,
        ..AccuracyRequest::default()
    };
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            accuracy: inaccurate,
            limits,
        },
        &|| false,
    )
    .unwrap();
    assert!(matches!(
        evaluator.evaluate(query.as_dvec3(), &|| false).electric,
        FamilyResult::AccuracyNotMet(_, _)
    ));

    let denied = ChargedRingFlow::with_policy_for_tests(&scene, inaccurate, 65_536, 2_000_000)
        .expect("valid charged-ring flow");
    assert_eq!(denied.eval(query, 0.0), None);

    scene.allow_inaccurate = true;
    let allowed = ChargedRingFlow::with_policy_for_tests(&scene, inaccurate, 65_536, 2_000_000)
        .expect("valid charged-ring flow");
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            accuracy: inaccurate,
            limits,
        },
        &|| false,
    )
    .unwrap();
    assert!(matches!(
        evaluator.evaluate(query.as_dvec3(), &|| false).electric,
        FamilyResult::AccuracyNotMet(_, _)
    ));
    assert!(allowed.eval(query, 0.0).is_some());

    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: scene.softening,
            limits: WorkLimits {
                max_queries: 1,
                ..limits
            },
            ..EvalOptions::default()
        },
        &|| false,
    )
    .unwrap();
    assert!(matches!(
        evaluator
            .evaluate(Vec3::new(0.0, 0.0, 1.0).as_dvec3(), &|| false)
            .electric,
        FamilyResult::TargetMet(_) | FamilyResult::AccuracyNotMet(_, _)
    ));
    assert!(matches!(
        evaluator
            .evaluate(Vec3::new(0.0, 0.0, 1.0).as_dvec3(), &|| false)
            .electric,
        FamilyResult::Unavailable(_)
    ));
    let query_limited = ChargedRingFlow::with_policy_for_tests(&scene, inaccurate, 1, 2_000_000)
        .expect("valid charged-ring flow");
    assert!(query_limited.eval(Vec3::new(0.0, 0.0, 1.0), 0.0).is_some());
    assert_eq!(query_limited.eval(Vec3::new(0.0, 0.0, 1.0), 0.0), None);

    let mut evaluator = Evaluator::new(&set, EvalOptions::default(), &|| false).unwrap();
    assert!(matches!(
        evaluator
            .evaluate(glam::DVec3::splat(f64::NAN), &|| false)
            .electric,
        FamilyResult::Unavailable(_)
    ));
    let unavailable = ChargedRingFlow::with_policy_for_tests(
        &scene,
        AccuracyRequest::default(),
        65_536,
        2_000_000,
    )
    .expect("valid charged-ring flow");
    assert_eq!(unavailable.eval(Vec3::splat(f32::NAN), 0.0), None);
    assert!(unavailable.eval(Vec3::new(0.0, 0.0, 1.0), 0.0).is_some());

    let exhausted =
        ChargedRingFlow::with_policy_for_tests(&scene, AccuracyRequest::default(), 65_536, 1)
            .expect("valid charged-ring flow");
    assert!(exhausted.eval(Vec3::new(0.0, 0.0, 1.0), 0.0).is_some());
    assert_eq!(exhausted.eval(Vec3::new(0.0, 0.0, 1.0), 0.0), None);
}

#[test]
fn finite_line_flow_reverses_sign_sums_sources_and_ignores_disabled_entries() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    let mut first = SourceKindTag::FiniteLineCharge.default_source();
    first.kind = SourceKind::FiniteLineCharge {
        charge: 1.0,
        length: 2.0,
    };
    scene.add(first).unwrap();
    let mut disabled_point = SourceKindTag::PointCharge.default_source();
    disabled_point.kind = SourceKind::PointCharge { charge: 900.0 };
    scene.add(disabled_point).unwrap();
    scene.set_enabled(1, false);
    state.set_source_scene(scene.clone());
    let point = Vec3::new(1.0, 0.2, 0.1);
    let single = state.scene_flow().eval(point, 0.0).unwrap();

    let mut second = first;
    second.center = glam::DVec3::new(-1.0, 0.4, 0.2);
    second.kind = SourceKind::FiniteLineCharge {
        charge: 2.0,
        length: 1.3,
    };
    scene.add(second).unwrap();
    state.set_source_scene(scene.clone());
    let sum = state.scene_flow().eval(point, 0.0).unwrap();
    assert!(
        (sum - single).length() > 0.1,
        "the second enabled line contributes"
    );

    scene.entries[0].source.kind = SourceKind::FiniteLineCharge {
        charge: -1.0,
        length: 2.0,
    };
    scene.entries[2].source.kind = SourceKind::FiniteLineCharge {
        charge: -2.0,
        length: 1.3,
    };
    state.set_source_scene(scene);
    let reversed = state.scene_flow().eval(point, 7.0).unwrap();
    assert!((reversed + sum).length() < 1e-5);
}

#[test]
fn finite_line_flow_projects_world_field_onto_rotated_plane() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    state.set_plane_enabled(true);
    state.set_plane_axis(PlaneAxis::X);
    state.set_mode(false);
    let frame = state.plane_frame().unwrap();
    let mut source = SourceKindTag::FiniteLineCharge.default_source();
    source.center = frame.to_world(Vec3::new(1.0, 0.0, 0.0)).as_dvec3();
    source.axis = glam::DVec3::Y;
    source.kind = SourceKind::FiniteLineCharge {
        charge: 1.0,
        length: 2.0,
    };
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    scene.add(source).unwrap();
    state.set_source_scene(scene.clone());

    let local = Vec3::ZERO;
    let projected = state.scene_flow().eval(local, 12.0).unwrap();
    let world_point = frame.to_world(local);
    let mut world_state = State::new(true);
    world_state.set_field_mode(FieldMode::Sources);
    world_state.set_source_scene(scene);
    let world_value = world_state.scene_flow().eval(world_point, 12.0).unwrap();
    assert!((projected - frame.project(world_value)).length() < 1e-6);
    assert!(projected.z.abs() < 1e-6);
    assert!(state.scene_flow().zero_velocity_is_stationary());
}

#[test]
fn finite_line_flow_refuses_empty_mixed_invalid_and_non_electric_scenes() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let make_scene = |display| {
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Sources);
        let mut scene = state.sources.clone();
        scene.display = display;
        scene.softening = 1.0;
        let mut line = SourceKindTag::FiniteLineCharge.default_source();
        line.kind = SourceKind::FiniteLineCharge {
            charge: 1.0,
            length: 2.0,
        };
        scene.add(line).unwrap();
        state.set_source_scene(scene);
        state
    };

    let point = Vec3::new(1.0, 0.1, 0.2);
    for display in [SourceDisplay::Magnetic, SourceDisplay::Both] {
        let state = make_scene(display);
        assert!(state.scene_flow().eval(point, 0.0).is_none());
    }

    let mut empty = State::new(true);
    empty.set_field_mode(FieldMode::Sources);
    empty.sources.display = SourceDisplay::Electric;
    assert!(empty.scene_flow().eval(point, 0.0).is_none());

    let mut mixed = make_scene(SourceDisplay::Electric);
    let mut point_charge = SourceKindTag::PointCharge.default_source();
    point_charge.kind = SourceKind::PointCharge { charge: 1.0 };
    mixed.sources.add(point_charge).unwrap();
    assert!(mixed.scene_flow().eval(point, 0.0).is_none());

    let mut invalid = make_scene(SourceDisplay::Electric);
    invalid.sources.softening = f64::NAN;
    assert!(invalid.scene_flow().eval(point, 0.0).is_none());
}

#[test]
fn finite_line_accuracy_not_met_requires_the_scene_opt_in() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    for (allow_inaccurate, expected) in [(false, None), (true, Some(Vec3::ZERO))] {
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Sources);
        let mut scene = state.sources.clone();
        scene.display = SourceDisplay::Electric;
        scene.softening = 1.0;
        scene.allow_inaccurate = allow_inaccurate;
        for charge in [1.0e20, -1.0e20] {
            let mut line = SourceKindTag::FiniteLineCharge.default_source();
            line.kind = SourceKind::FiniteLineCharge {
                charge,
                length: 2.0,
            };
            scene.add(line).unwrap();
        }
        state.set_source_scene(scene);

        assert_eq!(
            state.scene_flow().eval(Vec3::new(0.5, 0.0, 0.3), 0.0),
            expected,
            "a complete roundoff-limited estimate follows allow_inaccurate={allow_inaccurate}"
        );
    }
}

#[test]
fn finite_line_work_and_query_budgets_stop_unavailable_samples() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 0.01;
    let mut line = SourceKindTag::FiniteLineCharge.default_source();
    line.kind = SourceKind::FiniteLineCharge {
        charge: 1.0,
        length: 2.0,
    };
    scene.add(line).unwrap();
    state.set_source_scene(scene);
    assert!(
        state
            .scene_flow()
            .eval(Vec3::new(0.01, 0.0, 0.0), 0.0)
            .is_none(),
        "a WorkLimit result does not publish an unavailable field value"
    );

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    let mut line = SourceKindTag::FiniteLineCharge.default_source();
    line.kind = SourceKind::FiniteLineCharge {
        charge: 1.0,
        length: 2.0,
    };
    scene.add(line).unwrap();
    state.set_source_scene(scene);
    let flow = state.scene_flow();
    // On the source axis the evaluator uses its analytic path (one work unit),
    // so the independent query-count ceiling is reached first.
    let point = Vec3::ZERO;
    for query in 0..65_536 {
        assert!(
            flow.eval(point, 0.0).is_some(),
            "query {query} remains within the cap"
        );
    }
    assert!(
        flow.eval(point, 0.0).is_none(),
        "the next query exceeds the evaluator cap"
    );
}

#[test]
fn finite_line_total_work_budget_is_shared_by_the_snapshot_flow() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::{
        EvalOptions, Evaluator, FamilyResult, SourceKind, SourceSet, WorkLimits,
    };

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    scene.allow_inaccurate = true;
    for charge in [1.0e20, -1.0e20] {
        let mut line = SourceKindTag::FiniteLineCharge.default_source();
        line.kind = SourceKind::FiniteLineCharge {
            charge,
            length: 2.0,
        };
        scene.add(line).unwrap();
    }
    state.set_source_scene(scene);

    let sources: Vec<_> = state.sources.enabled_sources().copied().collect();
    let limits = WorkLimits {
        work_per_family: 2_048,
        cells_per_family: 2_048,
        max_queries: 65_536,
        ..WorkLimits::default()
    };
    let set = SourceSet::new(&sources, &limits, &|| false).unwrap();
    let mut evaluator = Evaluator::new(
        &set,
        EvalOptions {
            softening: 1.0,
            limits,
            ..EvalOptions::default()
        },
        &|| false,
    )
    .unwrap();
    let work_per_query = match evaluator
        .evaluate(glam::DVec3::new(0.5, 0.0, 0.3), &|| false)
        .electric
    {
        FamilyResult::TargetMet(estimate) | FamilyResult::AccuracyNotMet(estimate, _) => {
            estimate.diagnostics.work_units
        }
        result => panic!("expected a finite evaluator estimate, got {result:?}"),
    };
    let expected_queries = (2_000_000_u64.div_ceil(work_per_query)) as usize;

    let flow = state.scene_flow();
    let point = Vec3::new(0.5, 0.0, 0.3);
    let started = std::time::Instant::now();
    let accepted = (0..1_200)
        .take_while(|_| flow.eval(point, 0.0).is_some())
        .count();
    assert_eq!(
        accepted, expected_queries,
        "one bounded query may overshoot 2M"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
}

#[test]
fn finite_line_work_limit_results_consume_the_snapshot_work_budget() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let make_state = || {
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Sources);
        let mut scene = state.sources.clone();
        scene.display = SourceDisplay::Electric;
        scene.softening = 0.01;
        let mut line = SourceKindTag::FiniteLineCharge.default_source();
        line.kind = SourceKind::FiniteLineCharge {
            charge: 1.0,
            length: 2.0,
        };
        scene.add(line).unwrap();
        state.set_source_scene(scene);
        state
    };

    let hard_point = Vec3::new(0.01, 0.0, 0.0);
    let easy_point = Vec3::new(1.0, 0.0, 0.0);
    let fresh = make_state();
    assert!(fresh.scene_flow().eval(easy_point, 0.0).is_some());

    let state = make_state();
    let flow = state.scene_flow();
    let unavailable_queries = 2_000_000_u64.div_ceil(2_048) as usize;
    for _ in 0..unavailable_queries {
        assert!(flow.eval(hard_point, 0.0).is_none());
    }
    assert!(
        flow.eval(easy_point, 0.0).is_none(),
        "unavailable WorkLimit queries are charged conservatively"
    );
}

#[test]
fn sources_magnetic_wire_flow_retains_a_cancellation_residual() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Magnetic;
    scene.softening = 1.0;
    for current in [1.0e20, 1.0, -1.0e20] {
        let mut wire = SourceKindTag::StraightWire.default_source();
        wire.kind = SourceKind::StraightWire { current };
        scene.add(wire).unwrap();
    }
    state.set_source_scene(scene);

    let field = state
        .scene_flow()
        .eval(Vec3::new(1.0, 0.0, 0.0), 0.0)
        .unwrap();
    assert!((field - Vec3::Y).length() < 1e-6);
}

#[test]
fn sources_magnetic_wire_plane_flow_projects_the_world_field() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};

    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    state.set_plane_enabled(true);
    state.set_plane_axis(PlaneAxis::X);
    state.set_mode(false);
    let frame = state.plane_frame().unwrap();
    let mut wire = SourceKindTag::StraightWire.default_source();
    wire.center = frame.to_world(Vec3::ZERO).as_dvec3() - glam::DVec3::Z;
    wire.axis = glam::DVec3::Y;
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Magnetic;
    scene.softening = 1.0;
    scene.add(wire).unwrap();
    state.set_source_scene(scene);

    let flow = state.scene_flow();
    assert_eq!(flow.eval(Vec3::ZERO, 0.0), Some(Vec3::ZERO));
    assert!(flow.zero_velocity_is_stationary());
}

#[test]
fn sources_magnetic_wire_flow_rejects_mixed_and_unsupported_sources() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};

    for unsupported in [
        SourceKindTag::PointCharge,
        SourceKindTag::CurrentLoop,
        SourceKindTag::Solenoid,
    ] {
        let mut state = State::new(true);
        state.set_field_mode(FieldMode::Sources);
        let mut scene = state.sources.clone();
        scene.display = SourceDisplay::Magnetic;
        scene.softening = 1.0;
        scene
            .add(SourceKindTag::StraightWire.default_source())
            .unwrap();
        scene.add(unsupported.default_source()).unwrap();
        state.set_source_scene(scene);
        assert!(
            state
                .scene_flow()
                .eval(Vec3::new(1.0, 0.0, 0.0), 0.0)
                .is_none(),
            "{unsupported:?} cannot enter a Magnetic wire trace"
        );
    }
}

#[test]
fn constant_field_traces_straight() {
    let f = FieldExpr::parse("(2, 0)").expect("constant field parses");
    let d = Domain::new(Vec3::new(-10.0, -10.0, -1.0), Vec3::new(10.0, 10.0, 1.0));
    let opts = StreamlineOpts {
        max_len: 50,
        step_scale: 0.2,
        both_directions: false,
    };
    let line = trace(&f, Vec3::new(-2.0, 3.0, 0.0), &d, &opts);
    assert_eq!(line.len(), 50, "budget is spent in straight advance");
    for i in 0..line.len() {
        assert_eq!(line[i].y, 3.0, "constant (2,0) field never moves y");
        assert_eq!(line[i].z, 0.0, "planar field stays on z = 0");
        if i > 0 {
            assert!(line[i].x > line[i - 1].x, "advance follows the flow (+x)");
        }
    }
    // Adaptive step: h = step_scale / |f| = 0.1 is the time step, so the
    // RK4 increment over it is |f| * h = step_scale = 0.2 of advance.
    let dx = line[1].x - line[0].x;
    assert!((dx - 0.2).abs() < 1e-5, "advance per step is step_scale");
    for i in 2..line.len() {
        let step = line[i].x - line[i - 1].x;
        assert!((step - dx).abs() < 1e-5, "constant field steps evenly");
    }
}

#[test]
fn zero_field_makes_no_advance() {
    let f = FieldExpr::parse("(0, 0)").expect("zero field parses");
    let d = Domain::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0));
    let opts = StreamlineOpts {
        max_len: 50,
        step_scale: 0.2,
        both_directions: true,
    };
    let line = trace(&f, Vec3::new(0.4, -0.2, 0.0), &d, &opts);
    assert_eq!(line.len(), 1, "seed only: the flow vanishes here");
    assert!(line[0].is_finite(), "no NaN creeps into the seed");
}

#[test]
fn seed_outside_domain_traces_nothing() {
    let f = FieldExpr::parse("(2, 0)").expect("constant field parses");
    let d = Domain::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0));
    let opts = StreamlineOpts {
        max_len: 50,
        step_scale: 0.2,
        both_directions: false,
    };
    let line = trace(&f, Vec3::new(5.0, 0.0, 0.0), &d, &opts);
    assert!(line.is_empty(), "a seed outside the domain draws nothing");
}

#[test]
fn vortex_streamline_stays_round() {
    // f = (-y, x): integral curves are circles about the origin; RK4 error
    // must not spiral the line out of a tight radius band.
    let f = FieldExpr::parse("(-y, x)").expect("vortex field parses");
    let d = Domain::new(Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 0.0));
    let opts = StreamlineOpts {
        max_len: 400,
        step_scale: 0.05,
        both_directions: true,
    };
    let line = trace(&f, Vec3::new(0.5, 0.0, 0.0), &d, &opts);
    assert!(
        line.len() >= 50 && line.len() <= 400,
        "budget-bounded, never capped past 400"
    );
    for p in &line {
        let r = Vec2::new(p.x, p.y).length();
        assert!(
            (0.45..=0.55).contains(&r),
            "radius conserved near the seed's 0.5"
        );
    }
}

#[test]
fn vortex_stays_bounded() {
    // Binding plan-task-9 test: vortex (-y, x, 0) on [-1,1]², traced from
    // (1, 0) with `both_directions`, keeps every point of the polyline at
    // |pos| <= 1.3 and spends at least 50 points. Plus sequence validity:
    // no consecutive duplicates (a zero-length segment would normalise a
    // zero vector in the shader) and every consecutive chord turns CCW —
    // one continuous farthest-backward -> seed -> farthest-forward ribbon,
    // not a reversed leg with a seed pasted in the middle.
    let f = FieldExpr::parse("(-y, x)").expect("vortex field parses");
    let d = Domain::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0));
    let opts = StreamlineOpts {
        max_len: 200,
        step_scale: 0.05,
        both_directions: true,
    };
    let line = trace(&f, Vec3::new(1.0, 0.0, 0.0), &d, &opts);
    assert!(
        line.len() >= 50,
        "both directions spend the budget: >= 50 points"
    );
    for p in &line {
        assert!(p.is_finite(), "no NaN anywhere on the polyline");
        assert!(
            p.length() <= 1.3,
            "every point bounded: the circle at radius 1 stays well inside 1.3"
        );
    }
    for i in 1..line.len() {
        let chord = line[i] - line[i - 1];
        assert!(
            chord.length() > 1e-3,
            "no duplicate points: every segment is real (steps are ~0.05)"
        );
        if i > 1 {
            let prev = line[i - 1] - line[i - 2];
            assert!(
                prev.cross(chord).z > 1e-6,
                "ordered path: consecutive chords keep turning CCW"
            );
        }
    }
}

#[test]
fn volumetric_seed_grid_covers_all_axes_with_independent_jitter() {
    let d = Domain::new(Vec3::splat(-1.0), Vec3::splat(1.0));
    let lattice = seed_grid(&d, 4, 0.0, 42);
    assert_eq!(lattice.len(), 64, "4x4x4 volume, not a single plane");
    for axis in 0..3 {
        assert!(lattice.iter().any(|p| p[axis] == -1.0));
        assert!(lattice.iter().any(|p| p[axis] == 1.0));
    }
    let jittered = seed_grid(&d, 4, 0.4, 42);
    assert_eq!(jittered, seed_grid(&d, 4, 0.4, 42));
    assert!(jittered.iter().all(|p| inside(&d, *p)));
    // Swapping interior x/y cells must not reuse a random stream.
    let a = 25; // (y=1, x=2, z=1)
    let b = 37; // (y=2, x=1, z=1)
    assert_ne!(
        jittered[a].z, jittered[b].z,
        "each lattice cell has its own jitter stream"
    );
    assert_eq!(seed_grid(&d, 1, 0.4, 42), vec![Vec3::ZERO]);
    assert!(seed_grid(&d, 0, 0.4, 42).is_empty());
}

#[test]
fn jittered_seeds_are_reproducible() {
    let d = Domain::new(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(1.0, 1.0, 0.0));
    let a = seed_grid(&d, 8, 0.4, 42);
    assert_eq!(
        a,
        seed_grid(&d, 8, 0.4, 42),
        "same salt, same seeds across rebuilds"
    );
    assert_eq!(a.len(), 64, "8x8 grid of seeds");

    for s in &a {
        assert!(inside(&d, *s), "jittered seeds are clamped into the domain");
        assert_eq!(s.z, 0.0, "2D seeds sit on the plane midpoint");
    }

    // Jitter is bounded by jitter x cell: adjacent lattice points (cell 2/7)
    // can approach no closer than (1 - 2 x 0.4) x cell.
    let cell = 2.0 / 7.0;
    for i in 0..a.len() {
        for j in i + 1..a.len() {
            assert!(a[i].distance(a[j]) > cell * 0.1, "seeds stay spread apart");
        }
    }

    // The jitter actually moved most seeds off the rigid lattice.
    let mut moved = 0;
    for s in &a {
        let gx = ((s.x + 1.0) / cell).round() * cell - 1.0;
        if (s.x - gx).abs() > 1e-3 {
            moved += 1;
        }
    }
    assert!(moved > 32, "jittered, not a rigid lattice");

    // Different salt keys a different stream.
    assert!(a != seed_grid(&d, 8, 0.4, 43), "salt keys the jitter");
}

// --- the 3D click-to-seed path (ticket 06) --------------------------------

/// Asserts two points coincide, to the tolerance the unprojection's f32
/// noise allows.
fn assert_close(actual: Vec3, expected: Vec3, what: &str) {
    let gap = (actual - expected).length();
    assert!(gap < 1e-3, "{what}: |{actual:?} - {expected:?}| = {gap}");
}

/// A view direction for the focal-plane assertions below.
fn view_of(camera: OrbitCamera) -> Vec3 {
    let (_, direction) = camera.ndc_ray(1.0, Vec2::ZERO);
    direction * (1.0 / direction.length())
}

#[test]
fn ray_seed_inside_domain() {
    // Pinned ticket-06 test: a centre click (ndc 0,0) at the default orbit
    // aimed at the origin of a [-1,1]^3 domain unprojects to a point inside
    // that domain, and tracing the depth-carrying vortex (-y, x, 0.5) from
    // it spends the point budget (>= 50 points) rather than dying at once.
    // This is what pulls streamlines into the 3D view at all.
    let camera = OrbitCamera::default();
    let domain = Domain::default();
    let seed = ray_seed(ViewCamera::Orbit(&camera), &domain, 1.0, Vec2::ZERO)
        .expect("a centre click describes a seed");
    assert!(
        inside(&domain, seed),
        "the seed lands inside the domain: {seed:?}"
    );

    let field = FieldExpr::parse("(-y, x, 0.5)").expect("depth-carrying vortex parses");
    let opts = StreamlineOpts {
        max_len: 200,
        step_scale: 0.02,
        both_directions: true,
    };
    let line = trace(&field, seed, &domain, &opts);
    assert!(
        line.len() >= 50,
        "the ray-seeded streamline spends the budget: {} points",
        line.len()
    );
}

#[test]
fn ray_seed_stays_on_the_clicked_ray() {
    // The seed never wanders off the ray the click describes: it is
    // collinear with the unprojected direction and in front of the eye.
    let camera = OrbitCamera::default();
    let domain = Domain::default();
    let clicks = [
        Vec2::ZERO,
        Vec2::new(0.4, -0.25),
        Vec2::new(-0.35, 0.3),
        Vec2::new(0.15, 0.15),
        Vec2::new(-0.45, -0.4),
    ];
    for ndc_xy in clicks {
        let (origin, direction) = camera.ndc_ray(1.0, ndc_xy);
        let seed = ray_seed(ViewCamera::Orbit(&camera), &domain, 1.0, ndc_xy)
            .expect("these clicks land on the box");
        let offset = seed - origin;
        assert!(
            direction.cross(offset).length() <= 1e-2 * direction.length(),
            "seed on the clicked ray"
        );
        assert!(direction.dot(offset) >= 0.0, "seed in front of the eye");
        assert!(
            inside(&domain, seed),
            "the seed stays inside the domain: {seed:?}"
        );
    }
}
#[test]
fn ray_seed_seeds_the_aimed_point_and_the_focal_plane() {
    // A centre click seeds the point the camera is aimed at (the orbit
    // target), whatever the orbit angles and zoom, and that seed lies on
    // the focal plane through the target, perpendicular to the view.
    let domain = Domain::default();
    let field = FieldExpr::parse("(-y, x, 0.5)").expect("depth-carrying vortex parses");
    let opts = StreamlineOpts {
        max_len: 200,
        step_scale: 0.02,
        both_directions: true,
    };

    let mut orbited = OrbitCamera::default();
    orbited.orbit(1.4, -0.45);
    let mut zoomed = OrbitCamera::default();
    zoomed.zoom(0.25);
    let mut pulled = OrbitCamera::default();
    pulled.zoom(4.0);

    for camera in [OrbitCamera::default(), orbited, zoomed, pulled] {
        let seed = ray_seed(ViewCamera::Orbit(&camera), &domain, 1.6, Vec2::ZERO)
            .expect("a centre click describes a seed");
        assert_close(
            seed,
            camera.target,
            "a centre click seeds the point the camera is aimed at",
        );
        let view = view_of(camera);
        assert!(
            (seed - camera.target).dot(view).abs() < 1e-3,
            "the seed lies on the focal plane"
        );
        let line = trace(&field, seed, &domain, &opts);
        assert!(
            line.len() >= 50,
            "the click spends the budget: {} points",
            line.len()
        );
    }
}

#[test]
fn ray_seed_interior_clicks_run_the_line_through_the_box() {
    // Off-centre clicks that hit the box's interior (not its skin) put the
    // seed on the same focal plane; the traced line still runs the field's
    // full depth through the box.
    let domain = Domain::default();
    let field = FieldExpr::parse("(-y, x, 0.5)").expect("depth-carrying vortex parses");
    let opts = StreamlineOpts {
        max_len: 200,
        step_scale: 0.02,
        both_directions: true,
    };
    let camera = OrbitCamera::default();
    let view = view_of(camera);
    for ndc_xy in [Vec2::new(0.2, -0.15), Vec2::new(-0.3, 0.35)] {
        let seed = ray_seed(ViewCamera::Orbit(&camera), &domain, 1.0, ndc_xy)
            .expect("these clicks land on the box");
        assert!(inside(&domain, seed), "seed inside the domain: {seed:?}");
        assert!(
            (seed - camera.target).dot(view).abs() < 1e-3,
            "interior click stays on the focal plane"
        );
        let line = trace(&field, seed, &domain, &opts);
        assert!(
            line.len() >= 50,
            "the click spends the budget: {} points",
            line.len()
        );
    }
}

#[test]
fn ray_seed_click_off_the_field_traces_nothing() {
    // A wide-frustum corner click whose ray misses the box falls back to a
    // shell point outside the domain, which `trace` then drops: clicking
    // empty space draws nothing, and the caller still gets a finite point.
    let domain = Domain::default();
    let field = FieldExpr::parse("(-y, x, 0.5)").expect("depth-carrying vortex parses");
    let opts = StreamlineOpts {
        max_len: 200,
        step_scale: 0.02,
        both_directions: true,
    };
    let wide = OrbitCamera {
        yaw: 0.8,
        pitch: 0.9,
        distance: 3.2,
        target: Vec3::ZERO,
        fov_y: 1.5,
        ..OrbitCamera::default()
    };
    let seed = ray_seed(ViewCamera::Orbit(&wide), &domain, 1.0, Vec2::new(1.0, -1.0))
        .expect("a missed click describes a point");
    assert!(
        seed.is_finite(),
        "a missed click describes a finite point: {seed:?}"
    );
    assert!(
        !inside(&domain, seed),
        "the shell fallback sits off the domain: {seed:?}"
    );
    assert!(
        trace(&field, seed, &domain, &opts).is_empty(),
        "a click off the field traces nothing",
    );
}

#[test]
fn ray_seed_degenerate_view_gives_no_seed() {
    // A camera that does not describe a finite ray (a non-finite orbit
    // distance) yields no seed rather than a NaN point the renderer would
    // choke on.
    let domain = Domain::default();
    let broken = OrbitCamera {
        yaw: 0.8,
        pitch: 0.9,
        distance: f32::INFINITY,
        target: Vec3::ZERO,
        fov_y: 55.0_f32.to_radians(),
        ..OrbitCamera::default()
    };
    assert!(
        ray_seed(ViewCamera::Orbit(&broken), &domain, 1.0, Vec2::ZERO).is_none(),
        "an infinite orbit gives no seed"
    );
    let unusable = OrbitCamera {
        yaw: 0.8,
        pitch: 0.9,
        distance: f32::NAN,
        target: Vec3::ZERO,
        fov_y: 55.0_f32.to_radians(),
        ..OrbitCamera::default()
    };
    assert!(
        ray_seed(ViewCamera::Orbit(&unusable), &domain, 1.0, Vec2::ZERO).is_none(),
        "a NaN orbit gives no seed"
    );
    let squashed = OrbitCamera {
        yaw: 0.8,
        pitch: 1.55,
        distance: 0.5,
        target: Vec3::ZERO,
        fov_y: 55.0_f32.to_radians(),
        ..OrbitCamera::default()
    };
    assert!(
        ray_seed(ViewCamera::Orbit(&squashed), &domain, 1.0, Vec2::ZERO).is_some(),
        "a pole-on orbit still describes a ray"
    );
}

// --- the mode-aware click entry point (ticket 06) ------------------------

/// The NDC a world point projects to under `vp`, for the round-trip test.
fn project(vp: glam::Mat4, p: Vec3) -> Vec2 {
    let clip = vp * glam::Vec4::new(p.x, p.y, p.z, 1.0);
    Vec2::new(clip.x / clip.w, clip.y / clip.w)
}

#[test]
fn click_seed_2d_lands_on_the_midplane_under_the_click() {
    // The 2D view is the same orbit camera run orthographically. A click
    // maps onto the plane the 2D grid is sampled on (the domain's z
    // midpoint) and, crucially, projects back to exactly the NDC clicked:
    // the seed is under the pointer, not beside it.
    let camera = OrbitCamera::default();
    let domain = Domain::default();
    let aspect = 1.6;
    let plane_size = 2.7;
    let vp = camera.vp_matrix(aspect, Some(plane_size));
    for ndc in [
        Vec2::ZERO,
        Vec2::new(0.4, -0.2),
        Vec2::new(-0.6, 0.5),
        Vec2::new(0.9, 0.9),
    ] {
        let seed = click_seed(
            ViewCamera::Orbit(&camera),
            &domain,
            aspect,
            ndc,
            Some(plane_size),
        )
        .expect("a 2D click describes a seed");
        let z_mid = (domain.min.z + domain.max.z) * 0.5;
        assert!(
            (seed.z - z_mid).abs() < 1e-4,
            "the seed sits on the domain's z-midpoint plane: {seed:?}"
        );
        let back = project(vp, seed);
        assert!(
            (back - ndc).length() < 1e-3,
            "the seed projects back under the click: {back:?} vs {ndc:?}"
        );
    }
}

#[test]
fn click_seed_2d_follows_the_domain_midplane() {
    // A domain whose z midpoint is not the camera target's z still seeds on
    // that midpoint plane: the click is an orthographic ray and the plane
    // picks the point along it.
    let camera = OrbitCamera::default();
    let domain = Domain::new(Vec3::new(-1.0, -1.0, 0.5), Vec3::new(1.0, 1.0, 0.5));
    let seed = click_seed(
        ViewCamera::Orbit(&camera),
        &domain,
        1.0,
        Vec2::ZERO,
        Some(2.7),
    )
    .expect("a 2D click describes a seed");
    assert!(
        (seed.z - 0.5).abs() < 1e-4,
        "the seed follows the shifted midplane: {seed:?}"
    );
}

#[test]
fn click_seed_3d_is_the_camera_ray_seed() {
    // In 3D mode the entry point is exactly the tested camera-ray seed:
    // one mode-aware function, no second placement rule to drift.
    let camera = OrbitCamera::default();
    let domain = Domain::default();
    for ndc in [Vec2::ZERO, Vec2::new(0.35, -0.3), Vec2::new(-0.5, 0.45)] {
        let direct = ray_seed(ViewCamera::Orbit(&camera), &domain, 1.3, ndc)
            .expect("the ray lands on the box");
        let via = click_seed(ViewCamera::Orbit(&camera), &domain, 1.3, ndc, None)
            .expect("a 3D click describes a seed");
        assert_close(via, direct, "3D click seeding uses the camera-ray seed");
    }
}

#[test]
fn click_seed_degenerate_camera_gives_no_seed() {
    // A broken orbit describes no usable ray in either mode: no seed, not
    // a NaN point the tracer and renderer would choke on.
    let domain = Domain::default();
    let broken = OrbitCamera {
        yaw: 0.8,
        pitch: 0.9,
        distance: f32::NAN,
        target: Vec3::ZERO,
        fov_y: 55.0_f32.to_radians(),
        ..OrbitCamera::default()
    };
    assert!(
        click_seed(ViewCamera::Orbit(&broken), &domain, 1.0, Vec2::ZERO, None).is_none(),
        "3D: no seed from a broken camera"
    );
    assert!(
        click_seed(
            ViewCamera::Orbit(&broken),
            &domain,
            1.0,
            Vec2::ZERO,
            Some(2.7)
        )
        .is_none(),
        "2D: no seed from a broken camera"
    );
    assert!(
        click_seed(
            ViewCamera::Orbit(&OrbitCamera::default()),
            &domain,
            1.0,
            Vec2::ZERO,
            Some(0.0)
        )
        .is_some(),
        "a zero plane size still describes the centre ray"
    );
}

// --- the click burst (ticket 06) -----------------------------------------

#[test]
fn burst_seeds_cluster_around_the_click() {
    // One click becomes a small cluster: the click itself plus jittered
    // neighbours, all inside the domain and within the burst reach.
    let domain = Domain::default();
    let center = Vec3::new(0.25, -0.1, 0.3);
    let seeds = burst_seeds(center, &domain, CLICK_BURST_SEEDS, 3);
    assert_eq!(seeds.len(), CLICK_BURST_SEEDS, "one seed per burst member");
    assert_eq!(seeds[0], center, "the click itself leads the burst");
    let reach = CLICK_BURST_REACH * 2.0; // the default domain's smallest extent
    for seed in &seeds {
        assert!(
            inside(&domain, *seed),
            "burst seeds stay in the domain: {seed:?}"
        );
        assert!(
            (*seed - center).length() <= reach * 3.0_f32.sqrt() + 1e-5,
            "inside the burst reach: {seed:?}"
        );
    }
    assert!(
        seeds[1..].iter().any(|s| *s != center),
        "the cluster actually spreads"
    );
}

#[test]
fn burst_seeds_are_deterministic_and_2d_pins_the_plane() {
    // The same click redraws the same burst (rebuilds must not shimmer),
    // a different click draws a different one, and 2D bursts stay on the
    // clicked plane instead of jittering out of it.
    let domain = Domain::default();
    let center = Vec3::new(-0.2, 0.4, 0.0);
    let a = burst_seeds(center, &domain, CLICK_BURST_SEEDS, 3);
    let b = burst_seeds(center, &domain, CLICK_BURST_SEEDS, 3);
    assert_eq!(a, b, "the same click draws the same burst");
    let c = burst_seeds(Vec3::new(0.3, 0.2, -0.4), &domain, CLICK_BURST_SEEDS, 3);
    assert_ne!(a[1..], c[1..], "a different click draws a different burst");
    let flat = burst_seeds(center, &domain, CLICK_BURST_SEEDS, 2);
    assert!(
        flat.iter().all(|s| s.z == center.z),
        "2D bursts stay on the clicked plane: {flat:?}"
    );
}

#[test]
fn burst_seeds_skip_clicks_off_the_field() {
    // A click outside the domain has nothing to trace from, and an empty
    // request asks for no seeds: both yield an empty burst.
    let domain = Domain::default();
    assert!(
        burst_seeds(Vec3::new(5.0, 0.0, 0.0), &domain, 4, 3).is_empty(),
        "off the domain seeds nothing"
    );
    assert!(
        burst_seeds(Vec3::ZERO, &domain, 0, 3).is_empty(),
        "no burst for an empty request"
    );
}

#[test]
fn trace_at_varies_with_t() {
    let f = FieldExpr::parse("(cos(t), sin(t), 0)").expect("parses");
    let domain = Domain::default();
    let opts = StreamlineOpts {
        max_len: 10,
        step_scale: 0.1,
        both_directions: false,
    };
    let a = trace_at(&f, Vec3::new(0.0, 0.0, 0.0), &domain, &opts, 0.0);
    let b = trace_at(&f, Vec3::new(0.0, 0.0, 0.0), &domain, &opts, 1.0);
    // Direction changes with t, so traces differ materially.
    assert!(a != b, "traces should differ materially");
    // At least one coordinate differs by more than 1e-3.
    let mut maxdiff = 0.0f32;
    for (pa, pb) in a.iter().zip(b.iter()) {
        maxdiff = maxdiff.max((pa.x - pb.x).abs().max((pa.y - pb.y).abs()));
    }
    assert!(maxdiff > 1e-3, "maxdiff = {}", maxdiff);
}

#[test]
fn trace_at_accepts_projected_plane_flow() {
    // The generic tracer walks any `Flow`: a plane flow keeps every point in
    // its local `z == 0` slice.
    let field = FieldExpr::parse("1, 2, 3").expect("constant field parses");
    let domain = Domain::default();
    let frame = PlaneFrame::new(
        &domain,
        PlaneView {
            axis: PlaneAxis::Z,
            index: 1,
            ..Default::default()
        },
        UVec3::splat(5),
    );
    let flow = PlaneFlow {
        field: &field,
        frame,
    };
    let opts = StreamlineOpts {
        max_len: 50,
        step_scale: 0.05,
        both_directions: true,
    };
    let line = trace_at(&flow, Vec3::ZERO, &frame.local_domain(), &opts, 0.0);
    assert!(line.len() > 1, "the projected flow advances the trace");
    assert!(
        line.iter().all(|p| p.z == 0.0),
        "the trace stays on the slice"
    );
}

#[test]
fn trace_equals_t_zero() {
    let f = FieldExpr::parse("(cos(t), 0, 0)").expect("parses");
    let domain = Domain::default();
    let opts = StreamlineOpts {
        max_len: 10,
        step_scale: 0.1,
        both_directions: false,
    };
    let a = trace(&f, Vec3::new(0.0, 0.0, 0.0), &domain, &opts);
    let b = trace_at(&f, Vec3::new(0.0, 0.0, 0.0), &domain, &opts, 0.0);
    assert_eq!(a, b);
}

/// `LineInstanceGPU` stores colours as normalized floats; this mirrors the
/// byte value the legacy colormap produced.
fn instance_color(rgb: [u8; 3]) -> [f32; 3] {
    [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    ]
}

#[test]
fn legacy_streamline_segments_keep_the_colormap_bytes() {
    let mut state = State::new(false);
    assert!(state.set_formula("(-y, x)".to_string()), "vortex field");
    assert!(state.set_streamlines(true));
    let sampled = state.sample();
    let (lo, hi) = state.color_range(&sampled);
    let flow = state.scene_flow();
    let lines = state.streamlines_snapshot(&sampled);
    assert!(!lines.is_empty(), "the legacy path paints segments");

    for line in &lines {
        let pa = Vec3::new(line.a[0], line.a[1], line.a[2]);
        let mag = match flow.eval(pa, state.time) {
            Some(v) => v.length(),
            None => 0.0,
        };
        let want = instance_color(state.colormap.colormap(mag, lo, hi));
        assert_eq!(
            [line.color[0], line.color[1], line.color[2]],
            want,
            "a legacy-equivalent mapping must not change the painted bytes"
        );
    }
}

#[test]
fn streamline_segments_follow_the_selected_quantity() {
    let mut magnitude = State::new(false);
    assert!(magnitude.set_formula("(-y, x)".to_string()));
    assert!(magnitude.set_streamlines(true));
    let magnitude_sampled = magnitude.sample();
    let magnitude_lines = magnitude.streamlines_snapshot(&magnitude_sampled);

    let mut component = State::new(false);
    assert!(component.set_formula("(-y, x)".to_string()));
    assert!(component.set_streamlines(true));
    assert!(component.set_color_quantity(ColorQuantity::ComponentX));
    let sampled = component.sample();
    let lines = component.streamlines_snapshot(&sampled);

    assert_eq!(
        lines.len(),
        magnitude_lines.len(),
        "both quantities trace the same paths"
    );
    assert!(
        lines
            .iter()
            .zip(&magnitude_lines)
            .any(|(component, magnitude)| component.color != magnitude.color),
        "ComponentX and Magnitude disagree on the vortex"
    );

    let stats = ColorStats::from_samples(
        &sampled
            .iter()
            .map(|arrow| ColorSample {
                magnitude: arrow.mag,
                dir: arrow.dir,
                divergence: arrow.divergence,
            })
            .collect::<Vec<_>>(),
    );
    let mapping = component.color_mapping();
    let flow = component.scene_flow();
    for line in &lines {
        let pa = Vec3::new(line.a[0], line.a[1], line.a[2]);
        let want = match flow.eval(pa, component.time) {
            Some(v) if v.length().is_finite() && v.length() != 0.0 => {
                let mag = v.length();
                mapping
                    .sample(
                        &ColorSample {
                            magnitude: mag,
                            dir: v / mag,
                            divergence: None,
                        },
                        &stats,
                    )
                    .rgb
            }
            _ => [128, 128, 128],
        };
        assert_eq!(
            [line.color[0], line.color[1], line.color[2]],
            instance_color(want),
            "each segment samples the mapping at its flow vector"
        );
    }
}

// --- Issue #84 A2a: the Flow layer multiplies streamline alpha and width ----

#[test]
fn flow_opacity_and_width_apply_to_streamlines() {
    use vector_field_explorer::layer_style::{LayerId, LayerOverride};
    use vector_field_explorer::viewmodel::STREAMLINE_WIDTH;

    let mut state = State::new(false);
    assert!(state.set_formula("(-y, x)".to_string()), "vortex field");
    assert!(state.set_streamlines(true));
    let sampled = state.sample();
    let range = state.color_range(&sampled);
    let baseline = state.streamlines_snapshot(&sampled);
    assert!(!baseline.is_empty(), "the automatic grid paints segments");
    let click_baseline = state.click_streamlines_snapshot(range, &[Vec3::new(0.2, 0.1, 0.0)]);
    assert!(
        !click_baseline.is_empty(),
        "the click burst paints segments"
    );

    let mut styles = *state.layer_styles();
    let flow = LayerId::ALL
        .iter()
        .position(|layer| *layer == LayerId::Flow)
        .expect("Flow is listed");
    styles.layers[flow] = LayerOverride {
        opacity: Some(0.5),
        width: Some(2.0),
        color: None,
    };
    state
        .commit_layer_styles(styles)
        .expect("the flow style is valid");

    let styled = state.streamlines_snapshot(&sampled);
    assert_eq!(styled.len(), baseline.len(), "same segments, new paint");
    for (before, after) in baseline.iter().zip(&styled) {
        assert_eq!(after.b[3], 2.0 * STREAMLINE_WIDTH, "width x 2");
        assert_eq!(after.color[3], 0.5, "alpha x 0.5");
        assert_eq!(after.a, before.a, "geometry untouched");
        assert_eq!(&after.b[..3], &before.b[..3], "geometry untouched");
        assert_eq!(
            [after.color[0], after.color[1], after.color[2]],
            [before.color[0], before.color[1], before.color[2]],
            "mapped RGB untouched"
        );
    }

    let click_styled = state.click_streamlines_snapshot(range, &[Vec3::new(0.2, 0.1, 0.0)]);
    assert_eq!(click_styled.len(), click_baseline.len());
    for line in &click_styled {
        assert_eq!(line.b[3], 2.0 * STREAMLINE_WIDTH, "click width x 2");
        assert_eq!(line.color[3], 0.5, "click alpha x 0.5");
    }
}
