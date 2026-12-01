//! Issue #97 slice B: persisted plane-wave controls, separate E/B overlays on
//! the shared clock, panel honesty and capture paths.
//!
//! Capture is proven at the `SceneGPU` level: `assemble_viewport_scene` is the
//! exact geometry the GUI, PNG and animation paths consume, so the wave arrows
//! being present there is the device-independent capture assertion. No GPU probe
//! is needed and none is gated here.

use eframe::egui;

use crate::support;

use glam::Vec3;

use vector_field_explorer::VfApp;
use vector_field_explorer::animation_job::AnimationEligibility;
use vector_field_explorer::field_probe::{
    CirculationLoop, GaussianSurface, LoopKind, ProbeField, SurfaceKind, circulation, flux,
};
use vector_field_explorer::layer_style::LayerId;
use vector_field_explorer::maxwell_wave::{MAX_AMPLITUDE, WaveSpec, sample_wave};
use vector_field_explorer::persistence::ViewRecord;
use vector_field_explorer::plane::{PlaneAxis, PlaneView};
use vector_field_explorer::renderer::LineInstanceGPU;
use vector_field_explorer::source_scene::{ELECTRIC_COLOR, FieldMode, MAGNETIC_COLOR};
use vector_field_explorer::sources::FieldFamily;
use vector_field_explorer::ui::maxwell_panel::{
    self, MaxwellPanelState, WAVE_ANIMATION_NOTE, WAVE_NORMALIZED_NOTE, WAVE_SCOPE_NOTE,
    WAVE_STATUS_CLOCK_NOTE, WAVE_SVG_NOTE,
};
use vector_field_explorer::ui::sidebar::Controls;
use vector_field_explorer::viewmodel::{STREAMLINE_MAX_LEN, State};

fn valid_wave() -> WaveSpec {
    WaveSpec {
        amplitude: 1.5,
        wavelength: 2.0,
        direction: Vec3::X,
        polarization: Vec3::Y,
        phase: 0.25,
    }
}

fn wave_state(mode_3d: bool) -> State {
    let mut state = State::new(mode_3d);
    state.set_field_mode(FieldMode::Maxwell);
    state.set_mode(mode_3d);
    assert!(state.set_maxwell_wave(Some(valid_wave())));
    state.refresh_maxwell_sampling();
    state
}

/// The same analytic wave seam the display samples, exposed as a probe field so
/// the test can compute the expected integral independently of the app.
struct WaveProbeField {
    spec: WaveSpec,
    family: FieldFamily,
}

impl ProbeField for WaveProbeField {
    fn eval(&self, point: Vec3, time: f64) -> Option<Vec3> {
        let sample = sample_wave(&self.spec, point, time)?;
        Some(match self.family {
            FieldFamily::Electric => sample.e,
            FieldFamily::Magnetic => sample.b,
        })
    }
}

#[test]
fn wave_state_round_trips_through_the_settings_envelope() {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    let mut spec = valid_wave();
    spec.validate().expect("the sample wave validates");
    assert!(state.set_maxwell_wave(Some(spec)));

    let record = ViewRecord::capture(&state);
    assert_eq!(
        record.maxwell_wave,
        Some(spec),
        "capture carries the validated wave spec"
    );

    let json = serde_json::to_string(&record).expect("the envelope serializes");
    assert!(
        json.contains("\"maxwell_wave\""),
        "the wave is a persisted field: {json}"
    );
    let back: ViewRecord = serde_json::from_str(&json).expect("the envelope deserializes");
    assert_eq!(back.maxwell_wave, Some(spec));

    let mut restored = State::new(false);
    back.restore(&mut restored, &mut Controls::new());
    assert_eq!(restored.field_mode, FieldMode::Maxwell);
    assert_eq!(restored.maxwell_wave(), Some(spec));
    assert!(
        restored.maxwell_wave_error.is_none(),
        "a valid stored wave restores without an error"
    );
}

#[test]
fn invalid_stored_wave_is_dropped_on_restore_without_dirtying() {
    let record: ViewRecord = serde_json::from_str(
        r#"{
            "maxwell_wave": {
                "amplitude": 2000000.0,
                "wavelength": 2.0,
                "direction": [1.0, 0.0, 0.0],
                "polarization": [0.0, 1.0, 0.0],
                "phase": 0.0
            }
        }"#,
    )
    .expect("the record decodes");

    let mut state = State::new(false);
    state.dirty = false;
    record.restore_maxwell_wave(&mut state);

    assert_eq!(
        state.maxwell_wave(),
        None,
        "an invalid stored wave is dropped, not clamped"
    );
    assert!(!state.dirty, "restore must not dirty the first scene");
    assert!(state.maxwell_wave_error.is_none());
}

