//! Task 3: projected slice flow and scene-aware streamline tracing.
//!
//! A slice is traced through the local plane frame, so positions stay on the
//! `z == 0` slice; world mode and ordinary two-component 2D keep their old
//! paths.

use glam::{UVec3, Vec3};
use vector_field_explorer::domain::Domain;
use vector_field_explorer::field::FieldExpr;
use vector_field_explorer::flow::{Flow, PlaneFlow};
use vector_field_explorer::plane::{PlaneAxis, PlaneFrame, PlaneView};
use vector_field_explorer::viewmodel::State;

#[test]
fn plane_flow_projects_out_of_plane_velocity() {
    let field = FieldExpr::parse("1, 2, 3").unwrap();
    let domain = Domain::new(Vec3::splat(-1.0), Vec3::splat(1.0));
    let frame = PlaneFrame::new(
        &domain,
        PlaneView {
            axis: PlaneAxis::Z,
            index: 2,
            ..Default::default()
        },
        UVec3::splat(5),
    );
    let flow = PlaneFlow {
        field: &field,
        frame,
    };
    let v = flow.eval(Vec3::ZERO, 0.0).unwrap();
    assert_eq!(v, Vec3::new(1.0, 2.0, 0.0));
}

#[test]
fn plane_streamlines_never_leave_the_slice() {
    let mut state = State::new(false);
    state.set_formula("y, -x, 1".into());
    state.set_streamlines(true);
    let lines = state.streamlines_snapshot(&state.sample());
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .all(|line| line.a[2].abs() < 1e-5 && line.b[2].abs() < 1e-5)
    );
}

#[test]
fn click_streamlines_stay_on_the_slice() {
    let mut state = State::new(false);
    state.set_formula("y, -x, 1".into());
    state.set_streamlines(true);
    let range = state.color_range(&state.sample());
    let lines = state.click_streamlines_snapshot(range, &[Vec3::ZERO]);
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .all(|line| line.a[2].abs() < 1e-5 && line.b[2].abs() < 1e-5)
    );
}

#[test]
fn world_streamlines_are_unchanged() {
    let mut state = State::new(true);
    state.set_formula("0, 0, 1".into());
    state.set_streamlines(true);
    let lines = state.streamlines_snapshot(&state.sample());
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .any(|line| line.a[2].abs() > 1e-4 || line.b[2].abs() > 1e-4)
    );
}

#[test]
fn ordinary_2d_streamlines_seed_one_xy_layer() {
    let mut state = State::new(false);
    state.set_streamlines(true);
    let z = state.scene_domain().center().z;
    let lines = state.streamlines_snapshot(&state.sample());
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .all(|line| (line.a[2] - z).abs() < 1e-5 && (line.b[2] - z).abs() < 1e-5)
    );
}

#[test]
fn committed_positive_point_charge_draws_outward_streamlines() {
    use vector_field_explorer::source_scene::{FieldMode, SourceKindTag};
    let mut state = State::new(true);
    state.set_formula("0, 0, -1".into());
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = vector_field_explorer::source_scene::SourceDisplay::Electric;
    scene.softening = 1.0;
    scene
        .add(SourceKindTag::PointCharge.default_source())
        .unwrap();
    state.set_source_scene(scene);
    state.set_streamlines(true);
    state.apply_generated_seeds(&[Vec3::splat(0.5)]).unwrap();
    let lines = state.snapshot().lines;
    assert!(!lines.is_empty());
    assert_eq!(
        state.scene_flow().eval(Vec3::ONE, 7.0),
        Some(Vec3::splat(0.125))
    );
    let line = lines
        .iter()
        .find(|line| Vec3::from_slice(&line.a) == Vec3::splat(0.5))
        .unwrap();
    let tangent = Vec3::from_slice(&line.b) - Vec3::from_slice(&line.a);
    assert!(tangent.normalize().dot(Vec3::ONE.normalize()) > 0.999);
}

#[test]
fn committed_charge_edit_reverses_the_explicit_x_plane_flow() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::ui::sources_panel::SourcesPanelState;
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    let mut charge = SourceKindTag::PointCharge.default_source();
    charge.center = glam::DVec3::splat(-1.0);
    scene.add(charge).unwrap();
    state.set_source_scene(scene);
    state.set_streamlines(true);
    state.set_mode(false);
    assert!(
        state.snapshot().lines.is_empty(),
        "2D requires an enabled plane"
    );
    state.set_mode(true);
    state.set_plane_enabled(true);
    state.set_plane_axis(PlaneAxis::X);
    state.set_mode(false);
    let frame = state.plane_frame().unwrap();
    let point = Vec3::ZERO;
    let world = frame.to_world(point);
    let mut panel = SourcesPanelState::default();
    panel.sync(&state.sources);
    panel.set_center(
        0,
        [
            world.x as f64 - 1.0,
            world.y as f64 - 1.0,
            world.z as f64 - 1.0,
        ],
    );
    assert!(panel.commit(0, &mut state).is_none());
    // X-plane basis is (-Z, Y); the equal-component field loses X.
    let expected = Vec3::new(-0.125, 0.125, 0.0);
    panel.set_strength(0, -1.0);
    assert!((state.scene_flow().eval(point, 0.0).unwrap() - expected).length() < 1e-6);
    assert!(panel.commit(0, &mut state).is_none());
    assert!((state.scene_flow().eval(point, 99.0).unwrap() + expected).length() < 1e-6);
    let lines = state.snapshot().lines;
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .all(|line| line.a[2] == 0.0 && line.b[2] == 0.0)
    );
}

#[test]
fn cancelling_charges_preserve_the_residual_electric_field() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Sources);
    let mut scene = state.sources.clone();
    scene.display = SourceDisplay::Electric;
    scene.softening = 1.0;
    for charge in [1e20, 1.0, -1e20] {
        let mut source = SourceKindTag::PointCharge.default_source();
        source.kind = SourceKind::PointCharge { charge };
        scene.add(source).unwrap();
    }
    scene
        .add(SourceKindTag::CurrentLoop.default_source())
        .unwrap();
    let ring = scene
        .add(SourceKindTag::ChargedRing.default_source())
        .unwrap();
    scene.set_enabled(ring, false);
    state.set_source_scene(scene);
    assert_eq!(
        state.scene_flow().eval(Vec3::ONE, 0.0),
        Some(Vec3::splat(0.125))
    );
}