#[test]
fn set_wave_is_a_noop_for_an_equal_spec_and_dirties_once_on_change() {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.dirty = false;

    assert!(state.set_maxwell_wave(Some(valid_wave())));
    let stored = state.maxwell_wave().expect("wave enabled");
    assert!(state.dirty, "a changed wave dirties the scene once");
    assert!(state.maxwell_wave_error.is_none());

    state.dirty = false;
    assert!(!state.set_maxwell_wave(Some(stored)));
    assert!(!state.dirty, "an equal spec is a no-op");
    assert!(state.maxwell_wave_error.is_none());

    // Validation repairs non-unit axes; the setter still accepts the spec.
    let mut unnormalized = valid_wave();
    unnormalized.direction = Vec3::new(0.0, 3.0, 0.0);
    unnormalized.polarization = Vec3::new(2.0, 2.0, 0.0);
    assert!(state.set_maxwell_wave(Some(unnormalized)));
    let repaired = state.maxwell_wave().expect("repaired wave");
    assert!((repaired.direction.length() - 1.0).abs() <= 1e-5);
    assert!((repaired.polarization.length() - 1.0).abs() <= 1e-5);
    assert!(repaired.polarization.dot(repaired.direction).abs() <= 1e-5);

    let mut invalid = valid_wave();
    invalid.amplitude = MAX_AMPLITUDE * 2.0;
    assert!(!state.set_maxwell_wave(Some(invalid)));
    assert_eq!(state.maxwell_wave(), Some(repaired));
    let error = state
        .maxwell_wave_error
        .as_deref()
        .expect("the rejected value reports its slice A message");
    assert!(error.contains("amplitude"), "{error}");
}

#[test]
fn wave_sampling_emits_separate_electric_and_magnetic_arrow_sets() {
    let state = wave_state(true);
    let wave = state
        .maxwell_wave_sampling
        .as_ref()
        .expect("wave arrows sampled");
    assert!(
        !wave.electric.is_empty(),
        "the electric set is emitted separately"
    );
    assert!(
        !wave.magnetic.is_empty(),
        "the magnetic set is emitted separately"
    );
    assert!(
        wave.electric
            .iter()
            .all(|arrow| arrow.color == ELECTRIC_COLOR),
        "E keeps the electric-family colour"
    );
    assert!(
        wave.magnetic
            .iter()
            .all(|arrow| arrow.color == MAGNETIC_COLOR),
        "B keeps the magnetic-family colour"
    );
    assert!(
        state.maxwell_sampling.is_none(),
        "the case sampling is not mixed into the wave"
    );

    let first = &wave.electric[0];
    let sample = sample_wave(&valid_wave(), first.position, 0.0);
    assert!(
        sample.is_some(),
        "the emitted arrows come from slice A samples"
    );
}

#[test]
fn wave_arrows_follow_the_clock_and_freeze_when_paused() {
    let mut app = VfApp::new();
    app.state.set_field_mode(FieldMode::Maxwell);
    assert!(app.state.set_maxwell_wave(Some(valid_wave())));
    app.test_harness().advance_simulation();
    let first = app
        .state
        .maxwell_wave_sampling
        .clone()
        .expect("sampled while playing");

    app.test_harness()
        .advance_clock(vector_field_explorer::sim_clock::MAX_STEP);
    app.test_harness().advance_simulation();
    let second = app
        .state
        .maxwell_wave_sampling
        .clone()
        .expect("sampled after the clock moved");
    assert_ne!(
        first, second,
        "the same sampling grid changes with state.time"
    );

    app.clock.set_playing(false);
    let paused = app.state.maxwell_wave_sampling.clone();
    app.test_harness()
        .advance_clock(vector_field_explorer::sim_clock::MAX_STEP);
    app.test_harness().advance_simulation();
    assert_eq!(
        app.state.maxwell_wave_sampling, paused,
        "a paused clock freezes the wave arrows"
    );
    assert!(app.state.has_time_dependent_consumer());
}

#[test]
fn wave_arrows_skip_non_finite_samples() {
    let mut state = wave_state(false);
    state.time = f32::NAN;
    state.refresh_maxwell_sampling();

    let wave = state
        .maxwell_wave_sampling
        .as_ref()
        .expect("a wave sampling pass exists even when every sample is rejected");
    assert!(
        wave.electric.is_empty() && wave.magnetic.is_empty(),
        "non-finite time draws no arrows instead of NaN"
    );
    for arrow in wave.electric.iter().chain(&wave.magnetic) {
        assert!(arrow.position.is_finite());
        assert!(arrow.dir.is_finite());
        assert!(arrow.mag.is_finite());
    }
}

#[test]
fn wave_panel_shows_validation_messages_and_equation_statuses() {
    let ctx = context();
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    assert!(state.set_maxwell_wave(Some(valid_wave())));
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);
    panel.wave_open = true;

    let out = panel_frame(&ctx, 1200.0, 900.0, &mut state, &mut panel);
    let texts = painted_texts(&out).join("\n");
    for needle in [
        WAVE_SCOPE_NOTE,
        WAVE_NORMALIZED_NOTE,
        WAVE_STATUS_CLOCK_NOTE,
        WAVE_SVG_NOTE,
        WAVE_ANIMATION_NOTE,
        "Gauss's law for electricity: Analytic",
        "Gauss's law for magnetism: Analytic",
        "Faraday's law of induction: Analytic",
        "Ampere-Maxwell law: Unsupported (j)",
    ] {
        assert!(
            texts.contains(needle),
            "the panel is missing {needle:?}: {texts}"
        );
    }
    assert!(
        texts.to_lowercase().contains("source-free"),
        "Ampere-Maxwell's source-free limit is stated"
    );

    panel.wave = Some(WaveSpec {
        amplitude: MAX_AMPLITUDE * 2.0,
        ..valid_wave()
    });
    assert!(!panel.commit_wave(&mut state));
    let out = panel_frame(&ctx, 1200.0, 900.0, &mut state, &mut panel);
    let texts = painted_texts(&out).join("\n");
    assert!(
        texts.contains("amplitude must be finite and within +/-1000000"),
        "the slice A validation message is shown verbatim: {texts}"
    );
}

#[test]
fn wave_capture_includes_the_arrows() {
    let mut app = VfApp::new();
    app.state.set_field_mode(FieldMode::Maxwell);
    app.state.set_mode(true);
    assert!(app.state.set_maxwell_wave(Some(valid_wave())));
    app.test_harness().advance_simulation();

    let scene = app.test_harness().test_assemble_viewport_scene();
    let wave = app
        .state
        .maxwell_wave_sampling
        .as_ref()
        .expect("wave sampling");
    assert_eq!(wave.magnetic[0].color, MAGNETIC_COLOR);
    assert_eq!(wave.electric[0].color, ELECTRIC_COLOR);
    assert_eq!(
        scene.arrows.len(),
        wave.electric.len() + wave.magnetic.len(),
        "the GPU scene carries both fixed-family arrow sets for captures"
    );
    assert!(
        scene
            .arrows
            .iter()
            .any(|arrow| arrow.color[..3] == rgb(ELECTRIC_COLOR)),
        "the PNG/GUI scene includes the electric arrows"
    );
    assert!(
        scene
            .arrows
            .iter()
            .any(|arrow| arrow.color[..3] == rgb(MAGNETIC_COLOR)),
        "the PNG/GUI scene includes the magnetic arrows"
    );
}

#[test]
fn enabling_a_wave_clears_a_stale_case_error() {
    let mut app = VfApp::new();
    app.state.set_field_mode(FieldMode::Maxwell);
    app.state.maxwell_error = Some("stale Conductor2D BEM failure".to_owned());

    assert!(app.state.set_maxwell_wave(Some(valid_wave())));
    app.state.refresh_maxwell_sampling();

    assert!(
        app.state.maxwell_wave_sampling.is_some(),
        "the wave arrows are drawn"
    );
    assert!(
        app.state.maxwell_error.is_none(),
        "a case error from before the wave is not kept as the wave's error"
    );
    assert_eq!(
        app.test_harness().maxwell_sampling_error(),
        None,
        "the stale case error is not readable while the wave is active"
    );
}

#[test]
fn re_enabling_the_wave_restores_the_last_spec() {
    let mut panel = MaxwellPanelState::default();
    let mut spec = valid_wave();
    spec.amplitude = 2.5;
    spec.wavelength = 3.5;
    spec.phase = 0.75;
    spec.direction = Vec3::Z;
    spec.polarization = Vec3::X;
    panel.wave = Some(spec);

    panel.set_wave_enabled(false);
    assert!(panel.wave.is_none(), "unchecking disables the wave");

    panel.set_wave_enabled(true);
    assert_eq!(
        panel.wave,
        Some(spec),
        "re-enabling restores the last amplitude, wavelength, phase and axes"
    );
}

#[test]
fn disabling_the_wave_restores_the_case_sampling() {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.refresh_maxwell_sampling();
    let baseline = state
        .maxwell_sampling
        .as_ref()
        .expect("the default case samples")
        .arrows
        .clone();

    assert!(state.set_maxwell_wave(Some(valid_wave())));
    state.refresh_maxwell_sampling();
    assert!(state.maxwell_sampling.is_none());
    assert!(state.maxwell_wave_sampling.is_some());

    assert!(state.set_maxwell_wave(None));
    state.refresh_maxwell_sampling();
    assert!(state.maxwell_wave_sampling.is_none());
    assert_eq!(
        state
            .maxwell_sampling
            .as_ref()
            .expect("case sampling")
            .arrows,
        baseline,
        "disabling the wave restores the exact case sampling"
    );
}

#[test]
fn wave_display_routes_surface_and_loop_probes_to_the_wave_field() {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    // The default electric canonical case is the hidden field. A probe routed
    // to the case would still resolve, so only a direct comparison with the
    // wave sample distinguishes the two displays.
    assert!(state.set_maxwell_wave(Some(valid_wave())));
    state.time = 0.37;
    state.set_probe_family(FieldFamily::Electric);

    let surface = GaussianSurface {
        kind: SurfaceKind::Sphere,
        center: Vec3::new(0.2, -0.1, 0.05),
        axis: Vec3::Z,
        size: Vec3::splat(1.4),
        segments: 24,
    };
    let loop_ = CirculationLoop {
        kind: LoopKind::Circle,
        center: Vec3::new(-0.15, 0.25, 0.0),
        axis: Vec3::Z,
        size: Vec3::splat(1.6),
        segments: 24,
    };
    state.add_probe_surface(surface).expect("valid surface");
    state.add_probe_loop(loop_).expect("valid loop");
    state.refresh_probe_reports(true);

    let time = f64::from(state.time);
    let wave = WaveProbeField {
        spec: valid_wave(),
        family: FieldFamily::Electric,
    };
    let expected_surface = flux(&wave, &surface, FieldFamily::Electric, time);
    let expected_loop = circulation(&wave, &loop_, FieldFamily::Electric, time);
    assert!(matches!(
        expected_surface.status,
        vector_field_explorer::field_probe::IntegralStatus::Estimate { .. }
    ));
    assert!(matches!(
        expected_loop.status,
        vector_field_explorer::field_probe::IntegralStatus::Estimate { .. }
    ));

    let actual_surface = state
        .probe_surface_report(0)
        .expect("the visible refresh built a surface report")
        .clone();
    let actual_loop = state
        .probe_loop_report(0)
        .expect("the visible refresh built a loop report")
        .clone();
    assert_eq!(actual_surface.family, FieldFamily::Electric);
    assert_eq!(actual_loop.family, FieldFamily::Electric);
    assert_eq!(
        actual_surface.status, expected_surface.status,
        "the flux must come from the displayed wave, not the hidden case"
    );
    assert_eq!(actual_surface.samples, expected_surface.samples);
    assert_eq!(
        actual_loop.status, expected_loop.status,
        "the circulation must come from the displayed wave, not the hidden case"
    );
    assert_eq!(actual_loop.samples, expected_loop.samples);

    // Two displayed phases in one ordinary probe-cache bucket, then a wave
    // edit at fixed time. Neither geometry nor selected family changes.
    state.time = 0.39;
    let mut previous = actual_loop.status;
    for phase in [valid_wave().phase, 1.25] {
        let spec = WaveSpec {
            phase,
            ..valid_wave()
        };
        state.set_maxwell_wave(Some(spec));
        state.refresh_probe_reports(true);
        let field = WaveProbeField {
            spec,
            family: FieldFamily::Electric,
        };
        let expected = circulation(&field, &loop_, field.family, f64::from(state.time)).status;
        assert_ne!(expected, previous);
        assert_eq!(state.probe_loop_report(0).unwrap().status, expected);
        previous = expected;
    }
    state.set_maxwell_wave(Some(valid_wave()));
    state.time = time as f32;
    // The magnetic family is displayed too and uses the same wave evaluator.
    state.set_probe_family(FieldFamily::Magnetic);
    state.refresh_probe_reports(true);
    let magnetic_wave = WaveProbeField {
        spec: valid_wave(),
        family: FieldFamily::Magnetic,
    };
    let expected_magnetic = flux(&magnetic_wave, &surface, FieldFamily::Magnetic, time);
    assert_eq!(
        state
            .probe_surface_report(0)
            .expect("a magnetic report exists")
            .status,
        expected_magnetic.status
    );
}

#[test]
fn wave_panel_never_promises_an_unsupported_animation_export() {
    assert!(
        !WAVE_SVG_NOTE.to_lowercase().contains("animations include"),
        "the capture note must not promise animation export"
    );
    assert!(
        WAVE_ANIMATION_NOTE.contains("unavailable"),
        "the wave panel names animation export as unavailable: {WAVE_ANIMATION_NOTE}"
    );

    let state = wave_state(true);
    let eligibility = AnimationEligibility::from_state(&state);
    assert!(
        !eligibility.allowed,
        "Maxwell animation export is disabled rather than promised"
    );
    assert!(eligibility.reason.is_some());
}

/// The exact wave the streamline slice checks: +X propagation, +Y
/// polarization, wavelength 2 (so t = 1 reverses the sampled phase at x = 0).
fn streamline_wave() -> WaveSpec {
    WaveSpec {
        amplitude: 2.0,
        wavelength: 2.0,
        direction: Vec3::X,
        polarization: Vec3::Y,
        phase: 0.0,
    }
}

/// A plane at X = 0, where E points along local +v and B along local -u.
fn x_plane_wave_state() -> State {
    let mut state = State::new(true);
    state.set_field_mode(FieldMode::Maxwell);
    state.set_mode(false);
    assert!(state.set_maxwell_wave(Some(streamline_wave())));
    let grid = state.plane_grid();
    assert!(grid.x >= 3, "the slice needs a middle x sample");
    assert!(state.set_plane(PlaneView {
        enabled: true,
        axis: PlaneAxis::X,
        index: grid.x / 2,
    }));
    state.time = 0.0;
    state.refresh_maxwell_sampling();
    state
}

/// Segments the selected family adds over the Off baseline. The Maxwell branch
/// appends the overlay after the unchanged case outline.
fn added_lines(state: &State) -> Vec<LineInstanceGPU> {
    let mut off = state.clone();
    off.set_maxwell_streamline_family(None);
    let baseline = off.snapshot().lines;
    state
        .snapshot()
        .lines
        .iter()
        .skip(baseline.len())
        .copied()
        .collect()
}

fn start(line: &LineInstanceGPU) -> Vec3 {
    Vec3::new(line.a[0], line.a[1], line.a[2])
}

fn end(line: &LineInstanceGPU) -> Vec3 {
    Vec3::new(line.b[0], line.b[1], line.b[2])
}

/// Lines are GPU pods without `PartialEq`; compare their geometry and paint.
fn line_key(line: &LineInstanceGPU) -> ([f32; 4], [f32; 4], [f32; 4]) {
    (line.a, line.b, line.color)
}

fn arrow_key(
    arrow: &vector_field_explorer::renderer::ArrowInstanceGPU,
) -> ([f32; 4], [f32; 4], [f32; 4]) {
    (arrow.origin, arrow.dir_len, arrow.color)
}

fn parallel(a: Vec3, b: Vec3) -> bool {
    let aligned = a.normalize().dot(b.normalize()).abs();
    aligned.is_finite() && aligned > 0.98
}

#[test]
fn maxwell_wave_streamlines_follow_the_selected_family_and_clock() {
    let mut state = x_plane_wave_state();
    let frame = state.plane_frame().expect("an active x plane");
    let spec = streamline_wave();
    let baseline = state.snapshot().lines.clone();
    assert!(
        added_lines(&state).is_empty(),
        "Off draws no overlay over the outline baseline"
    );
    // A dormant Formula parallel to Y + Z must never supply the traced vector.
    assert!(state.set_formula("(0,1,1)".to_owned()));
    let dormant = frame.project(Vec3::new(0.0, 1.0, 1.0));

    for (family, color) in [
        (FieldFamily::Electric, ELECTRIC_COLOR),
        (FieldFamily::Magnetic, MAGNETIC_COLOR),
    ] {
        assert!(state.set_maxwell_streamline_family(Some(family)));
        let lines = added_lines(&state);
        assert!(!lines.is_empty(), "the selected family draws overlay lines");
        for line in &lines {
            let a = start(line);
            let b = end(line);
            assert!(
                a.is_finite() && b.is_finite(),
                "overlay segments stay finite"
            );
            assert_ne!(a, b, "overlay segments have positive length");
            let sample = sample_wave(&spec, frame.to_world(a), f64::from(state.time))
                .expect("an analytic sample at the segment start");
            let analytic = frame.project(match family {
                FieldFamily::Electric => sample.e,
                FieldFamily::Magnetic => sample.b,
            });
            assert!(
                parallel(b - a, analytic),
                "segments follow the selected family's projected analytic sample"
            );
            assert!(
                !parallel(b - a, dormant),
                "the dormant Formula must not supply the traced direction"
            );
            assert_eq!(
                line.color[..3],
                rgb(color),
                "the overlay uses the selected family's fixed arrow RGB"
            );
        }
        assert_eq!(
            state.snapshot().lines.len(),
            baseline.len() + lines.len(),
            "both arrow families and the outline stay in the scene"
        );
    }

    // At t = 1 the wavelength-2 wave has flipped sign at x = 0, so every
    // directed segment reverses relative to t = 0.
    assert!(state.set_maxwell_streamline_family(Some(FieldFamily::Electric)));
    let before = added_lines(&state);
    let arrows_before = state.snapshot().arrows.clone();
    assert!(!before.is_empty());
    state.time = 1.0;
    state.refresh_maxwell_sampling();
    let after = added_lines(&state);
    let arrows_after = state.snapshot().arrows.clone();
    assert_eq!(
        after.len(),
        before.len(),
        "the same seeds trace at the new clock"
    );
    assert_eq!(arrows_after.len(), arrows_before.len());
    for (first, later) in arrows_before.iter().zip(arrows_after.iter()) {
        let direction = |arrow: &vector_field_explorer::renderer::ArrowInstanceGPU| {
            Vec3::new(arrow.dir_len[0], arrow.dir_len[1], arrow.dir_len[2])
        };
        assert!(
            direction(first)
                .normalize()
                .dot(direction(later).normalize())
                < -0.98,
            "the displayed wave arrows reverse at the same clock as the trace"
        );
    }
    for (first, later) in before.iter().zip(&after) {
        assert!(
            (start(first) - end(first))
                .normalize()
                .dot((end(later) - start(later)).normalize())
                > 0.98,
            "the trace reverses with the arrow clock"
        );
    }

    // Maxwell rejects the Formula click-seed route even when clicks are enabled.
    assert!(state.set_streamlines(true));
    state.set_seed_mode(vector_field_explorer::viewmodel::StreamlineSeedMode::Click);
    let click = frame.to_world(Vec3::new(0.25, -0.25, 0.0));
    assert!(
        state
            .click_streamlines_snapshot((0.0, 1.0), std::slice::from_ref(&click))
            .is_empty(),
        "a click plants no Formula-seeded geometry in Maxwell"
    );
}

#[test]
fn maxwell_wave_streamlines_require_a_committed_wave_and_plane() {
    let mut state = x_plane_wave_state();
    assert!(added_lines(&state).is_empty());
    assert!(state.set_maxwell_streamline_family(Some(FieldFamily::Electric)));
    assert!(
        !added_lines(&state).is_empty(),
        "a committed wave on a plane traces"
    );

    // Static Maxwell cases and a disabled wave have no field to trace.
    assert!(state.set_maxwell_wave(None));
    state.refresh_maxwell_sampling();
    assert!(
        added_lines(&state).is_empty(),
        "static Maxwell cases have no lines"
    );

    assert!(state.set_maxwell_wave(Some(streamline_wave())));
    state.refresh_maxwell_sampling();

    // Full 3D has no active plane frame.
    let plane = state.plane;
    assert!(state.set_mode(true));
    assert!(
        added_lines(&state).is_empty(),
        "full 3D has no plane to trace"
    );
    assert!(state.set_mode(false));
    assert_eq!(state.plane, plane);

    // A family pointing straight out of the selected plane has no direction.
    let grid = state.plane_grid();
    assert!(state.set_plane(PlaneView {
        enabled: true,
        axis: PlaneAxis::Y,
        index: grid.y / 2,
    }));
    assert!(
        added_lines(&state).is_empty(),
        "E is normal to a Y plane and cannot be traced there"
    );
    assert!(state.set_plane(plane));

    // Zero amplitude and a non-finite clock are unavailable too.
    let zero = WaveSpec {
        amplitude: 0.0,
        ..streamline_wave()
    };
    assert!(state.set_maxwell_wave(Some(zero)));
    state.refresh_maxwell_sampling();
    assert!(
        added_lines(&state).is_empty(),
        "a zero field has no in-plane direction"
    );
    assert!(state.set_maxwell_wave(Some(streamline_wave())));
    state.refresh_maxwell_sampling();
    state.time = f32::NAN;
    assert!(
        added_lines(&state).is_empty(),
        "non-finite time draws no lines"
    );
    state.time = 0.0;

    // Repeated snapshots are deterministic and bounded by 16 seeds times the
    // existing point budget; stored seed settings never change.
    let seeds_before = (
        state.seed_mode,
        state.streamline_count,
        state.seed_layout.clone(),
    );
    let first = added_lines(&state);
    for _ in 0..3 {
        assert_eq!(
            added_lines(&state).iter().map(line_key).collect::<Vec<_>>(),
            first.iter().map(line_key).collect::<Vec<_>>(),
            "automatic seeds are deterministic"
        );
    }
    assert!(
        first.len() <= 16 * (STREAMLINE_MAX_LEN - 1),
        "the overlay respects the 4x4 seed grid and point budget"
    );
    assert_eq!(
        (
            state.seed_mode,
            state.streamline_count,
            state.seed_layout.clone()
        ),
        seeds_before,
        "the overlay never edits stored seed settings"
    );

    // Flow width/opacity change only the overlay, not the existing arrows.
    let arrows_before = state.snapshot().arrows.clone();
    let lines_before = first.clone();
    // `LayerId::Flow` is index 1 in `LayerStyles::layers` (layer_style.rs).
    assert_eq!(LayerId::Flow, LayerId::ALL[1]);
    state.layer_styles.layers[1] = vector_field_explorer::layer_style::LayerOverride {
        width: Some(2.0),
        opacity: Some(0.5),
        ..Default::default()
    };
    let arrows_after = state.snapshot().arrows.clone();
    let lines_after = added_lines(&state);
    assert_eq!(
        arrows_before.iter().map(arrow_key).collect::<Vec<_>>(),
        arrows_after.iter().map(arrow_key).collect::<Vec<_>>(),
        "arrow sets are untouched by Flow style"
    );
    assert!(!lines_after.is_empty());
    assert!(
        lines_after
            .iter()
            .all(|line| line.b[3] > lines_before[0].b[3]),
        "Flow width reaches the overlay"
    );
    assert!(
        lines_after
            .iter()
            .all(|line| (line.color[3] - 0.5).abs() < 1e-6),
        "Flow opacity reaches the overlay"
    );
}

fn panel_frame_with_events(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    state: &mut State,
    panel: &mut MaxwellPanelState,
    events: Vec<egui::Event>,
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
        |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = maxwell_panel::show(ui, panel, state, false);
            });
        },
    );
    output.textures_delta.clear();
    output
}

fn widget_rects(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    let Some(update) = output.platform_output.accesskit_update.as_ref() else {
        return Vec::new();
    };
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            let text = node
                .label()
                .or_else(|| node.value())
                .unwrap_or_default()
                .to_owned();
            Some((
                text,
                egui::Rect::from_min_max(
                    egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                    egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                ),
            ))
        })
        .collect()
}

/// Press and release the widget whose AccessKit label matches `label`.
fn click_label(ctx: &egui::Context, state: &mut State, panel: &mut MaxwellPanelState, label: &str) {
    let out = panel_frame(ctx, 1200.0, 1800.0, state, panel);
    let pos = widget_rects(&out)
        .into_iter()
        .find(|(text, _)| text == label)
        .map(|(_, rect)| rect.center())
        .unwrap_or_else(|| panic!("no widget labelled {label:?}"));
    let pointer = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    panel_frame_with_events(ctx, 1200.0, 1800.0, state, panel, vec![pointer(true)]);
    panel_frame_with_events(ctx, 1200.0, 1800.0, state, panel, vec![pointer(false)]);
}

#[test]
fn maxwell_wave_panel_selects_the_visible_streamline_family() {
    let ctx = context();
    let mut state = x_plane_wave_state();
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);
    panel.wave_open = true;
    let spec = state.maxwell_wave().expect("a committed wave");

    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    for note in [
        "Instantaneous field lines: they follow the arrow clock between frames but hold time fixed through each trace, using the normalized c = 1 wave, the current plane and 4 x 4 automatic seeds. Click seeds and seed settings are not used.",
        "Field lines are off.",
        "Enable plane wave",
    ] {
        assert!(texts.contains(note), "the panel explains {note:?}: {texts}");
    }
    assert!(
        state.maxwell_streamline_family().is_none(),
        "Off is the default"
    );
    assert!(added_lines(&state).is_empty());
    assert!(
        widget_rects(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel))
            .iter()
            .any(|(text, _)| text == "Electric (E)"),
        "the panel offers the Electric (E) choice"
    );

    // Drive the panel itself: enable the wave, choose E, then B, then Off.
    assert!(state.set_maxwell_wave(None));
    state.refresh_maxwell_sampling();
    panel.sync_from(&state);
    panel.wave_open = true;
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines need an enabled plane wave"),
        "{texts}"
    );
    assert!(
        !texts.contains("Electric (E) unavailable"),
        "a prerequisite shared by both families is reported without a family label: {texts}"
    );
    click_label(&ctx, &mut state, &mut panel, "Electric (E)");
    assert!(
        state.maxwell_streamline_family().is_none(),
        "unavailable controls cannot store a selection"
    );
    // The panel's remembered spec is the one the user had before disabling.
    panel.last_wave = Some(spec);
    click_label(&ctx, &mut state, &mut panel, "Enable plane wave");
    assert_eq!(
        state.maxwell_wave(),
        Some(spec),
        "the panel commits the wave"
    );
    click_label(&ctx, &mut state, &mut panel, "Electric (E)");
    assert_eq!(
        state.maxwell_streamline_family(),
        Some(FieldFamily::Electric)
    );
    let electric = added_lines(&state);
    assert!(!electric.is_empty(), "E paints traced lines");
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines are tracing the electric family on the active plane."),
        "{texts}"
    );

    click_label(&ctx, &mut state, &mut panel, "Magnetic (B)");
    assert_eq!(
        state.maxwell_streamline_family(),
        Some(FieldFamily::Magnetic)
    );
    let magnetic = added_lines(&state);
    assert!(!magnetic.is_empty(), "B paints traced lines");
    assert_ne!(
        electric[0].color[..3],
        magnetic[0].color[..3],
        "E and B draw distinct family colours"
    );
    assert_eq!(
        state.maxwell_wave(),
        Some(spec),
        "family changes never commit an edit"
    );

    // Rotating the plane makes the selected E family normal to the slice.
    let original_plane = state.plane;
    let grid = state.plane_grid();
    click_label(&ctx, &mut state, &mut panel, "Electric (E)");
    assert!(state.set_plane(PlaneView {
        enabled: true,
        axis: PlaneAxis::Y,
        index: grid.y / 2,
    }));
    assert!(
        added_lines(&state).is_empty(),
        "a normal family cannot be traced"
    );
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines unavailable: this family produces no traceable segment"),
        "the panel explains why the trace is unavailable: {texts}"
    );
    click_label(&ctx, &mut state, &mut panel, "Off");
    assert!(state.maxwell_streamline_family().is_none());
    assert!(added_lines(&state).is_empty());
    click_label(&ctx, &mut state, &mut panel, "Electric (E)");
    assert!(
        state.maxwell_streamline_family().is_none(),
        "an unavailable family cannot be reselected"
    );
    click_label(&ctx, &mut state, &mut panel, "Magnetic (B)");
    assert_eq!(
        state.maxwell_streamline_family(),
        Some(FieldFamily::Magnetic),
        "a usable family remains selectable while E is normal to the plane"
    );
    assert!(!added_lines(&state).is_empty());
    click_label(&ctx, &mut state, &mut panel, "Off");
    assert!(state.maxwell_streamline_family().is_none());
    assert!(added_lines(&state).is_empty());
    assert!(state.set_plane(original_plane));
    click_label(&ctx, &mut state, &mut panel, "Electric (E)");
    assert_eq!(
        added_lines(&state).len(),
        electric.len(),
        "restore the experiment"
    );

    // Return to Off and keep the committed wave exactly as it started.
    click_label(&ctx, &mut state, &mut panel, "Off");
    assert!(state.maxwell_streamline_family().is_none());
    assert!(added_lines(&state).is_empty());
    assert_eq!(state.maxwell_wave(), Some(spec));
    assert_eq!(state.plane, original_plane);
}

#[test]
fn maxwell_wave_panel_names_each_unavailable_streamline_prerequisite() {
    let ctx = context();
    let mut state = x_plane_wave_state();
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);
    panel.wave_open = true;
    assert!(state.set_maxwell_streamline_family(Some(FieldFamily::Electric)));

    assert!(state.set_maxwell_wave(None));
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines need an enabled plane wave"),
        "{texts}"
    );

    let mut zero = streamline_wave();
    zero.amplitude = 0.0;
    assert!(state.set_maxwell_wave(Some(zero)));
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines unavailable: the committed wave has zero amplitude."),
        "{texts}"
    );

    let mut small = streamline_wave();
    small.amplitude = 1.0e-4;
    assert!(state.set_maxwell_wave(Some(small)));
    assert!(
        !added_lines(&state).is_empty(),
        "small nonzero amplitude still traces"
    );
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines are tracing the electric family on the active plane."),
        "{texts}"
    );

    assert!(state.set_maxwell_wave(Some(streamline_wave())));
    state.time = f32::NAN;
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines unavailable: the clock time is not finite."),
        "{texts}"
    );

    state.time = 0.0;
    state.set_mode(true);
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines need an active plane slice"),
        "{texts}"
    );
}

#[test]
fn maxwell_wave_panel_matches_traces_when_an_in_plane_extent_collapses() {
    let ctx = context();
    let mut state = x_plane_wave_state();
    let mut panel = MaxwellPanelState::default();
    panel.sync_from(&state);
    panel.wave_open = true;
    assert!(state.set_maxwell_streamline_family(Some(FieldFamily::Electric)));
    let original_domain = state.domain;
    assert!(state.set_domain(
        Vec3::new(original_domain.min.x, 0.0, original_domain.min.z),
        Vec3::new(original_domain.max.x, 0.0, original_domain.max.z),
    ));

    assert!(added_lines(&state).is_empty());
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(
        texts.contains("Field lines unavailable: this family produces no traceable segment"),
        "the panel matches the empty E snapshot: {texts}"
    );

    click_label(&ctx, &mut state, &mut panel, "Magnetic (B)");
    assert_eq!(
        state.maxwell_streamline_family(),
        Some(FieldFamily::Magnetic)
    );
    assert!(
        !added_lines(&state).is_empty(),
        "B can advance along the open extent"
    );
    click_label(&ctx, &mut state, &mut panel, "Electric (E)");
    assert_eq!(
        state.maxwell_streamline_family(),
        Some(FieldFamily::Magnetic),
        "E stays disabled while its in-plane extent is collapsed"
    );
    let texts =
        painted_texts(&panel_frame(&ctx, 1200.0, 1800.0, &mut state, &mut panel)).join("\n");
    assert!(texts.contains("tracing the magnetic family"), "{texts}");

    assert!(state.set_domain(original_domain.min, original_domain.max));
    click_label(&ctx, &mut state, &mut panel, "Electric (E)");
    assert_eq!(
        state.maxwell_streamline_family(),
        Some(FieldFamily::Electric),
        "restoring the domain makes E selectable again"
    );
    assert!(
        !added_lines(&state).is_empty(),
        "restoring the extent restores E"
    );
}

fn rgb(color: [u8; 3]) -> [f32; 3] {
    [
        color[0] as f32 / 255.0,
        color[1] as f32 / 255.0,
        color[2] as f32 / 255.0,
    ]
}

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

fn context() -> egui::Context {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    ctx
}

fn panel_frame(
    ctx: &egui::Context,
    width: f32,
    height: f32,
    state: &mut State,
    panel: &mut MaxwellPanelState,
) -> egui::FullOutput {
    panel_frame_with_events(ctx, width, height, state, panel, Vec::new())
}
