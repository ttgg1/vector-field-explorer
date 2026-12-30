//! Issue #287: the active formula shown as typeset math in a floating,
//! movable panel over the vector-field view.
//!
//! The tests drive the shipped seams: the formula bar editor stays the input
//! surface, `cas_tex::linear_to_tex` + `math_view::paint_tex_or_linear` do the
//! typesetting, `viewport_panel::show` owns dragging/clamping, and every
//! assertion goes through the app's normal UI entry point.

use eframe::egui::{self, vec2};
use glam::DVec3;

use crate::support;

use vector_field_explorer::material::{
    material_assumptions, material_field, MaterialCase, MaterialError, MaterialScene,
    MATERIAL_INTERFACE_WARNING,
};
use vector_field_explorer::maxwell::{
    maxwell_assumptions, maxwell_field, MaxwellCase, MaxwellError, MaxwellScene,
    MAXWELL_BEM_PENDING_WARNING,
};
use vector_field_explorer::maxwell_wave::{plane_wave_formula, WaveFamily, WaveSpec};
use vector_field_explorer::parameters::{Parameter, ParameterSet};
use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceEntry, SourceScene};
use vector_field_explorer::sources::{
    AccuracyRequest, EvalOptions, Evaluator, FamilyResult, Source, SourceKind, SourceSet,
    WorkLimits,
};
use vector_field_explorer::ui::formula_typeset_panel::{
    composed_formula, toggle_button, FormulaTypesetPanelState, TOGGLE_HIDE, TOGGLE_SHOW,
};
use vector_field_explorer::ui::sidebar::domain_summary;
use vector_field_explorer::viewmodel::State;
use vector_field_explorer::VfApp;

const VIEWPORT: egui::Rect =
    egui::Rect::from_min_max(egui::pos2(12.0, 72.0), egui::pos2(1252.0, 932.0));

fn context() -> egui::Context {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    ctx
}

fn frame_at(
    ctx: &egui::Context,
    size: egui::Vec2,
    events: Vec<egui::Event>,
    draw: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        draw,
    );
    out.textures_delta.clear();
    out
}

fn app_output(
    ctx: &egui::Context,
    app: &mut VfApp,
    size: egui::Vec2,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut native = eframe::Frame::_new_kittest();
    frame_at(ctx, size, events, |ui| {
        eframe::App::ui(app, ui, &mut native)
    })
}

fn app_idle(ctx: &egui::Context, app: &mut VfApp, size: egui::Vec2, frames: usize) {
    for _ in 0..frames {
        let _ = app_output(ctx, app, size, Vec::new());
    }
}

fn equation_output(
    ctx: &egui::Context,
    panel: &mut FormulaTypesetPanelState,
    state: &State,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<String>) {
    equation_output_in(ctx, panel, state, vec2(1280.0, 1000.0), VIEWPORT, events)
}

fn equation_output_in(
    ctx: &egui::Context,
    panel: &mut FormulaTypesetPanelState,
    state: &State,
    size: egui::Vec2,
    viewport: egui::Rect,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, Option<String>) {
    let mut action = None;
    let mut draw = |ui: &mut egui::Ui, action: &mut Option<String>| {
        *action = vector_field_explorer::ui::formula_typeset_panel::show(
            ui.ctx(),
            viewport,
            panel,
            &state.formula,
            state,
        )
        .inner;
    };
    let out = frame_at(ctx, size, events, |ui| draw(ui, &mut action));
    let out = if action.is_none() {
        frame_at(ctx, size, Vec::new(), |ui| draw(ui, &mut action))
    } else {
        out
    };
    (out, action)
}

fn click_equation_action(
    ctx: &egui::Context,
    panel: &mut FormulaTypesetPanelState,
    state: &State,
    label: &str,
) -> String {
    let (out, _) = equation_output(ctx, panel, state, Vec::new());
    let pos = node_rect(&out, label)
        .unwrap_or_else(|| panic!("missing {label}: {:?}", texts(&out)))
        .center();
    let _ = equation_output(ctx, panel, state, vec![egui::Event::PointerMoved(pos)]);
    let (_, _) = equation_output(
        ctx,
        panel,
        state,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    equation_output(
        ctx,
        panel,
        state,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )
    .1
    .expect("equation action returns its Formula")
}

#[test]
fn committed_maxwell_wave_offers_separate_live_e_and_b_formula_actions() {
    let ctx = context();
    let mut panel = FormulaTypesetPanelState::default();
    let mut state = State::new(false);
    state.set_field_mode(FieldMode::Maxwell);
    let mut wave = WaveSpec {
        amplitude: 1.25,
        wavelength: 2.5,
        direction: glam::Vec3::new(1.0, 2.0, 0.5),
        polarization: glam::Vec3::new(1.0, -0.2, 0.0),
        phase: 0.3,
    };
    wave.validate().unwrap();
    state.set_maxwell_wave(Some(wave));

    let (out, _) = equation_output(&ctx, &mut panel, &state, Vec::new());
    let labels = texts(&out).join(" ");
    assert!(
        labels.contains("c = 1"),
        "normalized teaching units are stated: {labels}"
    );
    assert!(
        node_rect(&out, "Use E as Formula").is_some(),
        "E action is distinct"
    );
    assert!(
        node_rect(&out, "Use B as Formula").is_some(),
        "B action is distinct"
    );

    let electric = click_equation_action(&ctx, &mut panel, &state, "Use E as Formula");
    let magnetic = click_equation_action(&ctx, &mut panel, &state, "Use B as Formula");
    assert_eq!(
        electric,
        plane_wave_formula(&wave, WaveFamily::Electric).unwrap()
    );
    assert_eq!(
        magnetic,
        plane_wave_formula(&wave, WaveFamily::Magnetic).unwrap()
    );
    assert_ne!(electric, magnetic, "families remain separate");
}

fn static_maxwell_state(scene: MaxwellScene, mode_3d: bool) -> State {
    let mut state = State::new(mode_3d);
    state.set_field_mode(FieldMode::Maxwell);
    state.set_maxwell_scene(scene);
    state
}

fn static_maxwell_labels(state: &State) -> (egui::FullOutput, Option<String>) {
    let ctx = context();
    let mut panel = FormulaTypesetPanelState::default();
    equation_output(&ctx, &mut panel, state, Vec::new())
}

struct StaticMaxwellCase {
    scene: MaxwellScene,
    family: &'static str,
    fragments: Vec<String>,
}

#[test]
fn static_maxwell_panel_shows_live_equation_family_parameters_and_regions() {
    let cases = vec![
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::ParallelPlates,
                e0: 2.5,
                separation: 0.8,
                ..MaxwellScene::default()
            },
            family: "E",
            fragments: vec![
                "Live parameters: E0 = 2.5, d = 0.8".into(),
                "E = 2.5 z-hat for |z| < d/2 = 0.4".into(),
                "E = 0 for |z| > d/2".into(),
            ],
        },
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::CoaxialElectric,
                e0: 3.0,
                radius: 0.5,
                outer_radius: 1.75,
                ..MaxwellScene::default()
            },
            family: "E",
            fragments: vec![
                "Live parameters: E0 = 3, a = 0.5, b = 1.75".into(),
                "E = 3 (0.5/rho) rho-hat for 0.5 < rho < 1.75".into(),
                "E = 0 elsewhere".into(),
            ],
        },
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::CoaxialMagnetic,
                b0: 4.0,
                radius: 0.75,
                outer_radius: 2.25,
                ..MaxwellScene::default()
            },
            family: "B",
            fragments: vec![
                "Live parameters: B0 = 4, a = 0.75, b = 2.25".into(),
                "B = 4 (0.75/rho) phi-hat for 0.75 < rho < 2.25".into(),
                "B = 0 elsewhere".into(),
            ],
        },
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::HollowSphere,
                e0: 1.5,
                radius: 1.2,
                ..MaxwellScene::default()
            },
            family: "E",
            fragments: vec![
                "Live parameters: E0 = 1.5, R = 1.2".into(),
                "E = 1.5 (1.2/r)^2 r-hat for r > 1.2".into(),
                "E = 0 for r < 1.2".into(),
            ],
        },
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::InfiniteWire,
                b0: 2.0,
                radius: 0.4,
                ..MaxwellScene::default()
            },
            family: "B",
            fragments: vec![
                "Live parameters: B0 = 2, a = 0.4".into(),
                "B = 2 (0.4/rho) phi-hat for rho > 0.4".into(),
                "B = 0 for rho < 0.4".into(),
            ],
        },
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::Solenoid,
                b0: 5.0,
                radius: 0.6,
                ..MaxwellScene::default()
            },
            family: "B",
            fragments: vec![
                "Live parameters: B0 = 5, R = 0.6".into(),
                "B = 5 z-hat for rho < 0.6".into(),
                "B = 0 for rho > 0.6".into(),
            ],
        },
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::ImageSphere,
                e0: 1.75,
                radius: 0.9,
                ..MaxwellScene::default()
            },
            family: "E",
            fragments: vec![
                "Live parameters: E0 = 1.75, R = 0.9".into(),
                "E_r = 1.75 (1 + 2(0.9/r)^3) cos(theta) for r > 0.9".into(),
                "E_theta = 1.75 ((0.9/r)^3 - 1) sin(theta) for r > 0.9".into(),
                "E = 0 for r < 0.9".into(),
            ],
        },
        StaticMaxwellCase {
            scene: MaxwellScene {
                case: MaxwellCase::ImagePlane,
                charge: 2.0,
                charge_height: 0.7,
                ..MaxwellScene::default()
            },
            family: "E",
            fragments: vec![
                "Live parameters: q = 2, h = 0.7".into(),
                "E(r) = 2[(r - 0.7 z-hat)/|r - 0.7 z-hat|^3 - (r + 0.7 z-hat)/|r + 0.7 z-hat|^3] for z > 0".into(),
                "E = 0 for z <= 0".into(),
                "Grounded infinite plane with image charge -2; normalized Coulomb units 1/(4*pi*epsilon0) = 1.".into(),
                "The real charge at (0, 0, 0.7) is a singularity: the evaluator reports it as unavailable.".into(),
            ],
        },
    ];

    for case in cases {
        let state = static_maxwell_state(case.scene.clone(), false);
        let (out, action) = static_maxwell_labels(&state);
        let labels = texts(&out).join(" ");
        assert!(
            labels.contains(&format!("Active family: {}", case.family)),
            "{} names its active family: {labels}",
            case.scene.case as u8
        );
        assert!(
            labels.contains("Normalized teaching units"),
            "normalized units are stated: {labels}"
        );
        assert!(
            labels.contains(maxwell_assumptions(&case.scene)),
            "public assumptions are shown: {labels}"
        );
        for fragment in &case.fragments {
            assert!(
                labels.contains(fragment),
                "missing {fragment:?} for {:?}: {labels}",
                case.scene.case
            );
        }
        assert!(
            labels.contains("Formula transfer unavailable"),
            "static transfer refusal is explained: {labels}"
        );
        assert!(
            labels.contains("3D parent field"),
            "the 2D view discloses projection: {labels}"
        );
        assert!(
            node_rect(&out, "Use E as Formula").is_none(),
            "static cases offer no E transfer"
        );
        assert!(
            node_rect(&out, "Use B as Formula").is_none(),
            "static cases offer no B transfer"
        );
        assert!(action.is_none());
    }
}

#[test]
fn static_maxwell_panel_tracks_live_parameter_edits() {
    let mut scene = MaxwellScene {
        case: MaxwellCase::ParallelPlates,
        e0: 1.0,
        separation: 1.0,
        ..MaxwellScene::default()
    };
    let mut state = static_maxwell_state(scene.clone(), false);
    let (out, _) = static_maxwell_labels(&state);
    let labels = texts(&out).join(" ");
    assert!(labels.contains("Live parameters: E0 = 1, d = 1"));
    assert!(labels.contains("E = 1 z-hat for |z| < d/2 = 0.5"));

    scene.e0 = 3.25;
    scene.separation = 1.4;
    assert!(state.set_maxwell_scene(scene.clone()));
    let (out, _) = static_maxwell_labels(&state);
    let labels = texts(&out).join(" ");
    assert!(labels.contains("Live parameters: E0 = 3.25, d = 1.4"));
    assert!(labels.contains("E = 3.25 z-hat for |z| < d/2 = 0.7"));
    assert!(!labels.contains("E = 1 z-hat for |z| < d/2 = 0.5"));
}

#[test]
fn static_maxwell_panel_omits_projection_note_in_a_3d_view() {
    let scene = MaxwellScene {
        case: MaxwellCase::ParallelPlates,
        ..MaxwellScene::default()
    };
    let state = static_maxwell_state(scene, true);
    assert!(state.is_3d());
    let (out, _) = static_maxwell_labels(&state);
    let labels = texts(&out).join(" ");
    assert!(
        !labels.contains("3D parent field"),
        "no 2D projection: {labels}"
    );
}

#[test]
fn static_maxwell_boundaries_match_the_public_analytic_field() {
    let plates = MaxwellScene {
        case: MaxwellCase::ParallelPlates,
        e0: 2.5,
        separation: 1.0,
        ..MaxwellScene::default()
    };
    assert_eq!(
        maxwell_field(&plates, glam::Vec3::new(0.0, 0.0, 0.2)).unwrap(),
        glam::Vec3::new(0.0, 0.0, 2.5)
    );
    assert_eq!(
        maxwell_field(&plates, glam::Vec3::new(0.0, 0.0, 0.75)).unwrap(),
        glam::Vec3::ZERO
    );
    assert!(matches!(
        maxwell_field(&plates, glam::Vec3::new(0.0, 0.0, 0.5)),
        Err(MaxwellError::Unsupported(_))
    ));

    let coaxial_e = MaxwellScene {
        case: MaxwellCase::CoaxialElectric,
        e0: 3.0,
        radius: 0.5,
        outer_radius: 1.5,
        ..MaxwellScene::default()
    };
    assert!(
        (maxwell_field(&coaxial_e, glam::Vec3::new(0.75, 0.0, 0.0)).unwrap()
            - glam::Vec3::new(2.0, 0.0, 0.0))
        .length()
            < 1e-6
    );
    assert_eq!(
        maxwell_field(&coaxial_e, glam::Vec3::new(2.0, 0.0, 0.0)).unwrap(),
        glam::Vec3::ZERO
    );
    assert!(matches!(
        maxwell_field(&coaxial_e, glam::Vec3::new(0.5, 0.0, 0.0)),
        Err(MaxwellError::Unsupported(_))
    ));

    let coaxial_b = MaxwellScene {
        case: MaxwellCase::CoaxialMagnetic,
        b0: 4.0,
        radius: 0.75,
        outer_radius: 1.75,
        ..MaxwellScene::default()
    };
    assert!(
        (maxwell_field(&coaxial_b, glam::Vec3::new(1.0, 0.0, 0.0)).unwrap()
            - glam::Vec3::new(0.0, 3.0, 0.0))
        .length()
            < 1e-6
    );
    assert_eq!(
        maxwell_field(&coaxial_b, glam::Vec3::new(2.0, 0.0, 0.0)).unwrap(),
        glam::Vec3::ZERO
    );
    assert!(matches!(
        maxwell_field(&coaxial_b, glam::Vec3::new(1.75, 0.0, 0.0)),
        Err(MaxwellError::Unsupported(_))
    ));

    let sphere = MaxwellScene {
        case: MaxwellCase::HollowSphere,
        e0: 1.5,
        radius: 1.0,
        ..MaxwellScene::default()
    };
    assert!(
        (maxwell_field(&sphere, glam::Vec3::new(2.0, 0.0, 0.0)).unwrap()
            - glam::Vec3::new(0.375, 0.0, 0.0))
        .length()
            < 1e-6
    );
    assert_eq!(
        maxwell_field(&sphere, glam::Vec3::new(0.5, 0.0, 0.0)).unwrap(),
        glam::Vec3::ZERO
    );
    assert!(matches!(
        maxwell_field(&sphere, glam::Vec3::new(1.0, 0.0, 0.0)),
        Err(MaxwellError::Unsupported(_))
    ));

    let wire = MaxwellScene {
        case: MaxwellCase::InfiniteWire,
        b0: 2.0,
        radius: 0.5,
        ..MaxwellScene::default()
    };
    assert!(
        (maxwell_field(&wire, glam::Vec3::new(2.0, 0.0, 0.0)).unwrap()
            - glam::Vec3::new(0.0, 0.5, 0.0))
        .length()
            < 1e-6
    );
    assert_eq!(
        maxwell_field(&wire, glam::Vec3::new(0.2, 0.0, 0.0)).unwrap(),
        glam::Vec3::ZERO
    );
    assert!(matches!(
        maxwell_field(&wire, glam::Vec3::new(0.5, 0.0, 0.0)),
        Err(MaxwellError::Unsupported(_))
    ));

    let solenoid = MaxwellScene {
        case: MaxwellCase::Solenoid,
        b0: 5.0,
        radius: 0.5,
        ..MaxwellScene::default()
    };
    assert_eq!(
        maxwell_field(&solenoid, glam::Vec3::new(0.3, 0.0, 0.0)).unwrap(),
        glam::Vec3::new(0.0, 0.0, 5.0)
    );
    assert_eq!(
        maxwell_field(&solenoid, glam::Vec3::new(1.0, 0.0, 0.0)).unwrap(),
        glam::Vec3::ZERO
    );
    assert!(matches!(
        maxwell_field(&solenoid, glam::Vec3::new(0.5, 0.0, 0.0)),
        Err(MaxwellError::Unsupported(_))
    ));

    let image_sphere = MaxwellScene {
        case: MaxwellCase::ImageSphere,
        e0: 1.75,
        radius: 1.0,
        ..MaxwellScene::default()
    };
    let outside = maxwell_field(&image_sphere, glam::Vec3::new(0.0, 0.0, 2.0)).unwrap();
    let expected = 1.75 * (1.0 + 2.0 * 1.0_f32.powi(3) / 8.0);
    assert!((outside - glam::Vec3::new(0.0, 0.0, expected)).length() < 1e-6);
    assert_eq!(
        maxwell_field(&image_sphere, glam::Vec3::new(0.5, 0.0, 0.0)).unwrap(),
        glam::Vec3::ZERO
    );
    assert!(matches!(
        maxwell_field(&image_sphere, glam::Vec3::new(1.0, 0.0, 0.0)),
        Err(MaxwellError::Unsupported(_))
    ));

    let image_plane = MaxwellScene {
        case: MaxwellCase::ImagePlane,
        charge: 2.0,
        charge_height: 1.0,
        ..MaxwellScene::default()
    };
    assert_eq!(
        maxwell_field(&image_plane, glam::Vec3::new(0.0, 0.0, -0.1)).unwrap(),
        glam::Vec3::ZERO
    );
    assert_eq!(
        maxwell_field(&image_plane, glam::Vec3::new(0.0, 0.0, 0.0)).unwrap(),
        glam::Vec3::ZERO
    );
    let above = maxwell_field(&image_plane, glam::Vec3::new(0.0, 0.0, 0.5)).unwrap();
    assert!(above.x.abs() < 1e-6 && above.y.abs() < 1e-6);
    assert!(above.z < -1.0);
    assert!(matches!(
        maxwell_field(&image_plane, glam::Vec3::new(0.0, 0.0, 1.0)),
        Err(MaxwellError::Unsupported(_))
    ));
}

#[test]
fn conductor_2d_retains_its_bem_pending_refusal() {
    let scene = MaxwellScene {
        case: MaxwellCase::Conductor2D,
        ..MaxwellScene::default()
    };
    assert!(matches!(
        maxwell_field(&scene, glam::Vec3::new(2.0, 0.0, 0.0)),
        Err(MaxwellError::Unavailable(message)) if message == MAXWELL_BEM_PENDING_WARNING
    ));
    let state = static_maxwell_state(scene, false);
    let (out, action) = static_maxwell_labels(&state);
    let labels = texts(&out).join(" ");
    assert!(labels.contains(MAXWELL_BEM_PENDING_WARNING), "{labels}");
    assert!(labels.contains("Active family: E"), "{labels}");
    assert!(labels.contains("Formula transfer unavailable"), "{labels}");
    assert!(node_rect(&out, "Use E as Formula").is_none());
    assert!(node_rect(&out, "Use B as Formula").is_none());
    assert!(action.is_none());
}

fn materials_state(scene: MaterialScene, mode_3d: bool) -> State {
    let mut state = State::new(mode_3d);
    assert!(state.set_field_mode(FieldMode::Materials));
    state.set_material_scene(scene).unwrap();
    state
}

fn materials_labels(state: &State) -> (egui::FullOutput, Option<String>) {
    let ctx = context();
    let mut panel = FormulaTypesetPanelState::default();
    equation_output(&ctx, &mut panel, state, Vec::new())
}

fn number(value: f64) -> String {
    format!("{value}")
}

fn material_vector_text(value: [f64; 3]) -> String {
    format!(
        "({}, {}, {})",
        number(value[0]),
        number(value[1]),
        number(value[2])
    )
}

fn assert_vec_close(actual: glam::Vec3, expected: glam::Vec3) {
    assert!(
        (actual - expected).length() < 2e-5,
        "expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn materials_panel_shows_committed_case_equation_for_all_four_cases() {
    let sphere_applied = [1.5, -0.5, 0.25];
    let boundary_applied = [1.5, -0.5, 0.25];
    let cases = [
        MaterialScene {
            case: MaterialCase::DielectricSphere,
            background_epsilon_r: 2.0,
            material_epsilon_r: 5.0,
            radius: 1.2,
            applied: sphere_applied,
            ..MaterialScene::default()
        },
        MaterialScene {
            case: MaterialCase::DielectricBoundary,
            background_epsilon_r: 2.0,
            material_epsilon_r: 5.0,
            interface_axis: vector_field_explorer::plane::PlaneAxis::X,
            interface_offset: 0.4,
            applied: boundary_applied,
            ..MaterialScene::default()
        },
        MaterialScene {
            case: MaterialCase::PermeableSphere,
            background_mu_r: 1.5,
            material_mu_r: 3.0,
            radius: 0.8,
            applied: [0.1, 0.2, -0.3],
            ..MaterialScene::default()
        },
        MaterialScene {
            case: MaterialCase::PermeableBoundary,
            background_mu_r: 1.5,
            material_mu_r: 3.0,
            interface_axis: vector_field_explorer::plane::PlaneAxis::Y,
            interface_offset: -0.25,
            applied: [0.1, 0.2, -0.3],
            ..MaterialScene::default()
        },
    ];

    for scene in cases {
        let state = materials_state(scene.clone(), false);
        let (out, action) = materials_labels(&state);
        let labels = texts(&out).join("\n");
        let case = scene.case;
        assert!(
            labels.contains(&format!(
                "Materials case: {}",
                vector_field_explorer::ui::material_panel::case_label(case)
            )),
            "{:?} names its case: {labels}",
            case
        );
        let family = match case {
            MaterialCase::DielectricSphere | MaterialCase::DielectricBoundary => {
                "Active family: E (the material εr drives this case)"
            }
            MaterialCase::PermeableSphere | MaterialCase::PermeableBoundary => {
                "Active family: B (the material μr drives this case)"
            }
        };
        assert!(labels.contains(family), "{case:?} family: {labels}");
        assert!(
            labels.contains(material_assumptions(case)),
            "{case:?} assumptions: {labels}"
        );
        assert!(
            labels.contains("Response = total - applied."),
            "{case:?} response identity: {labels}"
        );
        assert!(
            labels.contains("Samples exactly on the interface are omitted because the analytic field is discontinuous there."),
            "{case:?} exact interface rule: {labels}"
        );
        assert!(
            labels.contains(
                "reports the field as unavailable instead of averaging or interpolating it"
            ),
            "{case:?} unavailable result: {labels}"
        );
        assert!(
            labels.contains("Formula transfer unavailable: Formula cannot preserve this piecewise/interface-discontinuous analytic field or its scale-aware unavailable result at the interface; no approximation is offered."),
            "{case:?} transfer refusal: {labels}"
        );
        assert!(
            !labels.contains("Active equation unavailable for this mode."),
            "{case:?} keeps the generic fallback: {labels}"
        );
        for button in [
            "Open in Formula",
            "Open snapshot in Formula",
            "Use E as Formula",
            "Use B as Formula",
        ] {
            assert!(
                node_rect(&out, button).is_none(),
                "{case:?} must not offer {button:?}"
            );
        }
        assert!(action.is_none());

        match case {
            MaterialCase::DielectricSphere => {
                assert!(
                    labels.contains(&format!(
                        "Applied E0 = {} V/m",
                        material_vector_text(scene.applied)
                    )),
                    "electric applied vector in V/m: {labels}"
                );
                assert!(
                    labels.contains("Background εr = 2, material εr = 5"),
                    "electric driving coefficients: {labels}"
                );
                assert!(labels.contains("R = 1.2, r = |r|, r-hat = r/r"));
                assert!(labels.contains("E = 3 ε_b/(ε_m + 2 ε_b) E0 for r < R"));
                assert!(labels.contains("E = E0 + (3(E0·r-hat)r-hat - E0) beta R^3/r^3 for r > R"));
                let coefficient = 3.0 * 2.0 / (5.0 + 2.0 * 2.0);
                assert!(
                    labels.contains(&format!(
                        "Numeric coefficient 3 ε_b/(ε_m + 2 ε_b) = {}",
                        number(coefficient)
                    )),
                    "numeric electric coefficient: {labels}"
                );
                let beta = (5.0 - 2.0) / (5.0 + 2.0 * 2.0);
                assert!(
                    labels.contains(&format!(
                        "beta = (material - background)/(material + 2 background) = (ε_m - ε_b)/(ε_m + 2 ε_b) = {}",
                        number(beta)
                    )),
                    "electric beta: {labels}"
                );
            }
            MaterialCase::DielectricBoundary => {
                assert!(
                    labels.contains("Applied E0 = (1.5, -0.5, 0.25) V/m"),
                    "{labels}"
                );
                assert!(labels.contains("Background εr = 2, material εr = 5"));
                assert!(labels.contains("n = x-hat, interface offset = 0.4"));
                assert!(labels.contains("E = E0 for n·r < 0.4"));
                assert!(labels.contains("E = (ε_b/ε_m) E_n + E_t for n·r > 0.4"));
                assert!(labels.contains("E_n = (E0·n)n, E_t = E0 - E_n"));
                assert!(labels.contains("Numeric scale ε_b/ε_m = 0.4"));
            }
            MaterialCase::PermeableSphere => {
                assert!(
                    labels.contains("Applied B0 = (0.1, 0.2, -0.3) T"),
                    "magnetic applied vector in T: {labels}"
                );
                assert!(
                    labels.contains("Background μr = 1.5, material μr = 3"),
                    "magnetic driving coefficients: {labels}"
                );
                assert!(labels.contains("R = 0.8, r = |r|, r-hat = r/r"));
                assert!(labels.contains("B = 3 μ_m/(μ_m + 2 μ_b) B0 for r < R"));
                assert!(labels.contains("B = B0 + (3(B0·r-hat)r-hat - B0) beta R^3/r^3 for r > R"));
                let coefficient = 3.0 * 3.0 / (3.0 + 2.0 * 1.5);
                assert!(
                    labels.contains(&format!(
                        "Numeric coefficient 3 μ_m/(μ_m + 2 μ_b) = {}",
                        number(coefficient)
                    )),
                    "numeric magnetic coefficient: {labels}"
                );
                let beta = (3.0 - 1.5) / (3.0 + 2.0 * 1.5);
                assert!(
                    labels.contains(&format!(
                        "beta = (material - background)/(material + 2 background) = (μ_m - μ_b)/(μ_m + 2 μ_b) = {}",
                        number(beta)
                    )),
                    "magnetic beta: {labels}"
                );
            }
            MaterialCase::PermeableBoundary => {
                assert!(labels.contains("Applied B0 = (0.1, 0.2, -0.3) T"));
                assert!(labels.contains("Background μr = 1.5, material μr = 3"));
                assert!(labels.contains("n = y-hat, interface offset = -0.25"));
                assert!(labels.contains("B = B0 for n·r < -0.25"));
                assert!(labels.contains("B = B_n + (μ_m/μ_b) B_t for n·r > -0.25"));
                assert!(labels.contains("B_n = (B0·n)n, B_t = B0 - B_n"));
                assert!(labels.contains("Numeric scale μ_m/μ_b = 2"));
            }
        }
    }
}

#[test]
fn materials_panel_tracks_live_applied_and_coefficient_edits() {
    let mut scene = MaterialScene {
        case: MaterialCase::DielectricSphere,
        background_epsilon_r: 1.0,
        material_epsilon_r: 4.0,
        radius: 1.0,
        applied: [1.0, 0.0, 0.0],
        ..MaterialScene::default()
    };
    let mut state = materials_state(scene.clone(), false);
    let (out, _) = materials_labels(&state);
    let labels = texts(&out).join("\n");
    assert!(labels.contains("Applied E0 = (1, 0, 0) V/m"), "{labels}");
    assert!(labels.contains("Background εr = 1, material εr = 4"));
    assert!(labels.contains("Numeric coefficient 3 ε_b/(ε_m + 2 ε_b) = 0.5"));

    scene.applied = [0.5, -1.25, 2.0];
    scene.background_epsilon_r = 2.0;
    scene.material_epsilon_r = 6.0;
    scene.radius = 2.0;
    state.set_material_scene(scene).unwrap();
    let (out, _) = materials_labels(&state);
    let labels = texts(&out).join("\n");
    assert!(
        labels.contains("Applied E0 = (0.5, -1.25, 2) V/m"),
        "{labels}"
    );
    assert!(labels.contains("Background εr = 2, material εr = 6"));
    assert!(labels.contains("R = 2, r = |r|, r-hat = r/r"));
    assert!(
        labels.contains("Numeric coefficient 3 ε_b/(ε_m + 2 ε_b) = 0.6"),
        "updated live coefficient: {labels}"
    );
    assert!(
        !labels.contains("Numeric coefficient 3 ε_b/(ε_m + 2 ε_b) = 0.5"),
        "old coefficient is gone: {labels}"
    );
    assert!(
        !labels.contains("Applied E0 = (1, 0, 0) V/m"),
        "old applied vector is gone: {labels}"
    );
    assert!(
        !labels.contains("Background εr = 1, material εr = 4"),
        "old coefficients are gone: {labels}"
    );
}

#[test]
fn materials_sphere_panel_agrees_with_the_public_evaluator() {
    let scene = MaterialScene {
        case: MaterialCase::DielectricSphere,
        background_epsilon_r: 2.0,
        material_epsilon_r: 5.0,
        radius: 1.0,
        applied: [0.5, -0.25, 1.0],
        ..MaterialScene::default()
    };
    let state = materials_state(scene.clone(), false);
    let (out, _) = materials_labels(&state);
    let labels = texts(&out).join("\n");

    let coefficient = 3.0 * scene.background_epsilon_r
        / (scene.material_epsilon_r + 2.0 * scene.background_epsilon_r);
    let beta = (scene.material_epsilon_r - scene.background_epsilon_r)
        / (scene.material_epsilon_r + 2.0 * scene.background_epsilon_r);
    assert!(labels.contains(&format!(
        "Numeric coefficient 3 ε_b/(ε_m + 2 ε_b) = {}",
        number(coefficient)
    )));
    assert!(labels.contains(&format!(
        "beta = (material - background)/(material + 2 background) = (ε_m - ε_b)/(ε_m + 2 ε_b) = {}",
        number(beta)
    )));

    let applied = glam::Vec3::new(
        scene.applied[0] as f32,
        scene.applied[1] as f32,
        scene.applied[2] as f32,
    );
    let inside = material_field(&scene, glam::Vec3::new(0.1, 0.2, -0.3)).unwrap();
    assert_vec_close(inside, applied * coefficient as f32);

    let point = DVec3::new(2.0, 1.0, -1.5);
    let expected_outside = {
        let r = point.length();
        let rhat = point / r;
        let dot = DVec3::new(scene.applied[0], scene.applied[1], scene.applied[2]).dot(rhat);
        let applied_d = DVec3::new(scene.applied[0], scene.applied[1], scene.applied[2]);
        applied_d + (3.0 * dot * rhat - applied_d) * (beta * scene.radius.powi(3) / r.powi(3))
    };
    let outside = material_field(
        &scene,
        glam::Vec3::new(point.x as f32, point.y as f32, point.z as f32),
    )
    .unwrap();
    assert_vec_close(
        outside,
        glam::Vec3::new(
            expected_outside.x as f32,
            expected_outside.y as f32,
            expected_outside.z as f32,
        ),
    );

    match material_field(&scene, glam::Vec3::new(scene.radius as f32, 0.0, 0.0)) {
        Err(MaterialError::Unsupported(message)) => {
            assert_eq!(message, MATERIAL_INTERFACE_WARNING)
        }
        other => panic!("expected exact-interface refusal, got {other:?}"),
    }
}

#[test]
fn materials_boundary_panel_agrees_with_the_public_evaluator_on_both_sides() {
    let cases = [
        MaterialScene {
            case: MaterialCase::DielectricBoundary,
            background_epsilon_r: 2.0,
            material_epsilon_r: 5.0,
            interface_axis: vector_field_explorer::plane::PlaneAxis::Z,
            interface_offset: 0.25,
            applied: [1.5, -0.75, 2.0],
            ..MaterialScene::default()
        },
        MaterialScene {
            case: MaterialCase::PermeableBoundary,
            background_mu_r: 1.5,
            material_mu_r: 3.0,
            interface_axis: vector_field_explorer::plane::PlaneAxis::Z,
            interface_offset: -0.25,
            applied: [0.4, 0.8, -1.2],
            ..MaterialScene::default()
        },
    ];

    for scene in cases {
        let state = materials_state(scene.clone(), false);
        let (out, _) = materials_labels(&state);
        let labels = texts(&out).join("\n");
        let applied = glam::Vec3::new(
            scene.applied[0] as f32,
            scene.applied[1] as f32,
            scene.applied[2] as f32,
        );

        match scene.case {
            MaterialCase::DielectricBoundary => {
                assert!(labels.contains("Numeric scale ε_b/ε_m = 0.4"), "{labels}");
                let below = material_field(&scene, glam::Vec3::new(1.0, -0.5, 0.1)).unwrap();
                assert_vec_close(below, applied);
                let above = material_field(&scene, glam::Vec3::new(1.0, -0.5, 1.0)).unwrap();
                assert_vec_close(
                    above,
                    glam::Vec3::new(applied.x, applied.y, applied.z * 0.4),
                );
            }
            MaterialCase::PermeableBoundary => {
                assert!(labels.contains("Numeric scale μ_m/μ_b = 2"), "{labels}");
                let below = material_field(&scene, glam::Vec3::new(1.0, -0.5, -1.0)).unwrap();
                assert_vec_close(below, applied);
                let above = material_field(&scene, glam::Vec3::new(1.0, -0.5, 0.5)).unwrap();
                assert_vec_close(
                    above,
                    glam::Vec3::new(applied.x * 2.0, applied.y * 2.0, applied.z),
                );
            }
            _ => unreachable!(),
        }

        let interface = glam::Vec3::new(0.0, 0.0, scene.interface_offset as f32);
        match material_field(&scene, interface) {
            Err(MaterialError::Unsupported(message)) => {
                assert_eq!(message, MATERIAL_INTERFACE_WARNING)
            }
            other => panic!("expected exact-interface refusal, got {other:?}"),
        }
    }
}

#[test]
fn materials_panel_shows_the_2d_projection_note_only_outside_3d() {
    let scene = MaterialScene::default();
    let two_d = materials_state(scene.clone(), false);
    let (out, _) = materials_labels(&two_d);
    let labels = texts(&out).join("\n");
    assert!(
        labels.contains("This equation describes the 3D parent field; the displayed arrows are its projection onto the selected plane."),
        "2D view discloses the projection: {labels}"
    );

    let three_d = materials_state(scene, true);
    assert!(three_d.is_3d());
    let (out, _) = materials_labels(&three_d);
    let labels = texts(&out).join("\n");
    assert!(
        !labels.contains("This equation describes the 3D parent field"),
        "3D view omits the projection note: {labels}"
    );
}

#[test]
fn compact_materials_panel_scroll_reaches_piecewise_and_no_transfer_content() {
    let ctx = context();
    let state = materials_state(MaterialScene::default(), false);
    let mut panel = FormulaTypesetPanelState {
        open: true,
        ..FormulaTypesetPanelState::default()
    };
    let size = vec2(420.0, 260.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let (initial, _) = equation_output_in(&ctx, &mut panel, &state, size, viewport, Vec::new());
    assert!(
        texts(&initial)
            .join("\n")
            .contains("Materials case: Dielectric sphere"),
        "compact panel starts at the case header: {:?}",
        texts(&initial)
    );
    let close = text_center(&initial, "Close typeset formula")
        .unwrap_or_else(|| panic!("missing compact close button: {:?}", texts(&initial)));
    let wheel_position = egui::pos2(close.x, close.y + 80.0);
    let mut output = initial;
    let mut saw_piecewise = false;
    let mut saw_refusal = false;
    for _ in 0..40 {
        (output, _) = equation_output_in(
            &ctx,
            &mut panel,
            &state,
            size,
            viewport,
            vec![
                egui::Event::PointerMoved(wheel_position),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -180.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        saw_piecewise |= accesskit_has_text(&output, "for r > R");
        saw_refusal |= accesskit_has_text(&output, "Formula transfer unavailable");
        if saw_piecewise && saw_refusal {
            break;
        }
    }
    assert!(
        saw_piecewise,
        "compact scroll did not reach the piecewise region: {:?}",
        texts(&output)
    );
    assert!(
        saw_refusal,
        "compact scroll did not reach the no-transfer refusal: {:?}",
        texts(&output)
    );
    for button in ["Open in Formula", "Use E as Formula", "Use B as Formula"] {
        assert!(
            node_rect(&output, button).is_none(),
            "compact materials panel must not offer {button:?}"
        );
    }
}

fn softened_point_charge_scene() -> SourceScene {
    SourceScene {
        display: SourceDisplay::Electric,
        softening: 0.125,
        entries: vec![
            SourceEntry {
                enabled: true,
                source: Source {
                    center: DVec3::new(-0.25, 0.5, 0.75),
                    axis: DVec3::Z,
                    kind: SourceKind::PointCharge { charge: 1.5 },
                },
            },
            SourceEntry {
                enabled: true,
                source: Source {
                    center: DVec3::new(0.75, -0.5, 0.25),
                    axis: DVec3::Z,
                    kind: SourceKind::PointCharge { charge: -0.4 },
                },
            },
            // Disabled sources do not participate in the displayed field, so the
            // fixed snapshot should be able to omit them safely.
            SourceEntry {
                enabled: false,
                source: Source {
                    center: DVec3::new(0.0, 0.0, 0.0),
                    axis: DVec3::Z,
                    kind: SourceKind::StraightWire { current: 3.0 },
                },
            },
        ],
        ..SourceScene::default()
    }
}

fn softened_straight_wire_scene() -> SourceScene {
    SourceScene {
        display: SourceDisplay::Magnetic,
        softening: 0.2,
        entries: vec![
            SourceEntry {
                enabled: true,
                source: Source {
                    center: DVec3::new(-0.5, 0.25, 0.75),
                    axis: DVec3::new(0.0, 3.0, 4.0),
                    kind: SourceKind::StraightWire { current: 1.5 },
                },
            },
            SourceEntry {
                enabled: true,
                source: Source {
                    center: DVec3::new(0.75, -0.5, -0.25),
                    axis: DVec3::X,
                    kind: SourceKind::StraightWire { current: -0.4 },
                },
            },
            SourceEntry {
                enabled: false,
                source: Source {
                    center: DVec3::ZERO,
                    axis: DVec3::Z,
                    kind: SourceKind::CurrentLoop {
                        current: 3.0,
                        radius: 1.0,
                    },
                },
            },
        ],
        ..SourceScene::default()
    }
}

fn softened_finite_line_scene() -> SourceScene {
    SourceScene {
        display: SourceDisplay::Electric,
        softening: 0.35,
        entries: vec![
            SourceEntry {
                enabled: true,
                source: Source {
                    center: DVec3::new(0.25, -0.5, 0.75),
                    axis: DVec3::new(1.0, 2.0, -1.0),
                    kind: SourceKind::FiniteLineCharge {
                        charge: 1.5,
                        length: 1.2,
                    },
                },
            },
            SourceEntry {
                enabled: true,
                source: Source {
                    center: DVec3::new(-0.75, 0.5, 0.0),
                    axis: DVec3::Y,
                    kind: SourceKind::FiniteLineCharge {
                        charge: -0.6,
                        length: 0.8,
                    },
                },
            },
            SourceEntry {
                enabled: false,
                source: Source {
                    center: DVec3::ZERO,
                    axis: DVec3::Z,
                    kind: SourceKind::PointCharge { charge: 5.0 },
                },
            },
        ],
        ..SourceScene::default()
    }
}

fn softened_charged_ring_scene() -> SourceScene {
    let ring = |center, axis, charge, radius, enabled| SourceEntry {
        source: Source {
            center,
            axis,
            kind: SourceKind::ChargedRing { charge, radius },
        },
        enabled,
    };
    SourceScene {
        display: SourceDisplay::Electric,
        softening: 0.3,
        entries: vec![
            ring(DVec3::new(0.2, -0.3, 0.1), DVec3::Z, 1.7, 1.2, true),
            ring(
                DVec3::new(-0.4, 0.5, 0.2),
                DVec3::new(0.0, 1.0, 1.0).normalize(),
                -0.8,
                0.7,
                true,
            ),
            ring(DVec3::ZERO, DVec3::Z, 20.0, 3.0, false),
        ],
        ..SourceScene::default()
    }
}

fn softened_charged_disc_scene() -> SourceScene {
    let disc = |center, axis, charge, radius, enabled| SourceEntry {
        source: Source {
            center,
            axis,
            kind: SourceKind::ChargedDisc { charge, radius },
        },
        enabled,
    };
    SourceScene {
        display: SourceDisplay::Electric,
        softening: 0.3,
        entries: vec![
            disc(
                DVec3::new(0.2, -0.1, 0.3),
                DVec3::new(0.0, 0.0, 2.0),
                4.0,
                1.5,
                true,
            ),
            disc(DVec3::ZERO, DVec3::X, 20.0, 3.0, false),
        ],
        ..SourceScene::default()
    }
}

fn softened_current_loop_scene() -> SourceScene {
    let loop_source = |center, axis, current, radius, enabled| SourceEntry {
        source: Source {
            center,
            axis,
            kind: SourceKind::CurrentLoop { current, radius },
        },
        enabled,
    };
    SourceScene {
        display: SourceDisplay::Magnetic,
        softening: 0.3,
        entries: vec![
            loop_source(
                DVec3::new(0.2, -0.1, 0.3),
                DVec3::new(0.0, 0.0, 2.0),
                2.5,
                1.5,
                true,
            ),
            loop_source(DVec3::new(-0.4, 0.3, -0.2), DVec3::Y, -0.75, 0.8, true),
            loop_source(DVec3::ZERO, DVec3::X, 20.0, 3.0, false),
        ],
        ..SourceScene::default()
    }
}

fn softened_solenoid_scene() -> SourceScene {
    let solenoid = |center, axis, current, radius, length, turns, enabled| SourceEntry {
        source: Source {
            center,
            axis,
            kind: SourceKind::Solenoid {
                current,
                radius,
                length,
                turns,
            },
        },
        enabled,
    };
    SourceScene {
        display: SourceDisplay::Magnetic,
        softening: 0.3,
        entries: vec![
            solenoid(
                DVec3::new(0.2, -0.1, 0.3),
                DVec3::new(0.0, 0.0, 2.0),
                2.5,
                1.5,
                1.8,
                4,
                true,
            ),
            solenoid(
                DVec3::new(-0.4, 0.3, -0.2),
                DVec3::new(1.0, 2.0, -0.5),
                -0.75,
                0.8,
                1.1,
                3,
                true,
            ),
            solenoid(DVec3::ZERO, DVec3::X, 20.0, 3.0, 2.0, 5, false),
        ],
        ..SourceScene::default()
    }
}

fn softened_solid_sphere_scene() -> SourceScene {
    let sphere = |center, axis, charge, radius, enabled| SourceEntry {
        source: Source {
            center,
            axis,
            kind: SourceKind::SolidSphere { charge, radius },
        },
        enabled,
    };
    SourceScene {
        display: SourceDisplay::Electric,
        softening: 0.3,
        entries: vec![
            sphere(DVec3::new(0.2, -0.1, 0.3), DVec3::Z, 4.0, 1.5, true),
            sphere(
                DVec3::new(-0.4, 0.3, -0.2),
                DVec3::new(1.0, 2.0, -0.5),
                -0.75,
                0.8,
                true,
            ),
            sphere(DVec3::ZERO, DVec3::X, 20.0, 3.0, false),
        ],
        ..SourceScene::default()
    }
}

fn accesskit_has_text(output: &egui::FullOutput, expected: &str) -> bool {
    output
        .platform_output
        .accesskit_update
        .as_ref()
        .is_some_and(|update| {
            update.nodes.iter().any(|(_, node)| {
                [node.label(), node.value()]
                    .into_iter()
                    .flatten()
                    .any(|value| value.contains(expected))
            })
        })
}

#[test]
fn active_softened_charged_discs_show_live_integral_and_explain_formula_limit() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let scene = softened_charged_disc_scene();
    assert!(app.state.set_source_scene(scene.clone()));
    assert!(app.state.set_formula("0, 0, -1".into()));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let dormant_formula = app.state.formula.clone();
    let plane = app.state.plane_frame();
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Electric field from softened charged discs"),
        "the panel names the committed disc model: {shown}"
    );
    assert!(shown.contains("Live committed Sources model"), "{shown}");
    assert!(
        shown.contains("1 enabled discs"),
        "disabled discs are omitted: {shown}"
    );
    assert!(
        shown.contains("Disc 1: Q=4, R=1.5"),
        "committed disc is listed: {shown}"
    );
    assert!(shown.contains("stored axis a=(0, 0, 2)"), "{shown}");
    assert!(shown.contains("n_i is the unit direction"), "{shown}");
    assert!(
        !shown.contains("Disc 2:"),
        "disabled disc is omitted: {shown}"
    );
    assert!(
        shown.contains("Formula editor cannot represent the full bound integral"),
        "{shown}"
    );
    assert!(
        shown.contains("axial"),
        "axial evaluation is identified: {shown}"
    );
    assert!(
        shown.contains("adaptive"),
        "off-axis evaluation is identified: {shown}"
    );
    assert!(
        shown.contains("normalized Coulomb"),
        "unit convention is identified: {shown}"
    );
    assert!(
        shown.contains("projected onto the selected plane"),
        "projection is identified: {shown}"
    );
    assert!(
        shown.contains("Inactive Formula reference\n0, 0, -1"),
        "dormant Formula remains clearly separate from the active equation: {shown}"
    );
    assert_eq!(app.state.formula, dormant_formula);
    assert_eq!(app.state.plane_frame(), plane);
    assert!(node_rect(&out, "Open in Formula").is_none());

    let first_disc = text_center(&out, "Disc 1: Q=4, R=1.5").unwrap();
    let mut scrolled = out;
    for _ in 0..12 {
        scrolled = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(first_disc),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        if accesskit_has_text(&scrolled, "Equation text: E(r)=sum_i Q_i/(pi R_i^2)") {
            break;
        }
    }
    assert!(
        accesskit_has_text(&scrolled, "Equation text: E(r)=sum_i Q_i/(pi R_i^2)"),
        "the typeset integral has a screen-reader-readable equivalent: {:?}",
        texts(&scrolled)
    );

    let mut edited_scene = scene;
    let SourceKind::ChargedDisc { charge, .. } = &mut edited_scene.entries[0].source.kind else {
        unreachable!()
    };
    *charge = 2.4;
    assert!(app.state.set_source_scene(edited_scene));
    let edited = app_output(&ctx, &mut app, size, Vec::new());
    let edited_text = texts(&edited).join("\n");
    assert!(
        edited_text.contains("Disc 1: Q=2.4"),
        "equation panel reflects the latest committed disc parameter: {edited_text}"
    );
    assert_eq!(app.state.formula, dormant_formula);
}

#[test]
fn maximum_charged_disc_list_scroll_reaches_final_integral_row() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let mut scene = softened_charged_disc_scene();
    let source = scene.entries[0].source;
    scene.entries = (0..64)
        .map(|_| SourceEntry {
            source,
            enabled: true,
        })
        .collect();
    assert!(app.state.set_source_scene(scene));
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let initial = app_output(&ctx, &mut app, size, Vec::new());
    let first_disc = text_center(&initial, "Disc 1: Q=4")
        .unwrap_or_else(|| panic!("first disc row should be visible: {:?}", texts(&initial)));
    let mut scrolled = initial;
    for _ in 0..12 {
        scrolled = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(first_disc),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        if text_center(&scrolled, "∑").is_some()
            || text_center(&scrolled, "E(r)=sum_i Q_i/(pi R_i^2)").is_some()
        {
            break;
        }
    }
    let visible = texts(&scrolled).join("\n");
    assert!(
        text_center(&scrolled, "∑").is_some()
            || text_center(&scrolled, "E(r)=sum_i Q_i/(pi R_i^2)").is_some(),
        "scrolling over the disc parameter list reaches the final sum/integral row: {visible}"
    );
}

#[test]
fn charged_disc_equation_reports_mixed_empty_and_non_electric_scenes() {
    let ctx = context();
    let mut mixed = softened_charged_disc_scene();
    mixed.entries.push(SourceEntry {
        source: Source {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            kind: SourceKind::PointCharge { charge: 1.0 },
        },
        enabled: true,
    });
    let empty = SourceScene {
        display: SourceDisplay::Electric,
        ..SourceScene::default()
    };
    let mut reversed_mixed = softened_charged_disc_scene();
    reversed_mixed.entries.push(SourceEntry {
        source: Source {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            kind: SourceKind::PointCharge { charge: 1.0 },
        },
        enabled: true,
    });
    reversed_mixed.entries.swap(0, 2);

    let mut disc_and_wire = softened_charged_disc_scene();
    disc_and_wire.entries.push(SourceEntry {
        source: Source {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            kind: SourceKind::StraightWire { current: 1.0 },
        },
        enabled: true,
    });

    for (scene, expected) in [
        (mixed, "enabled Sources scene is mixed"),
        (reversed_mixed, "enabled Sources scene is mixed"),
        (disc_and_wire, "enabled Sources scene is mixed"),
        (empty, "no enabled sources are displayed"),
        (
            SourceScene {
                display: SourceDisplay::Magnetic,
                ..softened_charged_disc_scene()
            },
            "Formula transfer unavailable",
        ),
        (
            SourceScene {
                display: SourceDisplay::Both,
                ..softened_charged_disc_scene()
            },
            "displays Electric and Magnetic separately",
        ),
    ] {
        let mut state = State::new(false);
        state.set_field_mode(FieldMode::Sources);
        assert!(state.set_source_scene(scene));
        let mut panel = FormulaTypesetPanelState::default();
        let (out, action) = equation_output(&ctx, &mut panel, &state, Vec::new());
        let shown = texts(&out).join("\n");
        assert!(shown.contains(expected), "expected {expected:?}: {shown}");
        assert!(
            action.is_none(),
            "unavailable model must not trigger transfer"
        );
        assert!(node_rect(&out, "Open snapshot in Formula").is_none());
    }
}

#[test]
fn compact_charged_disc_panel_scroll_reaches_accessible_integral() {
    let ctx = context();
    let mut state = State::new(false);
    state.set_field_mode(FieldMode::Sources);
    assert!(state.set_source_scene(softened_charged_disc_scene()));
    let mut panel = FormulaTypesetPanelState {
        open: true,
        ..FormulaTypesetPanelState::default()
    };
    let size = vec2(420.0, 260.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let (initial, _) = equation_output_in(&ctx, &mut panel, &state, size, viewport, Vec::new());
    let close = text_center(&initial, "Close typeset formula")
        .unwrap_or_else(|| panic!("missing compact panel close button: {:?}", texts(&initial)));
    let wheel_position = egui::pos2(close.x, close.y + 80.0);
    let (mut output, _) = equation_output_in(
        &ctx,
        &mut panel,
        &state,
        size,
        viewport,
        vec![
            egui::Event::PointerMoved(wheel_position),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -180.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..8 {
        let accessible = accesskit_has_text(&output, "Equation text: E(r)=sum_i Q_i/(pi R_i^2)");
        if accessible {
            return;
        }
        (output, _) = equation_output_in(
            &ctx,
            &mut panel,
            &state,
            size,
            viewport,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -180.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            }],
        );
    }
    panic!(
        "compact panel scroll did not expose the integral: {:?}",
        texts(&output)
    );
}

#[test]
fn compact_current_loop_panel_scroll_reaches_accessible_integral() {
    let ctx = context();
    let mut scene = softened_current_loop_scene();
    scene.entries.truncate(2);
    scene.entries.push(scene.entries[0].clone());
    scene.entries.push(scene.entries[1].clone());
    let mut state = State::new(false);
    state.set_field_mode(FieldMode::Sources);
    assert!(state.set_source_scene(scene));
    let mut panel = FormulaTypesetPanelState {
        open: true,
        ..FormulaTypesetPanelState::default()
    };
    let size = vec2(420.0, 260.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let (initial, _) = equation_output_in(&ctx, &mut panel, &state, size, viewport, Vec::new());
    assert!(texts(&initial).join("\n").contains("Softening a = 0.3"));
    let close = text_center(&initial, "Close typeset formula")
        .unwrap_or_else(|| panic!("missing compact panel close button: {:?}", texts(&initial)));
    let wheel_position = egui::pos2(close.x, close.y + 80.0);
    let mut output = initial;
    let mut saw_enabled_loop_parameters = false;
    for _ in 0..40 {
        output = equation_output_in(
            &ctx,
            &mut panel,
            &state,
            size,
            viewport,
            vec![
                egui::Event::PointerMoved(wheel_position),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -180.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        )
        .0;
        let visible = texts(&output).join("\n");
        saw_enabled_loop_parameters |= visible.contains("Loop 1: I=2.5, R=1.5")
            && visible.contains("c=(0.2, -0.1, 0.3)")
            && visible.contains("stored axis a=(0, 0, 2)");
    }
    assert!(
        saw_enabled_loop_parameters,
        "compact scrolling exposes the live current, radius, centre, and stored axis: {:?}",
        texts(&output)
    );
    assert!(
        text_center(&output, "Equation text: B(r)=sum_i I_i integral").is_some(),
        "compact multi-loop scrolling reaches the final integral row: {:?}",
        texts(&output)
    );
    assert!(accesskit_has_text(
        &output,
        "Equation text: B(r)=sum_i I_i integral"
    ));
}

#[test]
fn active_softened_solid_spheres_show_live_volume_integral_and_explain_limit() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Sources);
    let scene = softened_solid_sphere_scene();
    assert!(app.state.set_source_scene(scene.clone()));
    let formula = app.state.formula.clone();
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Electric field from softened solid spheres"),
        "the active uniform-volume model is identified: {shown}"
    );
    assert!(shown.contains("2 enabled spheres"), "{shown}");
    assert!(shown.contains("1/(4πε₀) = 1"), "{shown}");
    assert!(shown.contains("rho_i = 3 Q_i/(4 pi R_i^3)"), "{shown}");
    assert!(
        shown.contains("stored orientation axis is unused"),
        "{shown}"
    );
    assert!(shown.contains("surface integral"), "{shown}");
    assert!(shown.contains("paired polar cosine"), "{shown}");
    assert!(shown.contains("bounded adaptive quadrature"), "{shown}");
    assert!(shown.contains("selected plane"), "{shown}");
    assert!(shown.contains("Formula transfer unavailable"), "{shown}");
    assert!(
        !shown.contains("Sphere 3:"),
        "disabled sphere omitted: {shown}"
    );
    assert!(node_rect(&out, "Open snapshot in Formula").is_none());
    assert_eq!(app.state.sources, scene);
    assert_eq!(app.state.formula, formula);

    let wheel_position = text_center(&out, "Live committed Sources model").unwrap();
    let mut scrolled = out;
    let mut enabled_sphere_parameters_seen = false;
    for _ in 0..16 {
        scrolled = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(wheel_position),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        enabled_sphere_parameters_seen |=
            accesskit_has_text(&scrolled, "Sphere 1: Q=4, R=1.5, c=(0.2, -0.1, 0.3)");
        if accesskit_has_text(&scrolled, "Equation text: E(r)=sum_i rho_i integral") {
            break;
        }
    }
    assert!(
        enabled_sphere_parameters_seen,
        "scrolling the equation panel reveals an enabled sphere's live parameters"
    );
    assert!(accesskit_has_text(
        &scrolled,
        "Equation text: E(r)=sum_i rho_i integral_(|x|<=R_i) K_i(r,x) d^3x"
    ));
}

#[test]
fn solid_sphere_equation_refuses_mixed_empty_and_other_display_scenes() {
    let ctx = context();
    let sphere_scene = softened_solid_sphere_scene();
    let sphere = sphere_scene.entries[0].source;
    let point = Source {
        kind: SourceKind::PointCharge { charge: 1.0 },
        ..sphere
    };
    let entry = |source, enabled| SourceEntry { source, enabled };
    let mut mixed = sphere_scene.clone();
    mixed.entries = vec![entry(sphere, true), entry(point, true)];
    let mut reversed = mixed.clone();
    reversed.entries.reverse();
    let mut disabled_only = sphere_scene.clone();
    disabled_only.entries = vec![entry(sphere, false)];
    let mut magnetic = sphere_scene.clone();
    magnetic.display = SourceDisplay::Magnetic;
    let mut both = sphere_scene;
    both.display = SourceDisplay::Both;
    let empty = SourceScene {
        display: SourceDisplay::Electric,
        ..SourceScene::default()
    };

    for (scene, expected) in [
        (mixed, "enabled Sources scene is mixed"),
        (reversed, "enabled Sources scene is mixed"),
        (disabled_only, "no enabled sources are displayed"),
        (empty, "no enabled sources are displayed"),
        (
            magnetic,
            "every enabled Magnetic source must be a softened straight wire",
        ),
        (both, "Sources displays Electric and Magnetic separately"),
    ] {
        let mut state = State::new(false);
        state.set_field_mode(FieldMode::Sources);
        assert!(state.set_source_scene(scene));
        let mut panel = FormulaTypesetPanelState::default();
        let (out, action) = equation_output(&ctx, &mut panel, &state, Vec::new());
        let shown = texts(&out).join("\n");
        assert!(shown.contains(expected), "expected {expected:?}: {shown}");
        assert!(
            action.is_none(),
            "unavailable model must not trigger transfer"
        );
        assert!(node_rect(&out, "Open snapshot in Formula").is_none());
    }
}

#[test]
fn compact_multi_sphere_equation_scroll_reaches_accessible_volume_integral() {
    let ctx = context();
    let mut state = State::new(false);
    state.set_field_mode(FieldMode::Sources);
    assert!(state.set_source_scene(softened_solid_sphere_scene()));
    let mut panel = FormulaTypesetPanelState {
        open: true,
        ..FormulaTypesetPanelState::default()
    };
    let size = vec2(420.0, 260.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let (initial, _) = equation_output_in(&ctx, &mut panel, &state, size, viewport, Vec::new());
    let close = text_center(&initial, "Close typeset formula").unwrap();
    let wheel_position = egui::pos2(close.x, close.y + 80.0);
    let mut output = initial;
    for _ in 0..24 {
        (output, _) = equation_output_in(
            &ctx,
            &mut panel,
            &state,
            size,
            viewport,
            vec![
                egui::Event::PointerMoved(wheel_position),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        if accesskit_has_text(&output, "Equation text: E(r)=sum_i rho_i integral") {
            break;
        }
    }
    assert!(
        accesskit_has_text(
            &output,
            "Equation text: E(r)=sum_i rho_i integral_(|x|<=R_i) K_i(r,x) d^3x"
        ),
        "compact scroll did not reach the full integral: {:?}",
        texts(&output)
    );
}

fn independent_softened_sphere_volume(source: Source, softening: f64, query: DVec3) -> DVec3 {
    let SourceKind::SolidSphere { charge, radius } = source.kind else {
        panic!("expected a solid sphere")
    };
    let offset = query - source.center;
    let distance = offset.length();
    if distance == 0.0 {
        return DVec3::ZERO;
    }
    // Integrate the volume kernel in spherical coordinates around the sphere
    // centre. Azimuth cancels by symmetry; these midpoint sums are independent
    // of the evaluator's surface reduction and polar-cosine quadrature.
    const NR: usize = 192;
    const NMU: usize = 384;
    let mut radial = 0.0;
    for i in 0..NR {
        let u = (i as f64 + 0.5) / NR as f64;
        let s = radius * u;
        let mut polar = 0.0;
        for j in 0..NMU {
            let mu = -1.0 + 2.0 * (j as f64 + 0.5) / NMU as f64;
            let denominator = (distance * distance + s * s + softening * softening
                - 2.0 * distance * s * mu)
                .powf(1.5);
            polar += (distance - s * mu) / denominator;
        }
        radial += u * u * polar * (2.0 / NMU as f64) / NR as f64;
    }
    offset / distance * (1.5 * charge * radial)
}

#[test]
fn solid_sphere_equation_matches_independent_volume_integral_in_any_direction() {
    let scene = softened_solid_sphere_scene();
    let source = scene.entries[0].source;
    let sources = [source];
    let set = SourceSet::new(&sources, &WorkLimits::default(), &|| false).unwrap();
    let options = EvalOptions {
        softening: scene.softening,
        accuracy: AccuracyRequest {
            epsilon: 1e-8,
            ..AccuracyRequest::default()
        },
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    for direction in [DVec3::new(1.0, 0.3, -0.2), DVec3::new(-0.2, 0.6, 1.0)] {
        let query = source.center + direction.normalize() * 2.4;
        let estimate = match evaluator.evaluate(query, &|| false).electric {
            FamilyResult::TargetMet(estimate) => estimate,
            other => panic!("sphere sample should meet requested accuracy: {other:?}"),
        };
        let expected = independent_softened_sphere_volume(source, scene.softening, query);
        assert!(
            (estimate.value - expected).length() < 2e-5,
            "{:?} != {:?}",
            estimate.value,
            expected
        );
    }
    let opposite = Source {
        kind: SourceKind::SolidSphere {
            charge: -4.0,
            radius: 1.5,
        },
        ..source
    };
    let opposite_set = SourceSet::new(&[opposite], &WorkLimits::default(), &|| false).unwrap();
    let mut opposite_eval = Evaluator::new(&opposite_set, options, &|| false).unwrap();
    let query = source.center + DVec3::new(0.7, -0.4, 1.0).normalize() * 2.4;
    let FamilyResult::TargetMet(reversed) = opposite_eval.evaluate(query, &|| false).electric
    else {
        panic!("opposite charge sample should meet requested accuracy");
    };
    let FamilyResult::TargetMet(forward) = evaluator.evaluate(query, &|| false).electric else {
        panic!("positive charge sample should meet requested accuracy");
    };
    assert!((reversed.value + forward.value).length() < 1e-9);
    let rotated = Source {
        axis: DVec3::new(0.1, 0.3, -0.8),
        ..source
    };
    let rotated_set = SourceSet::new(&[rotated], &WorkLimits::default(), &|| false).unwrap();
    let mut rotated_eval = Evaluator::new(&rotated_set, options, &|| false).unwrap();
    let FamilyResult::TargetMet(rotated_field) = rotated_eval.evaluate(query, &|| false).electric
    else {
        panic!("rotated-axis sphere sample should meet requested accuracy");
    };
    assert!((rotated_field.value - forward.value).length() < 1e-10);
    let center = evaluator.evaluate(source.center, &|| false).electric;
    let FamilyResult::TargetMet(center) = center else {
        panic!("centre is exactly available")
    };
    assert_eq!(center.value, DVec3::ZERO);
}

#[test]
fn solid_sphere_evaluator_superposes_and_is_order_independent() {
    let scene = softened_solid_sphere_scene();
    let enabled = scene
        .entries
        .iter()
        .filter(|entry| entry.enabled)
        .map(|entry| entry.source)
        .collect::<Vec<_>>();
    let mut reversed = enabled.clone();
    reversed.reverse();
    let make_evaluator = |sources: &[Source]| {
        let set = SourceSet::new(sources, &WorkLimits::default(), &|| false).unwrap();
        Evaluator::new(
            &set,
            EvalOptions {
                softening: scene.softening,
                accuracy: AccuracyRequest {
                    epsilon: 1e-8,
                    ..AccuracyRequest::default()
                },
                ..EvalOptions::default()
            },
            &|| false,
        )
        .unwrap()
    };
    let query = DVec3::new(2.1, -1.7, 0.9);
    let mut combined = make_evaluator(&enabled);
    let mut reordered = make_evaluator(&reversed);
    let value = |evaluator: &mut Evaluator| match evaluator.evaluate(query, &|| false).electric {
        FamilyResult::TargetMet(estimate) => estimate.value,
        other => panic!("expected a converged sphere field: {other:?}"),
    };
    let total = value(&mut combined);
    let reordered_total = value(&mut reordered);
    let mut parts = DVec3::ZERO;
    for source in &enabled {
        parts += independent_softened_sphere_volume(*source, scene.softening, query);
    }
    assert!((total - reordered_total).length() < 1e-10);
    assert!((total - parts).length() < 5e-5, "{total:?} != {parts:?}");
}

#[test]
fn active_softened_current_loops_show_live_integral_and_explain_formula_limit() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Sources);
    let scene = softened_current_loop_scene();
    assert!(app.state.set_source_scene(scene.clone()));
    let formula = app.state.formula.clone();
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Magnetic field from softened current loops"),
        "the active Magnetic model is identified: {shown}"
    );
    assert!(shown.contains("2 enabled loops"), "{shown}");
    assert!(
        shown.contains("Normalized magnetic units use μ₀/(4π) = 1"),
        "{shown}"
    );
    assert!(shown.contains("e_i,2 = n_i × e_i,1"), "{shown}");
    assert!(shown.contains("delta_i <= 1/8"), "{shown}");
    assert!(shown.contains("bounded adaptive quadrature"), "{shown}");
    assert!(shown.contains("plane"), "{shown}");
    assert!(shown.contains("Formula transfer unavailable"), "{shown}");
    assert!(!shown.contains("Loop 3:"), "disabled loop omitted: {shown}");
    assert!(node_rect(&out, "Open snapshot in Formula").is_none());
    assert_eq!(app.state.sources, scene);
    assert_eq!(app.state.formula, formula);

    let visible_equation = text_center(&out, "Live committed Sources model").unwrap();
    let wheel_position = visible_equation;
    let mut scrolled = out;
    for _ in 0..12 {
        scrolled = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(wheel_position),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        if accesskit_has_text(&scrolled, "Equation text: B(r)=sum_i I_i integral") {
            break;
        }
    }
    assert!(
        accesskit_has_text(&scrolled, "Equation text: B(r)=sum_i I_i integral"),
        "the rendered magnetic equation has a screen-reader equivalent: {:?}",
        texts(&scrolled)
    );
    assert_eq!(app.state.sources, scene);
    assert_eq!(app.state.formula, formula);
}

#[test]
fn active_softened_solenoids_show_the_live_continuous_winding_integral() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_field_mode(FieldMode::Sources);
    let scene = softened_solenoid_scene();
    assert!(app.state.set_source_scene(scene.clone()));
    let formula = app.state.formula.clone();
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Magnetic field from softened finite solenoids"),
        "the active Magnetic winding model is identified: {shown}"
    );
    assert!(shown.contains("2 enabled solenoids"), "{shown}");
    assert!(shown.contains("μ₀/(4π) = 1"), "{shown}");
    assert!(
        shown.contains("continuous winding approximation"),
        "{shown}"
    );
    assert!(shown.contains("turn density N_i/L_i"), "{shown}");
    assert!(
        shown.contains("exact for this softened continuous model"),
        "{shown}"
    );
    assert!(shown.contains("axial branch"), "{shown}");
    assert!(
        shown.contains("bounded adaptive azimuth quadrature"),
        "{shown}"
    );
    assert!(shown.contains("selected plane"), "{shown}");
    assert!(
        !shown.contains("Solenoid 3:"),
        "disabled solenoid omitted: {shown}"
    );
    assert!(node_rect(&out, "Open snapshot in Formula").is_none());
    assert_eq!(app.state.sources, scene);
    assert_eq!(app.state.formula, formula);

    let wheel_position = text_center(&out, "Live committed Sources model").unwrap();
    let mut formula_limit_visible = accesskit_has_text(&out, "Formula transfer unavailable");
    let mut scrolled = out;
    let mut first_parameters_visible = false;
    let mut second_parameters_visible = false;
    let mut disabled_solenoid_visible = false;
    for _ in 0..16 {
        scrolled = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(wheel_position),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        first_parameters_visible |= accesskit_has_text(
            &scrolled,
            "Solenoid 1: I=2.5, R=1.5, L=1.8, N=4, c=(0.2, -0.1, 0.3), stored axis a=(0, 0, 2)",
        );
        second_parameters_visible |= accesskit_has_text(
            &scrolled,
            "Solenoid 2: I=-0.75, R=0.8, L=1.1, N=3, c=(-0.4, 0.3, -0.2), stored axis a=(1, 2, -0.5)",
        );
        disabled_solenoid_visible |= accesskit_has_text(&scrolled, "Solenoid 3:");
        formula_limit_visible |= accesskit_has_text(&scrolled, "Formula transfer unavailable");
        if accesskit_has_text(&scrolled, "Equation text: B(r)=sum_i") {
            break;
        }
    }
    assert!(
        first_parameters_visible,
        "scrolling reveals the first winding row"
    );
    assert!(
        second_parameters_visible,
        "scrolling reveals the second winding row"
    );
    assert!(!disabled_solenoid_visible, "disabled winding is omitted");
    assert!(
        formula_limit_visible,
        "the panel explains why Formula transfer is unavailable"
    );
    assert!(
        accesskit_has_text(
            &scrolled,
            "Equation text: B(r)=sum_i (N_i I_i R_i/L_i) integral_(-L_i/2)^(L_i/2) integral_0^(2*pi) K_i(r,z,phi) dphi dz",
        ),
        "the displayed integral has an accessible equivalent: {:?}",
        texts(&scrolled)
    );
    assert_eq!(app.state.sources, scene);
    assert_eq!(app.state.formula, formula);
}

#[test]
fn compact_solenoid_equation_scroll_reaches_accessible_integral() {
    let ctx = context();
    let mut state = State::new(false);
    state.set_field_mode(FieldMode::Sources);
    assert!(state.set_source_scene(softened_solenoid_scene()));
    let mut panel = FormulaTypesetPanelState {
        open: true,
        ..FormulaTypesetPanelState::default()
    };
    let size = vec2(420.0, 260.0);
    let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let (initial, _) = equation_output_in(&ctx, &mut panel, &state, size, viewport, Vec::new());
    let close = text_center(&initial, "Close typeset formula").unwrap();
    let wheel_position = egui::pos2(close.x, close.y + 80.0);
    let mut output = initial;
    let mut first_parameters_visible = false;
    let mut second_parameters_visible = false;
    for _ in 0..24 {
        (output, _) = equation_output_in(
            &ctx,
            &mut panel,
            &state,
            size,
            viewport,
            vec![
                egui::Event::PointerMoved(wheel_position),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        first_parameters_visible |= accesskit_has_text(
            &output,
            "Solenoid 1: I=2.5, R=1.5, L=1.8, N=4, c=(0.2, -0.1, 0.3), stored axis a=(0, 0, 2)",
        );
        second_parameters_visible |= accesskit_has_text(
            &output,
            "Solenoid 2: I=-0.75, R=0.8, L=1.1, N=3, c=(-0.4, 0.3, -0.2), stored axis a=(1, 2, -0.5)",
        );
        if accesskit_has_text(&output, "Equation text: B(r)=sum_i") {
            break;
        }
    }
    assert!(
        first_parameters_visible,
        "compact scroll reveals the first live winding row"
    );
    assert!(
        second_parameters_visible,
        "compact scroll reveals the second live winding row"
    );
    assert!(
        accesskit_has_text(
            &output,
            "Equation text: B(r)=sum_i (N_i I_i R_i/L_i) integral_(-L_i/2)^(L_i/2) integral_0^(2*pi) K_i(r,z,phi) dphi dz",
        ),
        "compact scroll did not reach the full integral: {:?}",
        texts(&output)
    );
}

fn independent_softened_solenoid_field(
    source: Source,
    softening: f64,
    point: DVec3,
    z_samples: usize,
    phi_samples: usize,
) -> DVec3 {
    let SourceKind::Solenoid {
        current,
        radius,
        length,
        turns,
    } = source.kind
    else {
        panic!("expected a finite solenoid source")
    };
    let axis = source.axis.normalize();
    let basis_1 = axis.any_orthonormal_vector();
    let basis_2 = axis.cross(basis_1);
    let dz = length / z_samples as f64;
    let dphi = std::f64::consts::TAU / phi_samples as f64;
    let coefficient = f64::from(turns) * current * radius / length * dz * dphi;
    let mut field = DVec3::ZERO;
    for z_index in 0..z_samples {
        let z = -0.5 * length + (z_index as f64 + 0.5) * dz;
        for phi_index in 0..phi_samples {
            let phi = (phi_index as f64 + 0.5) * dphi;
            let (sin, cos) = phi.sin_cos();
            let position = source.center + z * axis + radius * (cos * basis_1 + sin * basis_2);
            let tangent = -sin * basis_1 + cos * basis_2;
            let displacement = point - position;
            field += coefficient * tangent.cross(displacement)
                / (displacement.length_squared() + softening * softening).powf(1.5);
        }
    }
    field
}

fn evaluate_softened_solenoids(sources: &[Source], softening: f64, point: DVec3) -> DVec3 {
    let set = SourceSet::new(sources, &WorkLimits::default(), &|| false).unwrap();
    let options = EvalOptions {
        softening,
        accuracy: AccuracyRequest {
            epsilon: 1e-8,
            ..AccuracyRequest::default()
        },
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    match evaluator.evaluate(point, &|| false).magnetic {
        FamilyResult::TargetMet(estimate) => estimate.value,
        other => panic!("expected a converged solenoid field: {other:?}"),
    }
}

#[test]
fn softened_solenoid_evaluator_matches_independent_continuous_winding_integral() {
    let scene = softened_solenoid_scene();
    let source = scene.entries[0].source;
    let axis = source.axis.normalize();
    let basis_1 = axis.any_orthonormal_vector();
    let axial_point = source.center + 0.9 * axis;
    let off_axis_point = source.center + 0.36 * basis_1 + 0.7 * axis;

    for point in [axial_point, off_axis_point] {
        let actual = evaluate_softened_solenoids(&[source], scene.softening, point);
        let expected =
            independent_softened_solenoid_field(source, scene.softening, point, 384, 768);
        assert!(
            (actual - expected).length() <= 3e-6 * (1.0 + expected.length()),
            "actual={actual:?}, independent={expected:?} at {point:?}"
        );
    }

    let SourceKind::Solenoid {
        current,
        radius,
        length,
        turns,
    } = source.kind
    else {
        unreachable!()
    };
    let reversed = Source {
        kind: SourceKind::Solenoid {
            current: -current,
            radius,
            length,
            turns,
        },
        ..source
    };
    let actual = evaluate_softened_solenoids(&[source], scene.softening, off_axis_point);
    let reverse_actual = evaluate_softened_solenoids(&[reversed], scene.softening, off_axis_point);
    assert!((actual + reverse_actual).length() < 1e-8);

    let rotated = Source {
        axis: DVec3::new(2.0, 0.0, 0.0),
        ..source
    };
    let rotated_axis = rotated.axis.normalize();
    let rotated_basis_1 = rotated_axis.any_orthonormal_vector();
    let rotated_point = rotated.center + 0.36 * rotated_basis_1 + 0.7 * rotated_axis;
    let rotated_actual = evaluate_softened_solenoids(&[rotated], scene.softening, rotated_point);
    assert!((actual.dot(axis) - rotated_actual.dot(rotated_axis)).abs() < 1e-8);
    assert!((actual.dot(basis_1) - rotated_actual.dot(rotated_basis_1)).abs() < 1e-8);
}

#[test]
fn softened_solenoid_evaluator_superposes_and_is_order_independent() {
    let scene = softened_solenoid_scene();
    let sources: Vec<_> = scene.enabled_sources().copied().collect();
    let reversed = [sources[1], sources[0]];
    let point = DVec3::new(2.1, -1.7, 0.9);
    let combined = evaluate_softened_solenoids(&sources, scene.softening, point);
    let reordered = evaluate_softened_solenoids(&reversed, scene.softening, point);
    let independent = sources.iter().copied().fold(DVec3::ZERO, |sum, source| {
        sum + independent_softened_solenoid_field(source, scene.softening, point, 256, 512)
    });
    assert!((combined - reordered).length() < 1e-8);
    assert!(
        (combined - independent).length() <= 3e-6 * (1.0 + independent.length()),
        "combined={combined:?}, independent={independent:?}"
    );
}

#[test]
fn solenoid_equation_dispatch_reports_mixed_empty_disabled_and_other_scenes() {
    let ctx = context();
    let scene = softened_solenoid_scene();
    let solenoid = scene.entries[0].source;
    let current_loop = softened_current_loop_scene().entries[0].source;
    let entry = |source, enabled| SourceEntry { source, enabled };
    let mut mixed = scene.clone();
    mixed.entries = vec![entry(solenoid, true), entry(current_loop, true)];
    let mut reversed_mixed = mixed.clone();
    reversed_mixed.entries.reverse();
    let mut disabled_only = scene.clone();
    disabled_only.entries = vec![entry(solenoid, false)];
    let mut electric = scene.clone();
    electric.display = SourceDisplay::Electric;
    let mut both = scene.clone();
    both.display = SourceDisplay::Both;
    let empty = SourceScene {
        display: SourceDisplay::Magnetic,
        ..SourceScene::default()
    };

    for (scene, expected) in [
        (mixed, "enabled Sources scene is mixed"),
        (reversed_mixed, "enabled Sources scene is mixed"),
        (disabled_only, "no enabled Magnetic sources are displayed"),
        (
            electric,
            "every enabled source must be a softened point charge",
        ),
        (both, "Electric and Magnetic separately"),
        (empty, "no enabled Magnetic sources are displayed"),
    ] {
        let mut state = State::new(false);
        state.set_field_mode(FieldMode::Sources);
        assert!(state.set_source_scene(scene));
        let mut panel = FormulaTypesetPanelState::default();
        let (out, action) = equation_output(&ctx, &mut panel, &state, Vec::new());
        let shown = texts(&out).join("\n");
        assert!(shown.contains(expected), "expected {expected:?}: {shown}");
        assert!(action.is_none());
        assert!(node_rect(&out, "Open snapshot in Formula").is_none());
    }
}

#[test]
fn current_loop_equation_matches_axial_solution_and_independent_off_axis_integral() {
    let scene = softened_current_loop_scene();
    let source = scene.entries[0].source;
    let SourceKind::CurrentLoop { current, radius } = source.kind else {
        panic!("fixture must be a current loop");
    };
    let enabled = [source];
    let set = SourceSet::new(&enabled, &WorkLimits::default(), &|| false).unwrap();
    let options = EvalOptions {
        softening: scene.softening,
        accuracy: AccuracyRequest {
            epsilon: 1e-10,
            ..AccuracyRequest::default()
        },
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    let axis = source.axis.normalize();

    let axial_z = 0.9;
    let axial_point = source.center + axis * axial_z;
    let FamilyResult::TargetMet(axial) = evaluator.evaluate(axial_point, &|| false).magnetic else {
        panic!("axial source sample must meet requested accuracy");
    };
    let expected_axial = axis
        * (2.0 * std::f64::consts::PI * current * radius.powi(2)
            / (radius.powi(2) + axial_z.powi(2) + scene.softening.powi(2)).powf(1.5));
    assert!((axial.value - expected_axial).length() < 1e-9);

    // At this off-axis point delta > 1/8; compare adaptive Sources evaluation
    // with an independent midpoint evaluation of the displayed Biot–Savart integral.
    let basis_1 = axis.any_orthonormal_vector();
    let basis_2 = axis.cross(basis_1);
    let off_axis_point = source.center + basis_1 * 0.36 + axis * 0.7;
    let FamilyResult::TargetMet(off_axis) = evaluator.evaluate(off_axis_point, &|| false).magnetic
    else {
        panic!("off-axis source sample must meet requested accuracy");
    };
    const N: usize = 65_536;
    let mut expected = DVec3::ZERO;
    for k in 0..N {
        let phi = std::f64::consts::TAU * (k as f64 + 0.5) / N as f64;
        let (sin, cos) = phi.sin_cos();
        let tangent = -sin * basis_1 + cos * basis_2;
        let position = source.center + radius * (cos * basis_1 + sin * basis_2);
        let displacement = off_axis_point - position;
        expected += radius * tangent.cross(displacement)
            / (displacement.length_squared() + scene.softening.powi(2)).powf(1.5);
    }
    expected *= current * std::f64::consts::TAU / N as f64;
    let tolerance = 2e-8 * (1.0 + expected.length());
    assert!((off_axis.value - expected).length() <= tolerance);

    let reversed = [Source {
        kind: SourceKind::CurrentLoop {
            current: -current,
            radius,
        },
        ..source
    }];
    let reversed_set = SourceSet::new(&reversed, &WorkLimits::default(), &|| false).unwrap();
    let mut reversed_evaluator = Evaluator::new(&reversed_set, options, &|| false).unwrap();
    let FamilyResult::TargetMet(reversed_field) = reversed_evaluator
        .evaluate(off_axis_point, &|| false)
        .magnetic
    else {
        panic!("reversed source sample must meet requested accuracy");
    };
    assert!((reversed_field.value + off_axis.value).length() < 1e-9);
}

#[test]
fn current_loop_equation_dispatch_reports_mixed_empty_and_unsupported_scenes() {
    let ctx = context();
    let loop_scene = softened_current_loop_scene();
    let loop_source = loop_scene.entries[0].source;
    let wire = Source {
        center: DVec3::ZERO,
        axis: DVec3::Z,
        kind: SourceKind::StraightWire { current: 1.0 },
    };
    let entry = |source, enabled| SourceEntry { source, enabled };
    let mut reversed_mixed = loop_scene.clone();
    reversed_mixed.entries = vec![entry(wire, true), entry(loop_source, true)];
    let mut mixed = loop_scene.clone();
    mixed.entries = vec![entry(loop_source, true), entry(wire, true)];
    let mut disabled_only = loop_scene.clone();
    disabled_only.entries = vec![entry(loop_source, false)];
    let mut electric = loop_scene.clone();
    electric.display = SourceDisplay::Electric;
    let mut both = loop_scene.clone();
    both.display = SourceDisplay::Both;
    for (scene, expected) in [
        (mixed, "enabled Sources scene is mixed"),
        (reversed_mixed, "enabled Sources scene is mixed"),
        (disabled_only, "no enabled Magnetic sources are displayed"),
        (
            electric,
            "every enabled source must be a softened point charge",
        ),
        (both, "Sources displays Electric and Magnetic separately"),
    ] {
        let mut state = State::new(false);
        state.set_field_mode(FieldMode::Sources);
        assert!(state.set_source_scene(scene));
        let mut panel = FormulaTypesetPanelState::default();
        let (out, action) = equation_output(&ctx, &mut panel, &state, Vec::new());
        let shown = texts(&out).join("\n");
        assert!(shown.contains(expected), "expected {expected:?}: {shown}");
        assert!(
            action.is_none(),
            "unavailable model must not trigger transfer"
        );
        assert!(node_rect(&out, "Open snapshot in Formula").is_none());
    }
}

#[test]
fn active_softened_charged_rings_show_live_integral_and_explain_formula_limit() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let scene = softened_charged_ring_scene();
    assert!(app.state.set_source_scene(scene.clone()));
    assert!(app.state.set_formula("0, 0, -1".into()));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let dormant_formula = app.state.formula.clone();
    let plane = app.state.plane_frame();
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Electric field from softened charged rings"),
        "the panel names the committed ring model: {shown}"
    );
    assert!(
        shown.to_lowercase().contains("live committed")
            && shown.contains("exact")
            && shown.contains("integral"),
        "the equation is a live integral model, not a fixed snapshot: {shown}"
    );
    assert!(shown.contains("Ring 1: Q=1.7") && shown.contains("Ring 2: Q=-0.8"));
    assert!(
        !shown.contains("Ring 3:"),
        "disabled ring is omitted: {shown}"
    );
    assert!(
        shown.contains("δ_i ≤ 1/8") && shown.contains("adaptive quadrature"),
        "the numerical evaluation method and its boundary are disclosed: {shown}"
    );
    assert!(
        shown.contains("Formula") && shown.contains("bound integral"),
        "the Formula limitation is explained: {shown}"
    );
    assert!(
        (shown.contains("∫") || shown.contains("integral_0"))
            && (shown.contains("∑") || shown.contains("sum_i")),
        "the displayed equation contains the ring integral and source sum: {shown}"
    );
    assert!(
        !shown.contains("Open snapshot in Formula"),
        "an inexact Formula transfer is not offered: {shown}"
    );
    assert_eq!(app.state.field_mode, FieldMode::Sources);
    assert_eq!(app.state.sources, scene);
    assert_eq!(app.state.formula, dormant_formula);
    assert_eq!(app.state.plane_frame(), plane);

    let mut edited_scene = scene.clone();
    if let SourceKind::ChargedRing { charge, .. } = &mut edited_scene.entries[0].source.kind {
        *charge = 2.4;
    }
    assert!(app.state.set_source_scene(edited_scene));
    let edited = app_output(&ctx, &mut app, size, Vec::new());
    let edited_text = texts(&edited).join("\n");
    assert!(
        edited_text.contains("Ring 1: Q=2.4"),
        "equation panel reflects the latest committed ring parameter: {edited_text}"
    );
    assert_eq!(app.state.formula, dormant_formula);
}

#[test]
fn maximum_charged_ring_list_scroll_reaches_final_integral_row() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let mut scene = softened_charged_ring_scene();
    let source = scene.entries[0].source;
    scene.entries = (0..64)
        .map(|_| SourceEntry {
            source,
            enabled: true,
        })
        .collect();
    assert!(app.state.set_source_scene(scene));
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let initial = app_output(&ctx, &mut app, size, Vec::new());
    let first_ring = text_center(&initial, "Ring 1: Q=1.7")
        .unwrap_or_else(|| panic!("first ring row should be visible: {:?}", texts(&initial)));
    let scroll_pos = first_ring;
    let mut scrolled = initial;
    for _ in 0..12 {
        scrolled = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(scroll_pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -240.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        if text_center(&scrolled, "∑").is_some()
            || text_center(&scrolled, "E(r)=sum_i Q_i/(2*pi)").is_some()
        {
            break;
        }
    }
    let visible = texts(&scrolled).join("\n");
    assert!(
        text_center(&scrolled, "∑").is_some()
            || text_center(&scrolled, "E(r)=sum_i Q_i/(2*pi)").is_some(),
        "scrolling over the ring parameter list reaches the final sum/integral row: {visible}"
    );
    assert!(text_center(
        &scrolled,
        "Sources publishes a bounded numerical evaluation"
    )
    .is_some());
    assert!(text_center(&scrolled, "Formula transfer unavailable").is_some());
}

#[test]
fn charged_ring_equation_matches_axial_solution_and_independent_off_axis_integral() {
    let scene = softened_charged_ring_scene();
    let source = scene.entries[0].source;
    let SourceKind::ChargedRing { charge, radius } = source.kind else {
        panic!("fixture must be a charged ring");
    };
    let enabled = [source];
    let limits = WorkLimits::default();
    let set = SourceSet::new(&enabled, &limits, &|| false).unwrap();
    let options = EvalOptions {
        softening: scene.softening,
        accuracy: AccuracyRequest {
            epsilon: 1e-10,
            ..AccuracyRequest::default()
        },
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();

    let axial_z = 0.9;
    let axial_point = source.center + source.axis * axial_z;
    let axial = evaluator.evaluate(axial_point, &|| false).electric;
    let FamilyResult::TargetMet(axial) = axial else {
        panic!("axial source sample must meet the requested accuracy: {axial:?}");
    };
    let expected_axial = source.axis
        * (charge * axial_z
            / (radius * radius + axial_z * axial_z + scene.softening * scene.softening).powf(1.5));
    assert!((axial.value - expected_axial).length() < 1e-10);

    // At this off-axis point δ > 1/8, so Sources uses bounded adaptive
    // quadrature. This independent midpoint sum evaluates the displayed
    // angular integral directly and does not call the source evaluator.
    let radial = source.axis.any_orthonormal_vector();
    let off_axis_point = source.center + radial * 0.36 + source.axis * 0.7;
    let off_axis = evaluator.evaluate(off_axis_point, &|| false).electric;
    let FamilyResult::TargetMet(off_axis) = off_axis else {
        panic!("off-axis source sample must meet the requested accuracy: {off_axis:?}");
    };
    const N: usize = 65_536;
    let basis_1 = radial;
    let basis_2 = source.axis.cross(basis_1);
    let mut expected = DVec3::ZERO;
    for k in 0..N {
        let phi = std::f64::consts::TAU * (k as f64 + 0.5) / N as f64;
        let ring_point = source.center + radius * (basis_1 * phi.cos() + basis_2 * phi.sin());
        let displacement = off_axis_point - ring_point;
        expected += displacement
            / (displacement.length_squared() + scene.softening * scene.softening).powf(1.5);
    }
    expected *= charge / N as f64;
    let tolerance = 2e-8 * (1.0 + expected.length());
    assert!(
        (off_axis.value - expected).length() <= tolerance,
        "public Sources result {:?} differs from independent angular integral {:?} by more than {tolerance}",
        off_axis.value,
        expected
    );
}

#[test]
fn active_softened_point_charges_show_the_equation_and_snapshot_action() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    assert!(app.state.set_source_scene(softened_point_charge_scene()));
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    assert_eq!(app.state.field_mode, FieldMode::Sources);
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Electric field from softened point charges"),
        "the panel names the current electric source model: {shown}"
    );
    assert!(
        shown.to_lowercase().contains("fixed snapshot") && shown.contains("softening"),
        "the transfer explains what it freezes: {shown}"
    );
    assert!(
        shown.contains("Open snapshot in Formula"),
        "the supported equation has an explicit transfer action: {shown}"
    );
    assert!(
        shown.contains("(x -") || shown.contains("x -"),
        "the field equation uses source-relative coordinates: {shown}"
    );
}

#[test]
fn active_softened_finite_lines_show_the_equation_and_snapshot_action() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let scene = softened_finite_line_scene();
    assert!(app.state.set_source_scene(scene));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Electric field from softened finite line charges"),
        "the panel names the current finite-line model: {shown}"
    );
    assert!(shown.to_lowercase().contains("uniform") && shown.contains("epsilon_0 = 1"));
    assert!(shown.to_lowercase().contains("fixed snapshot") && shown.contains("softening"));
    assert!(shown.contains("Open snapshot in Formula"));
    let action_rect = node_rect(&out, "Open snapshot in Formula").unwrap();
    let scroll_pos = action_rect.center() + egui::vec2(0.0, 140.0);
    let mut reached_last_component = false;
    let (mut saw_ex, mut saw_ey, mut saw_ez, mut saw_sqrt) = (false, false, false, false);
    for _ in 0..200 {
        let out = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(scroll_pos),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -200.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let visible = texts(&out).join("\n");
        saw_ex |= visible.contains("E_x");
        saw_ey |= visible.contains("E_y");
        saw_ez |= visible.contains("E_z");
        saw_sqrt |= visible.contains("sqrt");
        reached_last_component = saw_ex && saw_ey && saw_ez && saw_sqrt;
        if reached_last_component {
            break;
        }
    }
    assert!(
        reached_last_component,
        "the last component and its parsed square roots can be reached by scrolling"
    );
}

#[test]
fn finite_line_snapshot_matches_the_evaluator_and_axial_fixture() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let before_scene = softened_finite_line_scene();
    assert!(app.state.set_source_scene(before_scene.clone()));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 2);
    click_app_button(&ctx, &mut app, "Open snapshot in Formula");
    app_idle(&ctx, &mut app, size, 3);

    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.sources, before_scene);
    assert!(
        app.state.parse_error.is_empty(),
        "{}",
        app.state.parse_error
    );
    let formula = app.state.formula.clone();
    assert!(
        formula.contains("sqrt"),
        "the snapshot uses Formula sqrt: {formula}"
    );
    let field = app.state.field.clone();

    let enabled = before_scene.enabled_sources().copied().collect::<Vec<_>>();
    let set = SourceSet::new(&enabled, &WorkLimits::default(), &|| false).unwrap();
    let options = EvalOptions {
        softening: before_scene.softening,
        accuracy: AccuracyRequest {
            epsilon: 1e-10,
            ..AccuracyRequest::default()
        },
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    let remaining_set = SourceSet::new(&enabled[1..], &WorkLimits::default(), &|| false).unwrap();
    let mut remaining_evaluator = Evaluator::new(&remaining_set, options, &|| false).unwrap();

    let SourceKind::FiniteLineCharge { charge, length } = before_scene.entries[0].source.kind
    else {
        panic!("fixture starts with a finite line");
    };
    let center = before_scene.entries[0].source.center;
    let axis = before_scene.entries[0].source.axis.normalize();
    let radial = axis.cross(DVec3::Z).normalize();
    let zeta = 0.9;
    let axial_point = center + axis * zeta;
    let upper = zeta + length * 0.5;
    let lower = zeta - length * 0.5;
    let hand_axial = axis
        * (charge / length)
        * (1.0 / (before_scene.softening.powi(2) + lower.powi(2)).sqrt()
            - 1.0 / (before_scene.softening.powi(2) + upper.powi(2)).sqrt());
    let points = [
        axial_point,
        center + axis * 0.3 + radial * 0.2,
        center + axis * (length * 0.5 + 0.7) + radial * 0.4,
        DVec3::new(-1.25, 0.25, 1.5),
    ];
    let mut hand_case_checked = false;
    for (index, point) in points.into_iter().enumerate() {
        let sample = evaluator.evaluate(point, &|| false);
        let estimate = match sample.electric {
            FamilyResult::TargetMet(estimate) => estimate,
            FamilyResult::AccuracyNotMet(_, reason) => {
                panic!("target missed at {point:?}: {reason:?}")
            }
            FamilyResult::Unavailable(reason) => {
                panic!("source evaluator unavailable at {point:?}: {reason:?}")
            }
        };
        let actual = field
            .eval3_at_f64(point, 7.0)
            .expect("production Formula field evaluates")
            .as_dvec3();
        let tolerance =
            1e-6 * (1.0 + estimate.value.length()) + estimate.uncertainty + estimate.target;
        assert!(
            (actual - estimate.value).length() <= tolerance,
            "at {point:?}: formula {actual:?} differs from Sources {:?}; tolerance {tolerance:e}",
            estimate.value
        );
        if index == 0 {
            let remaining = match remaining_evaluator.evaluate(point, &|| false).electric {
                FamilyResult::TargetMet(estimate) => estimate,
                FamilyResult::AccuracyNotMet(_, reason) => {
                    panic!("second target missed at {point:?}: {reason:?}")
                }
                FamilyResult::Unavailable(reason) => {
                    panic!("second source unavailable at {point:?}: {reason:?}")
                }
            };
            let hand_total = hand_axial + remaining.value;
            let tolerance =
                1e-6 * (1.0 + hand_total.length()) + remaining.uncertainty + remaining.target;
            assert!(
                (actual - hand_total).length() <= tolerance,
                "{actual:?} vs hand axial plus remaining source {hand_total:?}"
            );
            hand_case_checked = true;
        }
    }
    assert!(hand_case_checked);
}

#[test]
fn tiny_finite_line_snapshot_preserves_axial_and_off_axis_fields() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let scene = SourceScene {
        display: SourceDisplay::Electric,
        softening: 1.0,
        entries: vec![SourceEntry {
            enabled: true,
            source: Source {
                center: DVec3::ZERO,
                axis: DVec3::Z,
                kind: SourceKind::FiniteLineCharge {
                    charge: 1.0,
                    length: 1.0e-20,
                },
            },
        }],
        ..SourceScene::default()
    };
    assert!(app.state.set_source_scene(scene));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 2);
    click_app_button(&ctx, &mut app, "Open snapshot in Formula");
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert!(
        app.state.parse_error.is_empty(),
        "{}",
        app.state.parse_error
    );

    let axial = app
        .state
        .field
        .eval3_at_f64(DVec3::new(0.0, 0.0, 1.0), 0.0)
        .unwrap()
        .as_dvec3();
    assert!(
        (axial - DVec3::new(0.0, 0.0, 1.0 / (2.0_f64.sqrt() * 2.0))).length() < 1e-6,
        "tiny segment axial field is retained: {axial:?}"
    );

    let off_axis = app
        .state
        .field
        .eval3_at_f64(DVec3::new(0.5, 0.0, 1.0), 0.0)
        .unwrap()
        .as_dvec3();
    let point_limit = DVec3::new(0.5, 0.0, 1.0) / 2.25_f64.powf(1.5);
    assert!(
        (off_axis - point_limit).length() < 1e-6,
        "tiny segment off-axis field approaches its point-charge limit: {off_axis:?} vs {point_limit:?}"
    );

    let midplane_off_axis = app
        .state
        .field
        .eval3_at_f64(DVec3::new(0.5, 0.0, 0.0), 0.0)
        .unwrap()
        .as_dvec3();
    let midplane_point_limit = DVec3::new(0.5, 0.0, 0.0) / 1.25_f64.powf(1.5);
    assert!(
        (midplane_off_axis - midplane_point_limit).length() < 1e-6,
        "tiny segment off-axis at the endpoint midpoint retains its radial field: {midplane_off_axis:?} vs {midplane_point_limit:?}"
    );
}

#[test]
fn very_long_finite_line_snapshot_stays_finite_in_production_evaluator() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let scene = SourceScene {
        display: SourceDisplay::Electric,
        softening: 1.0,
        entries: vec![SourceEntry {
            enabled: true,
            source: Source {
                center: DVec3::ZERO,
                axis: DVec3::Z,
                kind: SourceKind::FiniteLineCharge {
                    charge: 1.0e100,
                    length: 1.0e100,
                },
            },
        }],
        ..SourceScene::default()
    };
    assert!(app.state.set_source_scene(scene.clone()));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 2);
    click_app_button(&ctx, &mut app, "Open snapshot in Formula");
    app_idle(&ctx, &mut app, size, 3);

    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert!(
        app.state.parse_error.is_empty(),
        "{}",
        app.state.parse_error
    );
    let point = DVec3::new(1.0, 0.0, 0.0);
    let formula = app
        .state
        .field
        .eval3_at_f64(point, 0.0)
        .expect("large finite-line Formula field evaluates")
        .as_dvec3();

    assert!(
        (formula - DVec3::X).length() < 1e-6,
        "the large-length finite-line limit is finite and radial: {formula:?}"
    );

    // The Sources numerical evaluator reports UnresolvedFeature for this
    // extreme length. Inspect the transferred expression in f64 at a positive
    // U*V point, where the small softened radial terms must survive grouping;
    // the production FieldExpr path above covers the negative U*V midpoint.
    let components = split_formula_components(&app.state.formula)
        .into_iter()
        .map(|component| component.parse::<meval::Expr>().expect("component parses"))
        .map(|expression| {
            expression
                .bind4("x", "y", "z", "t")
                .expect("component binds")
        })
        .collect::<Vec<_>>();
    let positive_uv_radial = components[0](1.0, 0.0, 1.0e100, 0.0);
    let positive_uv_limit = (16.0 / 9.0) * 1.0e-200;
    assert!(
        (positive_uv_radial / positive_uv_limit - 1.0).abs() < 1e-12,
        "positive U*V retains the small radial endpoint difference: {positive_uv_radial:e} vs {positive_uv_limit:e}"
    );
}

#[test]
fn finite_line_snapshot_refuses_when_cubic_intermediates_exceed_f64_range() {
    check_finite_line_refusal(DVec3::ZERO, 1e110, 1e110);
}

#[test]
fn distant_finite_line_refuses_snapshot_for_ordinary_view_positions() {
    // Includes the origin in the supported world domain of ±100 on each axis.
    check_finite_line_refusal(DVec3::Z * 1e110, 1e220, 1.0);
    // Isolate displacement when the charge itself is within the allowed range.
    check_finite_line_refusal(DVec3::Z * 1e110, 1.0, 1.0);
}

fn check_finite_line_refusal(center: DVec3, charge: f64, length: f64) {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let scene = SourceScene {
        display: SourceDisplay::Electric,
        softening: 1.0,
        entries: vec![SourceEntry {
            enabled: true,
            source: Source {
                center,
                axis: DVec3::Z,
                kind: SourceKind::FiniteLineCharge { charge, length },
            },
        }],
        ..SourceScene::default()
    };
    assert!(app.state.set_source_scene(scene));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let shown = texts(&app_output(&ctx, &mut app, size, Vec::new())).join("\n");
    assert!(
        shown.contains("maximum centre-to-view displacement")
            && shown.contains("charge per length per softening"),
        "the panel explains the conservative numeric refusal: {shown}"
    );
    assert!(
        !shown.contains("Open snapshot in Formula"),
        "the unsupported range exposes no transfer action: {shown}"
    );
    assert_eq!(app.state.field_mode, FieldMode::Sources);
}

#[test]
fn finite_line_snapshot_edit_menu_undo_redo_restores_the_experiment() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let original_formula = app.state.formula.clone();
    let before_scene = softened_finite_line_scene();
    assert!(app.state.set_source_scene(before_scene.clone()));
    app.state.set_mode(true);
    app.state.set_plane_enabled(true);
    app.state.set_mode(false);
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 2);
    click_app_button(&ctx, &mut app, "Open snapshot in Formula");
    app_idle(&ctx, &mut app, size, 3);

    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.sources, before_scene);
    let snapshot_formula = app.state.formula.clone();
    assert_ne!(snapshot_formula, original_formula);

    click_app_label(&ctx, &mut app, size, "Edit");
    app_idle(&ctx, &mut app, size, 2);
    click_app_label(
        &ctx,
        &mut app,
        size,
        "Undo open Sources snapshot in Formula Ctrl+Z",
    );
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.state.field_mode, FieldMode::Sources);
    assert_eq!(app.state.sources, before_scene);
    assert_eq!(app.state.formula, original_formula);

    click_app_label(&ctx, &mut app, size, "Edit");
    app_idle(&ctx, &mut app, size, 2);
    click_app_label(
        &ctx,
        &mut app,
        size,
        "Redo open Sources snapshot in Formula Ctrl+Shift+Z",
    );
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.formula, snapshot_formula);
    assert_eq!(app.state.sources, before_scene);
}

#[test]
fn active_softened_straight_wires_show_the_magnetic_equation_and_snapshot_action() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    assert!(app.state.set_source_scene(softened_straight_wire_scene()));
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    assert_eq!(app.state.field_mode, FieldMode::Sources);
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);

    let out = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Magnetic field from softened infinite straight wires"),
        "the panel names the current magnetic source model: {shown}"
    );
    assert!(
        shown.contains("mu0/(4*pi) = 1")
            && shown.to_lowercase().contains("fixed snapshot")
            && shown.contains("softening"),
        "the transfer explains normalized units and what it freezes: {shown}"
    );
    assert!(
        shown.contains("Open snapshot in Formula"),
        "the supported equation has an explicit transfer action: {shown}"
    );
    assert!(
        shown.contains("B_x") && shown.contains("B_y"),
        "the visible equation names magnetic components: {shown}"
    );
    let action_rect = node_rect(&out, "Open snapshot in Formula").unwrap();
    let scroll_pos = action_rect.center() + egui::vec2(0.0, 140.0);
    let _ = app_output(
        &ctx,
        &mut app,
        size,
        vec![
            egui::Event::PointerMoved(scroll_pos),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -600.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    app_idle(&ctx, &mut app, size, 2);
    let scrolled = texts(&app_output(&ctx, &mut app, size, Vec::new())).join("\n");
    assert!(
        scrolled.contains("B_z"),
        "the final component is reachable through the panel's scroll region: {scrolled}"
    );
}

#[test]
fn straight_wire_snapshot_matches_the_magnetic_evaluator_and_undo_redo_restores_it() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let original_formula = app.state.formula.clone();
    let before_scene = softened_straight_wire_scene();
    assert!(app.state.set_source_scene(before_scene.clone()));
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 2);
    click_app_button(&ctx, &mut app, "Open snapshot in Formula");
    app_idle(&ctx, &mut app, size, 3);

    let mode_after_transfer = app.state.field_mode;
    let after_transfer = texts(&app_output(&ctx, &mut app, size, Vec::new())).join(" | ");
    assert_eq!(
        mode_after_transfer,
        FieldMode::Formula,
        "transfer click should enter Formula: {after_transfer}"
    );
    assert_eq!(app.state.sources, before_scene);
    let formula = app.state.formula.clone();
    assert!(formula.contains("0.2"), "softening is frozen: {formula}");
    let expressions = split_formula_components(&formula)
        .into_iter()
        .map(|component| component.parse::<meval::Expr>().expect("component parses"))
        .map(|expression| {
            expression
                .bind4("x", "y", "z", "t")
                .expect("component binds")
        })
        .collect::<Vec<_>>();
    let enabled = before_scene.enabled_sources().copied().collect::<Vec<_>>();
    let set = SourceSet::new(&enabled, &WorkLimits::default(), &|| false).unwrap();
    let options = EvalOptions {
        softening: before_scene.softening,
        accuracy: AccuracyRequest {
            epsilon: 1e-10,
            ..AccuracyRequest::default()
        },
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    for (point, time) in [
        (DVec3::new(1.0, -0.75, 0.5), 0.0),
        (DVec3::new(-1.25, 0.25, 1.5), 2.0),
        (DVec3::new(0.1, 0.2, -0.3), -1.0),
    ] {
        let sample = evaluator.evaluate(point, &|| false);
        let estimate = match sample.magnetic {
            FamilyResult::TargetMet(estimate) | FamilyResult::AccuracyNotMet(estimate, _) => {
                estimate
            }
            FamilyResult::Unavailable(reason) => {
                panic!("source evaluator unavailable at {point:?}: {reason:?}")
            }
        };
        let actual = DVec3::new(
            expressions[0](point.x, point.y, point.z, time),
            expressions[1](point.x, point.y, point.z, time),
            expressions[2](point.x, point.y, point.z, time),
        );
        let tolerance = 1e-12 + 1e-10 * estimate.value.length().max(actual.length());
        assert!(
            (actual - estimate.value).length() <= tolerance,
            "at {point:?}: formula {actual:?} differs from Sources {:?}",
            estimate.value
        );
    }

    click_app_label(&ctx, &mut app, size, "Edit");
    app_idle(&ctx, &mut app, size, 2);
    click_app_label(
        &ctx,
        &mut app,
        size,
        "Undo open Sources snapshot in Formula Ctrl+Z",
    );
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.state.field_mode, FieldMode::Sources);
    assert_eq!(app.state.sources, before_scene);
    assert_eq!(app.state.formula, original_formula);
    click_app_label(&ctx, &mut app, size, "Edit");
    app_idle(&ctx, &mut app, size, 2);
    click_app_label(
        &ctx,
        &mut app,
        size,
        "Redo open Sources snapshot in Formula Ctrl+Shift+Z",
    );
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.formula, formula);
    assert_eq!(app.state.sources, before_scene);
}

#[test]
fn unsupported_source_scenes_explain_why_formula_transfer_is_unavailable() {
    let ctx = context();
    let size = vec2(1280.0, 1000.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let mut cases = Vec::new();
    for (display, reason) in [
        (SourceDisplay::Magnetic, "Magnetic"),
        (SourceDisplay::Both, "Both"),
    ] {
        let mut scene = softened_point_charge_scene();
        scene.display = display;
        cases.push((scene, reason));
    }
    let mut non_point = softened_point_charge_scene();
    non_point.entries.retain(|entry| !entry.enabled);
    non_point.entries.push(SourceEntry {
        enabled: true,
        source: Source {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            kind: SourceKind::StraightWire { current: 1.0 },
        },
    });
    cases.push((non_point, "every enabled source"));

    let mut mixed_finite_lines = softened_finite_line_scene();
    mixed_finite_lines.entries.push(SourceEntry {
        enabled: true,
        source: Source {
            center: DVec3::ZERO,
            axis: DVec3::Z,
            kind: SourceKind::PointCharge { charge: 1.0 },
        },
    });
    cases.push((mixed_finite_lines, "every enabled Electric source"));

    let mut non_wire_magnetic = softened_straight_wire_scene();
    non_wire_magnetic.entries[2].enabled = true;
    cases.push((non_wire_magnetic, "every enabled Magnetic source"));

    for (scene, reason) in cases {
        app.state.set_source_scene(scene);
        app.state.set_field_mode(FieldMode::Sources);
        app.formula_typeset.open = true;
        app_idle(&ctx, &mut app, size, 2);
        let shown = texts(&app_output(&ctx, &mut app, size, Vec::new())).join("\n");
        assert!(
            shown.contains(reason),
            "expected {reason:?} refusal: {shown}"
        );
        assert!(
            !shown.contains("Open snapshot in Formula"),
            "unsupported scene exposes no action: {shown}"
        );
    }
}

#[test]
fn empty_and_invalid_source_scenes_explain_formula_transfer_refusal() {
    let ctx = context();
    let size = vec2(1280.0, 1000.0);
    for (display, invalid, reason) in [
        (
            SourceDisplay::Electric,
            false,
            "no enabled sources are displayed",
        ),
        (
            SourceDisplay::Electric,
            true,
            "the committed source scene is invalid",
        ),
        (
            SourceDisplay::Magnetic,
            false,
            "no enabled Magnetic sources are displayed",
        ),
        (
            SourceDisplay::Magnetic,
            true,
            "the committed source scene is invalid",
        ),
    ] {
        let mut app = VfApp::new();
        app.layout.help_visible = false;
        let empty_scene = SourceScene {
            display,
            ..SourceScene::default()
        };
        app.state.set_source_scene(empty_scene);
        app.state.set_field_mode(FieldMode::Sources);
        if invalid {
            // Simulate corrupted committed state that bypassed the validating
            // scene setters (for example, damaged persisted data).
            app.state.sources.softening = f64::NAN;
        }
        app.formula_typeset.open = true;
        app_idle(&ctx, &mut app, size, 2);
        let shown = texts(&app_output(&ctx, &mut app, size, Vec::new())).join("\n");
        assert!(shown.contains(reason), "expected {reason:?}: {shown}");
        assert!(
            !shown.contains("Open snapshot in Formula"),
            "refused Sources scene exposes no transfer action: {shown}"
        );
    }
}

#[test]
fn sources_snapshot_transfers_and_matches_the_evaluator_and_undo_redo_restores_it() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let original_formula = app.state.formula.clone();
    let scene = softened_point_charge_scene();
    let before_scene = scene.clone();
    assert!(app.state.set_source_scene(scene));
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "Sources");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 2);
    click_app_button(&ctx, &mut app, "Open snapshot in Formula");
    app_idle(&ctx, &mut app, size, 3);

    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.sources, before_scene);
    let formula = app.state.formula.clone();
    assert!(
        formula.contains("0.125"),
        "softening is frozen in formula: {formula}"
    );
    let expressions = split_formula_components(&formula)
        .into_iter()
        .map(|component| component.parse::<meval::Expr>().expect("component parses"))
        .map(|expression| {
            expression
                .bind4("x", "y", "z", "t")
                .expect("component binds")
        })
        .collect::<Vec<_>>();
    let enabled = before_scene.enabled_sources().copied().collect::<Vec<_>>();
    let set = SourceSet::new(&enabled, &WorkLimits::default(), &|| false).unwrap();
    let options = EvalOptions {
        softening: before_scene.softening,
        accuracy: AccuracyRequest {
            epsilon: 1e-10,
            ..AccuracyRequest::default()
        },
        ..EvalOptions::default()
    };
    let mut evaluator = Evaluator::new(&set, options, &|| false).unwrap();
    for (point, time) in [
        (DVec3::new(1.0, -0.75, 0.5), 0.0),
        (DVec3::new(-1.25, 0.25, 1.5), 2.0),
        (DVec3::new(0.1, 0.2, -0.3), -1.0),
    ] {
        let sample = evaluator.evaluate(point, &|| false);
        let estimate = match sample.electric {
            FamilyResult::TargetMet(estimate) | FamilyResult::AccuracyNotMet(estimate, _) => {
                estimate
            }
            FamilyResult::Unavailable(reason) => panic!("source evaluator unavailable: {reason:?}"),
        };
        let actual = DVec3::new(
            expressions[0](point.x, point.y, point.z, time),
            expressions[1](point.x, point.y, point.z, time),
            expressions[2](point.x, point.y, point.z, time),
        );
        let tolerance = 1e-12 + 1e-10 * estimate.value.length().max(actual.length());
        assert!(
            (actual - estimate.value).length() <= tolerance,
            "at {point:?}: {actual:?} vs {:?}",
            estimate.value
        );
    }

    click_app_label(&ctx, &mut app, size, "Edit");
    app_idle(&ctx, &mut app, size, 2);
    click_app_label(
        &ctx,
        &mut app,
        size,
        "Undo open Sources snapshot in Formula Ctrl+Z",
    );
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.state.field_mode, FieldMode::Sources);
    assert_eq!(app.state.sources, before_scene);
    assert_eq!(app.state.formula, original_formula);
    click_app_label(&ctx, &mut app, size, "Edit");
    app_idle(&ctx, &mut app, size, 2);
    click_app_label(
        &ctx,
        &mut app,
        size,
        "Redo open Sources snapshot in Formula Ctrl+Shift+Z",
    );
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.formula, formula);
    assert_eq!(app.state.sources, before_scene);
}

fn split_formula_components(formula: &str) -> Vec<&str> {
    let formula = formula
        .strip_prefix('(')
        .unwrap()
        .strip_suffix(')')
        .unwrap();
    let mut depth = 0;
    let mut start = 0;
    let mut components = Vec::new();
    for (index, ch) in formula.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                components.push(&formula[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    components.push(&formula[start..]);
    components
}

fn texts(out: &egui::FullOutput) -> Vec<String> {
    out.shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) => Some(shape.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn text_center(out: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
    out.shapes.iter().find_map(|clipped| match &clipped.shape {
        egui::Shape::Text(shape) if shape.galley.text().starts_with(text) => {
            let rect = egui::Rect::from_min_size(shape.pos, shape.galley.size());
            clipped.clip_rect.intersects(rect).then_some(rect.center())
        }
        _ => None,
    })
}

fn nodes(out: &egui::FullOutput) -> Vec<(egui::Role, String)> {
    out.platform_output
        .accesskit_update
        .as_ref()
        .map(|update| {
            update
                .nodes
                .iter()
                .map(|(_, node)| {
                    (
                        node.role(),
                        node.value()
                            .or_else(|| node.label())
                            .unwrap_or_default()
                            .to_owned(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn node_rect(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    out.platform_output
        .accesskit_update
        .as_ref()?
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.label() == Some(label) || node.value() == Some(label))
                .then(|| node.bounds())
                .flatten()
                .map(|b| {
                    egui::Rect::from_min_max(
                        egui::pos2(b.x0 as f32, b.y0 as f32),
                        egui::pos2(b.x1 as f32, b.y1 as f32),
                    )
                })
        })
}

fn click_app_button(ctx: &egui::Context, app: &mut VfApp, label: &str) {
    if label == TOGGLE_SHOW || label == TOGGLE_HIDE {
        click_equation_toggle(ctx, app, vec2(1280.0, 1000.0));
        return;
    }
    let size = vec2(1280.0, 1000.0);
    let out = app_output(ctx, app, size, Vec::new());
    let rect = out
        .platform_output
        .accesskit_update
        .as_ref()
        .and_then(|update| {
            update.nodes.iter().find_map(|(_, node)| {
                (node.role() == egui::Role::Button && node.label() == Some(label))
                    .then(|| node.bounds())
                    .flatten()
                    .map(|b| {
                        egui::Rect::from_min_max(
                            egui::pos2(b.x0 as f32, b.y0 as f32),
                            egui::pos2(b.x1 as f32, b.y1 as f32),
                        )
                    })
            })
        })
        .unwrap_or_else(|| panic!("`{label}` button reachable: {:?}", texts(&out)));
    click_app_at(ctx, app, size, rect.center());
}

fn click_app_at(ctx: &egui::Context, app: &mut VfApp, size: egui::Vec2, pos: egui::Pos2) {
    let _ = app_output(ctx, app, size, vec![egui::Event::PointerMoved(pos)]);
    let _ = app_output(
        ctx,
        app,
        size,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        }],
    );
    let _ = app_output(
        ctx,
        app,
        size,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
}

#[test]
fn toggle_button_opens_and_closes_without_disabling_the_formula_editor() {
    let ctx = context();
    let mut state = FormulaTypesetPanelState::default();
    let mut bar = vector_field_explorer::ui::formula_bar::FormulaBarState::default();
    let mut app_state = State::new(false);
    app_state.set_formula("(-y, x)".into());
    bar.text = app_state.active_source().to_owned();

    let out = frame_at(&ctx, vec2(1280.0, 1000.0), Vec::new(), |ui| {
        toggle_button(ui, &mut state);
        vector_field_explorer::ui::formula_bar::show(ui, &mut app_state, &mut bar, false);
    });
    assert!(
        nodes(&out)
            .iter()
            .any(|(role, text)| *role == egui::Role::Button && text == TOGGLE_SHOW),
        "the formula bar area offers an accessible open control"
    );
    assert!(
        nodes(&out).iter().any(|(_, text)| text == "(-y, x)"),
        "the editor still shows the active formula"
    );

    state.open = true;
    let out = frame_at(&ctx, vec2(1280.0, 1000.0), Vec::new(), |ui| {
        toggle_button(ui, &mut state);
        vector_field_explorer::ui::formula_bar::show(ui, &mut app_state, &mut bar, false);
    });
    assert!(
        nodes(&out)
            .iter()
            .any(|(role, text)| *role == egui::Role::Button && text == TOGGLE_HIDE),
        "an open panel offers a close control"
    );
    assert!(
        nodes(&out).iter().any(|(_, text)| text == "(-y, x)"),
        "opening the panel never replaces the editable formula field"
    );
}

#[test]
fn three_component_formula_typesets_and_follows_the_editor() {
    let ctx = context();
    let mut app = VfApp::new();
    app.formula_typeset.open = true;
    app.bar.text = "(-y, x, sin(t))".into();
    app.state.set_formula("(-y, x, sin(t))".into());
    app_idle(&ctx, &mut app, vec2(1280.0, 1000.0), 3);

    let out = app_output(&ctx, &mut app, vec2(1280.0, 1000.0), Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("Active formula"),
        "the panel distinguishes the active formula from a sampled value: {shown}"
    );
    assert!(
        shown.contains("-y") && shown.contains("\\sin(t)") || shown.contains("sin(t)"),
        "three components are shown: {shown}"
    );

    // The editor remains the input surface: a new formula is reflected on the
    // next frame through the same app entry point.
    app.bar.text = "(x, -y, 0)".into();
    app.state.set_formula("(x, -y, 0)".into());
    let next = app_output(&ctx, &mut app, vec2(1280.0, 1000.0), Vec::new());
    let shown = texts(&next).join("\n");
    assert!(
        shown.contains("-y"),
        "the updated formula is shown: {shown}"
    );
    assert!(
        !nodes(&next).iter().any(|(_, t)| t == "(-y, x, sin(t))"),
        "the previous formula is gone"
    );
}

#[test]
fn parameter_and_time_edits_reflect_in_the_panel() {
    let mut params = ParameterSet::default();
    params.entries.push(Parameter {
        name: "k".into(),
        value: 2.0,
        ..Parameter::default()
    });
    let formula = "(k*y, -k*x, 0)";
    let mut state = State::new(false);
    state.parameters = params.clone();
    state.set_formula(formula.into());
    let first = composed_formula(formula, &state);
    assert!(
        first.iter().any(|line| line.contains("2")),
        "the committed parameter value is substituted: {first:?}"
    );

    params.entries[0].value = 5.0;
    state.parameters = params.clone();
    let edited = composed_formula(formula, &state);
    assert_ne!(first, edited, "a parameter edit changes the shown formula");
    assert!(
        edited.iter().any(|line| line.contains("5")),
        "the new parameter value appears: {edited:?}"
    );

    state.set_formula("(sin(t), 0, 0)".into());
    state.set_time(1.5);
    let timed = composed_formula("(sin(t), 0, 0)", &state);
    assert!(
        timed.iter().any(|line| line.contains("1.5")),
        "the shared clock time is substituted: {timed:?}"
    );
}

#[test]
fn fallback_is_labelled_never_claimed_as_typeset() {
    let ctx = context();
    let mut app = VfApp::new();
    app.formula_typeset.open = true;
    // Unsupported notation for the TeX seam: a bracketed component.
    app.bar.text = "([x], y, 0)".into();
    app.state.set_formula("([x], y, 0)".into());
    app_idle(&ctx, &mut app, vec2(1280.0, 1000.0), 3);
    let out = app_output(&ctx, &mut app, vec2(1280.0, 1000.0), Vec::new());
    let shown = texts(&out).join("\n");
    assert!(
        shown.contains("linear fallback") && shown.lines().any(|line| line == "[x]"),
        "a failed conversion states the fallback: {shown}"
    );
}

#[test]
fn header_drag_does_not_reach_the_field_and_reset_restores_default() {
    let ctx = context();
    let mut panel = FormulaTypesetPanelState {
        open: true,
        ..Default::default()
    };
    let mut app_state = State::new(false);
    let bar = vector_field_explorer::ui::formula_bar::FormulaBarState {
        text: "(-y, x, 0)".into(),
        ..Default::default()
    };
    app_state.set_formula("(-y, x, 0)".into());

    let mut field_dragged = false;
    // One frame through the real overlay seam, with a click-and-drag field
    // beneath it. Returns the Area rect so placement can be compared exactly.
    fn frame(
        ctx: &egui::Context,
        panel: &mut FormulaTypesetPanelState,
        formula: &str,
        state: &State,
        field_dragged: &mut bool,
        events: Vec<egui::Event>,
    ) -> egui::Rect {
        let native = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(1280.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        let mut rect = egui::Rect::ZERO;
        let mut out = ctx.run_ui(native, |ui| {
            let (_, field) = ui.allocate_exact_size(VIEWPORT.size(), egui::Sense::click_and_drag());
            *field_dragged |= field.dragged();
            let response = vector_field_explorer::ui::formula_typeset_panel::show(
                ui.ctx(),
                VIEWPORT,
                panel,
                formula,
                state,
            );
            rect = response.response.rect;
        });
        out.textures_delta.clear();
        rect
    }

    let pointer = |pos: egui::Pos2, pressed: bool| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };

    let _ = frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        Vec::new(),
    );
    let _ = frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        Vec::new(),
    );
    let before = frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        Vec::new(),
    );
    let start = before.right_top() + egui::vec2(-3.0, 3.0);
    let end = start + egui::vec2(-100.0, 75.0);
    frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        pointer(start, true),
    );
    frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        vec![egui::Event::PointerMoved(end)],
    );
    assert!(
        !field_dragged,
        "a drag on the panel header must not pan or orbit the field"
    );
    frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        pointer(end, false),
    );
    let moved = frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        Vec::new(),
    );
    assert_ne!(
        before.min, moved.min,
        "the panel followed the header drag: {before:?} -> {moved:?}"
    );
    assert!(
        VIEWPORT.contains_rect(moved),
        "the panel stays inside the viewport: {moved:?}"
    );

    panel.reset_position();
    let restored = frame(
        &ctx,
        &mut panel,
        &bar.text,
        &app_state,
        &mut field_dragged,
        Vec::new(),
    );
    assert_eq!(
        before.min, restored.min,
        "reset restores the default placement"
    );
}

#[test]
fn wide_and_compact_layouts_keep_panel_and_editor_inside_the_viewport() {
    for size in [vec2(1280.0, 900.0), vec2(390.0, 760.0)] {
        let ctx = context();
        let mut app = VfApp::new();
        app.formula_typeset.open = true;
        app.bar.text = "(-y, x, 0)".into();
        app.state.set_formula("(-y, x, 0)".into());
        app_idle(&ctx, &mut app, size, 3);
        let out = app_output(&ctx, &mut app, size, Vec::new());
        let nodes = nodes(&out);
        assert!(
            nodes.iter().any(|(_, t)| t == "Typeset formula"),
            "the panel is reachable at {size:?}"
        );
        assert!(
            nodes
                .iter()
                .any(|(role, t)| *role == egui::Role::TextInput && t == "(-y, x, 0)"),
            "the formula editor stays usable at {size:?}"
        );
        for (role, text) in &nodes {
            if ["Typeset formula", "Close typeset formula", "Reset position"]
                .contains(&text.as_str())
            {
                let rect = node_rect(&out, text).expect("headings have bounds");
                assert!(
                    size.x >= rect.max.x && size.y >= rect.max.y,
                    "{role:?} {text} stays inside {size:?}: {rect:?}"
                );
            }
        }
    }
}

#[test]
fn app_wire_control_opens_and_closes_the_panel() {
    let ctx = context();
    let mut app = VfApp::new();
    app_idle(&ctx, &mut app, vec2(1280.0, 1000.0), 3);
    let out = app_output(&ctx, &mut app, vec2(1280.0, 1000.0), Vec::new());
    assert!(texts(&out).iter().any(|text| text == "Show equation"));
    assert!(!texts(&out).iter().any(|text| text == TOGGLE_SHOW));
    click_app_label(&ctx, &mut app, vec2(1280.0, 1000.0), "Show equation");
    assert!(app.formula_typeset.open, "the app toggle opens the panel");
    app_idle(&ctx, &mut app, vec2(1280.0, 1000.0), 3);
    let out = app_output(&ctx, &mut app, vec2(1280.0, 1000.0), Vec::new());
    assert!(
        nodes(&out).iter().any(|(_, t)| t == "Typeset formula"),
        "the panel is visible after toggling"
    );
    click_app_button(&ctx, &mut app, "Close typeset formula");
    let out = app_output(&ctx, &mut app, vec2(1280.0, 1000.0), Vec::new());
    assert!(
        !app.formula_typeset.open,
        "the close control dismisses the panel"
    );
    assert!(
        !nodes(&out).iter().any(|(_, t)| t == "Typeset formula"),
        "the dismissed panel is gone"
    );
}

#[test]
fn default_help_overlay_does_not_block_show_equation_and_keeps_undo_redo_rows() {
    let ctx = context();
    let mut app = VfApp::new();
    assert!(
        app.layout.help_visible,
        "first launch shows the viewport help overlay"
    );
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    let out = app_output(&ctx, &mut app, size, Vec::new());
    let show_equation = node_rect(&out, "Show equation").expect("Show equation is reachable");
    let overlay_title =
        node_rect(&out, "Mouse & keyboard").expect("the default help overlay is visible");
    assert!(
        overlay_title.min.x > show_equation.max.x,
        "the help overlay must stay clear of the Controls sidebar: overlay={overlay_title:?}, control={show_equation:?}",
    );
    let labels = texts(&out);
    for expected in [
        "Ctrl+Z",
        "Undo document edit (not while typing in a text field)",
        "Ctrl+Shift+Z",
        "Redo document edit (not while typing in a text field)",
    ] {
        assert!(
            labels.iter().any(|label| label == expected),
            "the default overlay must list {expected:?}: {labels:?}"
        );
    }

    click_app_label(&ctx, &mut app, size, "Show equation");
    assert!(
        app.formula_typeset.open,
        "the default-visible help overlay must not intercept Show equation"
    );
    app_idle(&ctx, &mut app, size, 3);
    let out = app_output(&ctx, &mut app, size, Vec::new());
    assert!(
        nodes(&out).iter().any(|(_, t)| t == "Typeset formula"),
        "Show equation opens the formula panel under the default help overlay"
    );
    assert!(
        app.layout.help_visible,
        "opening the panel leaves the help overlay visible"
    );
    let labels = texts(&out);
    for expected in [
        "Undo document edit (not while typing in a text field)",
        "Redo document edit (not while typing in a text field)",
    ] {
        assert!(
            labels.iter().any(|label| label == expected),
            "the help overlay still lists {expected:?} after opening the panel: {labels:?}"
        );
    }

    click_app_button(&ctx, &mut app, "Close typeset formula");
    let out = app_output(&ctx, &mut app, size, Vec::new());
    assert!(
        !app.formula_typeset.open,
        "closing the formula panel recovers the starting state"
    );
    assert!(
        texts(&out).iter().any(|text| text == "Mouse & keyboard"),
        "the default help overlay remains visible after recovery"
    );
}

#[test]
fn controls_equation_preference_survives_scalar_plot_in_wide_and_compact() {
    for (size, compact) in [(vec2(1280.0, 1000.0), false), (vec2(640.0, 900.0), true)] {
        let ctx = context();
        let mut app = VfApp::new();
        app.layout.help_visible = false;
        app_idle(&ctx, &mut app, size, 3);
        if compact {
            click_app_label(&ctx, &mut app, size, "Controls");
            app.sheet_expanded = vector_field_explorer::ui::layout::SheetSize::Expanded;
            app_idle(&ctx, &mut app, size, 3);
        }
        let controls = app_output(&ctx, &mut app, size, Vec::new());
        assert!(texts(&controls).iter().any(|text| text == "Show equation"));
        click_app_label(&ctx, &mut app, size, "Show equation");
        assert!(app.formula_typeset.open);

        app_idle(&ctx, &mut app, size, 6);
        let out = app_output(&ctx, &mut app, size, Vec::new());
        assert!(texts(&out).iter().any(|text| text == "Typeset formula"));
        assert!(!texts(&out).iter().any(|text| text == TOGGLE_SHOW));
        let panel_title = node_rect(&out, "Typeset formula").unwrap();
        let reset_button = node_rect(&out, "Reset position").unwrap();
        let drag_start = egui::pos2(reset_button.right() + 4.0, reset_button.center().y);
        let destination = drag_start + vec2(-32.0, 24.0);
        let _ = app_output(
            &ctx,
            &mut app,
            size,
            vec![
                egui::Event::PointerMoved(drag_start),
                egui::Event::PointerButton {
                    pos: drag_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let _ = app_output(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerMoved(destination)],
        );
        let _ = app_output(
            &ctx,
            &mut app,
            size,
            vec![egui::Event::PointerButton {
                pos: destination,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let moved = node_rect(
            &app_output(&ctx, &mut app, size, Vec::new()),
            "Typeset formula",
        )
        .expect("moved equation panel");
        assert_ne!(moved.min, panel_title.min, "the panel can be moved");

        click_app_label(&ctx, &mut app, size, "Curve y=f(x)");
        let scalar = app_output(&ctx, &mut app, size, Vec::new());
        assert!(!app.state.is_vector_mode());
        assert!(
            app.formula_typeset.open,
            "scalar Plot preserves the preference"
        );
        assert!(!texts(&scalar).iter().any(|text| text == "Typeset formula"));
        assert!(!texts(&scalar).iter().any(|text| text == "Show equation"));
        assert!(texts(&scalar)
            .iter()
            .any(|text| text.contains("unavailable")));

        click_app_label(&ctx, &mut app, size, "Vector field");
        app_idle(&ctx, &mut app, size, 6);
        let restored = app_output(&ctx, &mut app, size, Vec::new());
        assert!(app.state.is_vector_mode());
        assert!(app.formula_typeset.open);
        assert!(texts(&restored)
            .iter()
            .any(|text| text == "Typeset formula"));
        let restored_panel = node_rect(&restored, "Typeset formula").unwrap();
        assert_eq!(
            restored_panel.min, moved.min,
            "the moved panel restores in place"
        );
    }
}

/// F1 regression: in a non-Formula vector mode the formula bar short-circuits
/// before its mirror, so `bar.text` stays empty/stale. The panel must never
/// present that as the active formula; it must show the authoritative committed
/// source with a label making clear the bar is not the live editor here.
#[test]
fn non_formula_vector_mode_never_shows_empty_or_stale_formula_as_active() {
    let ctx = context();
    let mut app = VfApp::new();
    // A distinct committed formula so a stale bar can be detected.
    app.state.set_formula("(-y, x, 0)".into());
    let mut empty_sources = SourceScene::default();
    empty_sources.entries.clear();
    app.state.set_source_scene(empty_sources);
    // The bar mirror never ran in this mode: leave it at its empty default.
    app.bar.text.clear();
    assert!(app.state.set_field_mode(FieldMode::Sources));
    assert!(app.state.is_vector_mode());
    app.formula_typeset.open = true;
    app_idle(&ctx, &mut app, vec2(1280.0, 1000.0), 3);

    let out = app_output(&ctx, &mut app, vec2(1280.0, 1000.0), Vec::new());
    let shown = texts(&out).join("\n");
    // The committed formula is present, not an empty or stale bar string.
    assert!(
        shown.contains("-y") && shown.contains(" x") || shown.contains("-y, x"),
        "the authoritative committed formula is shown in Sources mode: {shown}"
    );
    // The separate reference must not be mistaken for an equation of Sources.
    assert!(
        shown.contains("Formula transfer unavailable")
            && shown.contains("Inactive Formula reference"),
        "the Sources equation is unavailable and the Formula reference is inactive: {shown}"
    );
    // The bar editor itself still holds the empty draft; it is untouched.
    assert!(
        app.bar.text.is_empty(),
        "the formula bar draft is not overwritten by the panel"
    );
}

/// F2 regression: a committed value smaller than 0.00005 must not be rendered
/// as `0`. Full-precision formatting, matching the field evaluator's
/// `format!("{value}")` substitution seam, keeps it non-zero and consistent.
#[test]
fn tiny_substituted_value_matches_field_evaluator_precision() {
    let mut params = ParameterSet::default();
    params.entries.push(Parameter {
        name: "k".into(),
        value: 0.00003,
        ..Parameter::default()
    });
    let formula = "(k*x, 0, 0)";
    let mut state = State::new(false);
    state.parameters = params.clone();
    state.set_formula(formula.into());
    let composed = composed_formula(formula, &state);
    let field_literal = format!("{}", 0.00003_f64);
    assert!(
        composed.iter().any(|line| line.contains(&field_literal)),
        "the panel uses the same full precision as the field evaluator ({field_literal}): {composed:?}"
    );
    assert!(
        !composed
            .iter()
            .any(|line| line.trim_start_matches("(").starts_with("0,")),
        "a sub-0.00005 value is not collapsed to zero: {composed:?}"
    );
}

#[test]
fn wrapped_vector_keeps_nested_component_parentheses() {
    let state = State::new(false);
    for formula in ["(sin((x+y)), (x+y), 0)", "sin((x+y)), (x+y), 0"] {
        assert_eq!(
            composed_formula(formula, &state),
            ["sin((x+y))", "(x+y)", "0"]
        );
    }
    assert_eq!(composed_formula("(sin(x))", &state), ["(sin(x))"]);
    assert_eq!(composed_formula("(x), (y)", &state), ["(x)", "(y)"]);
}

#[test]
fn a_fraction_typesets_in_the_scrollable_equation_panel() {
    let ctx = context();
    let mut app = VfApp::new();
    let formula = "(x+1)/(y+2), y, 0";
    let size = vec2(1280.0, 1000.0);
    app.bar.text = formula.to_owned();
    app.state.set_formula(formula.to_owned());
    assert!(app.state.parse_error.is_empty());
    assert_eq!(app.state.field.dimension, 3);
    app_idle(&ctx, &mut app, size, 3);
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);
    let output = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&output).join("\n");
    assert!(app.formula_typeset.open && shown.contains("Active formula"));
    assert!(
        !shown.contains("linear fallback"),
        "a supported fraction should typeset: {shown}"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_replaced_cas_vector_typesets_in_the_floating_equation_panel() {
    use vector_field_explorer::ui::cas_panel::Operation;

    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.cas_expanded = true;
    app.layout.cas_width = 460.0;
    app.state.set_mode(true);
    app.cas.input = "x*y".to_owned();
    app.cas.operation = Operation::Gradient;
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    assert_eq!(app.cas.copy_text(), Some("(y, x, 0)"));

    click_app_button(&ctx, &mut app, "Replace field");
    assert_eq!(app.state.active_source(), "(y, x, 0)");
    assert!(app.state.parse_error.is_empty());
    assert_eq!(app.state.field.dimension, 3);
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);
    let output = app_output(&ctx, &mut app, size, Vec::new());
    let shown = texts(&output).join("\n");
    assert!(app.formula_typeset.open && shown.contains("Active formula"));
    assert!(
        !shown.contains("linear fallback"),
        "the accepted CAS vector should typeset: {shown}"
    );
}

#[test]
fn equation_panel_shows_the_committed_typed_ode_rhs() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state.set_formula("(91*x, 92*y, 93*z)".into());
    let mut scene = app.state.ode.clone();
    scene.dimension = 3;
    scene.equations = ["2*y".into(), "-x".into(), "t-z".into()];
    app.state
        .set_ode_scene(scene)
        .expect("valid typed RHS fixture");
    let wide = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, wide, 3);
    click_app_label(&ctx, &mut app, wide, "ODE");
    assert_eq!(app.state.field_mode, FieldMode::Ode);
    click_app_button(&ctx, &mut app, "Open ODE");
    app_idle(&ctx, &mut app, wide, 3);
    replace_editor_text(&ctx, &mut app, wide, "-x", "-3*x");
    assert_eq!(app.state.ode.equations[1], "-3*x");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, wide, 3);
    assert!(app.formula_typeset.open);
    let out = app_output(&ctx, &mut app, wide, Vec::new());
    let painted = texts(&out);
    let shown = painted.join("\n");
    for expected in [
        "Live ODE RHS · 3D",
        "produce the trajectory",
        "integration time",
        "dx/dt = 2*y",
        "dy/dt = -3*x",
        "dz/dt = t-z",
    ] {
        assert!(shown.contains(expected), "missing {expected:?}: {shown}");
    }
    for dormant in ["91", "92", "93"] {
        assert!(
            !painted.iter().any(|text| text == dormant),
            "dormant Formula coefficient {dormant}: {shown}"
        );
    }
}

fn click_app_label(ctx: &egui::Context, app: &mut VfApp, size: egui::Vec2, label: &str) {
    if label == TOGGLE_SHOW || label == TOGGLE_HIDE {
        click_equation_toggle(ctx, app, size);
        return;
    }
    let out = app_output(ctx, app, size, Vec::new());
    let pos = node_rect(&out, label)
        .unwrap_or_else(|| panic!("{label:?} reachable: {:?}", nodes(&out)))
        .center();
    click_app_at(ctx, app, size, pos);
}

fn click_equation_toggle(ctx: &egui::Context, app: &mut VfApp, size: egui::Vec2) {
    if app.layout_mode == vector_field_explorer::ui::layout::LayoutMode::Compact
        && app.sheet != vector_field_explorer::ui::layout::SheetState::Controls
    {
        click_app_label(ctx, app, size, "Controls");
        app.sheet_expanded = vector_field_explorer::ui::layout::SheetSize::Expanded;
    }
    click_app_label(ctx, app, size, "Show equation");
}

fn replace_editor_text(
    ctx: &egui::Context,
    app: &mut VfApp,
    size: egui::Vec2,
    previous: &str,
    replacement: &str,
) {
    click_app_label(ctx, app, size, previous);
    let key = |key, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let _ = app_output(
        ctx,
        app,
        size,
        vec![
            key(egui::Key::A, egui::Modifiers::COMMAND),
            egui::Event::Paste(replacement.into()),
            key(egui::Key::Enter, egui::Modifiers::NONE),
        ],
    );
}

#[test]
fn equation_panel_labels_the_previous_typed_rhs_after_a_rejected_edit() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let wide = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, wide, 3);
    click_app_label(&ctx, &mut app, wide, "ODE");
    click_app_button(&ctx, &mut app, "Open ODE");
    app_idle(&ctx, &mut app, wide, 3);
    let solved = app.state.ode_solution.clone().expect("initial solution");
    let committed = app.state.ode.clone();

    replace_editor_text(&ctx, &mut app, wide, "-x", "missing_axis(");
    assert!(
        app.state.ode_error.is_some(),
        "the ODE editor rejects the draft"
    );
    assert_eq!(app.state.ode, committed);
    assert!(std::sync::Arc::ptr_eq(
        app.state.ode_solution.as_ref().unwrap(),
        &solved
    ));

    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, wide, 3);
    let out = app_output(&ctx, &mut app, wide, Vec::new());
    let shown = texts(&out).join("\n");
    assert!(shown.contains("Last committed ODE RHS"), "{shown}");
    assert!(shown.contains("dy/dt = -x"), "{shown}");
    assert!(
        shown.contains("trajectory comes from the last valid solve"),
        "{shown}"
    );
    assert!(!shown.contains("Live ODE RHS"), "{shown}");
    assert!(!shown.contains("dy/dt = missing_axis"), "{shown}");
    click_app_button(&ctx, &mut app, "Open in Formula");
    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.active_source(), "(y, -x)");
}

#[test]
fn compact_equation_panel_opens_from_controls_in_ode_mode() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let compact = vec2(640.0, 900.0);
    app_idle(&ctx, &mut app, compact, 3);
    assert_eq!(
        app.layout_mode,
        vector_field_explorer::ui::layout::LayoutMode::Compact
    );
    let mut scene = app.state.ode.clone();
    scene.dimension = 2;
    scene.equations = ["y".into(), "-x".into(), "0".into()];
    app.state
        .set_ode_scene(scene)
        .expect("valid typed RHS fixture");
    click_app_label(&ctx, &mut app, compact, "ODE");
    assert_eq!(app.state.field_mode, FieldMode::Ode);
    click_app_label(&ctx, &mut app, compact, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, compact, 3);
    let panel_open = app.formula_typeset.open;
    let labels = texts(&app_output(&ctx, &mut app, compact, Vec::new()));
    assert!(panel_open, "sheet={:?} labels={labels:?}", app.sheet);
    let shown = texts(&app_output(&ctx, &mut app, compact, Vec::new())).join("\n");
    assert!(shown.contains("Typeset formula"), "{shown}");
}

#[test]
fn current_field_ode_reports_the_live_formula_rhs_and_the_last_valid_trajectory() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let source = "(t, -3*x)";
    app.state.set_formula(source.into());
    let wide = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, wide, 3);
    click_app_label(&ctx, &mut app, wide, "ODE");
    click_app_button(&ctx, &mut app, "Open ODE");
    app_idle(&ctx, &mut app, wide, 3);
    click_app_label(&ctx, &mut app, wide, "Current field");
    assert_eq!(
        app.state.ode.source,
        vector_field_explorer::ode::OdeSource::CurrentField
    );
    let solution = app
        .state
        .ode_solution
        .clone()
        .expect("valid Current field solve");
    let sample = solution
        .sample_at(0, 1.0)
        .expect("trajectory at one second");
    assert!(
        (sample.position[0] - 1.5).abs() < 0.001,
        "dx/dt=t integrates from the default seed x=1"
    );
    app.clock.set_playing(false);
    app.clock.seek(7.25);
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, wide, 3);
    assert_eq!(app.state.time, 7.25);
    let valid_output = app_output(&ctx, &mut app, wide, Vec::new());
    let valid = texts(&valid_output);

    let summary = domain_summary(&app.state.domain, app.state.field.dimension >= 3);
    let rhs = format!(
        "Right-hand side: the live Formula field, {}D over its durable domain {summary}.",
        app.state.field.dimension
    );
    assert_eq!(app.state.field.dimension, 2, "the fixture is a 2D field");
    assert!(rhs.contains("2D over its durable domain"), "{rhs}");
    let time_explanation = "ODE integrates this field at solver-local time. Formula uses shared playback time, so no equation or Open in Formula transfer is offered.";

    assert!(
        valid.iter().any(|text| text == &rhs),
        "the panel identifies the live Formula RHS and domain; painted={valid:?}"
    );
    assert!(
        valid.iter().any(|text| text == time_explanation),
        "the panel explains solver-local versus shared playback time; painted={valid:?}"
    );
    assert!(
        !valid.iter().any(|text| text.contains("last valid solve")
            || text.contains("current Formula text is invalid")),
        "a valid solve has no last-valid notice: {valid:?}"
    );
    assert!(
        !nodes(&valid_output)
            .iter()
            .any(|(role, text)| *role == egui::Role::Button && text == "Open in Formula"),
        "Current field must not offer an Open in Formula action"
    );

    click_app_label(&ctx, &mut app, wide, "Formula");
    replace_editor_text(&ctx, &mut app, wide, source, "invalid_formula_marker(");
    assert!(!app.state.parse_error.is_empty());
    click_app_label(&ctx, &mut app, wide, "ODE");
    app_idle(&ctx, &mut app, wide, 3);
    assert!(app.formula_typeset.open);
    assert!(
        app.state.ode_error.is_some(),
        "Current field rejects the Formula edit"
    );
    assert!(std::sync::Arc::ptr_eq(
        app.state.ode_solution.as_ref().unwrap(),
        &solution
    ));
    let rejected_output = app_output(&ctx, &mut app, wide, Vec::new());
    let rejected = texts(&rejected_output);
    let invalid_notice = "The current Formula text is invalid; the trajectory comes from the last valid solve. The rejected text is not shown and no linear fallback is used.";

    assert!(
        rejected.iter().any(|text| text == &rhs),
        "the retained field still shows the durable RHS identity; painted={rejected:?}"
    );
    assert!(
        rejected.iter().any(|text| text == time_explanation),
        "the time explanation stays visible; painted={rejected:?}"
    );
    assert!(
        accesskit_has_text(&rejected_output, invalid_notice),
        "the rejected edit keeps the last-valid notice; painted={rejected:?}"
    );
    assert!(
        !accesskit_has_text(&valid_output, invalid_notice),
        "no invalid notice before the rejected edit: {valid:?}"
    );
    assert!(
        !rejected
            .iter()
            .any(|text| text == "invalid_formula_marker("),
        "the rejected Formula text is never painted: {rejected:?}"
    );
    assert!(
        !rejected
            .iter()
            .any(|text| text.contains("Committed vector formula")
                || text.contains("linear fallback")),
        "the panel must not show a substituted formula or linear fallback: {rejected:?}"
    );
    assert!(!valid.iter().any(|text| text == "7.25"), "{valid:?}");
    assert!(
        !nodes(&rejected_output)
            .iter()
            .any(|(role, text)| *role == egui::Role::Button && text == "Open in Formula"),
        "a rejected Current field edit must not offer an Open in Formula action"
    );
}

#[test]
fn current_field_ode_keeps_the_last_valid_notice_after_a_valid_formula_solve_failure() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let source = "(t, -3*x)";
    app.state.set_formula(source.into());
    let wide = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, wide, 3);
    click_app_label(&ctx, &mut app, wide, "ODE");
    click_app_button(&ctx, &mut app, "Open ODE");
    app_idle(&ctx, &mut app, wide, 3);
    click_app_label(&ctx, &mut app, wide, "Current field");
    assert_eq!(app.state.field_mode, FieldMode::Ode);
    assert_eq!(
        app.state.ode.source,
        vector_field_explorer::ode::OdeSource::CurrentField
    );
    let solution = app
        .state
        .ode_solution
        .clone()
        .expect("valid Current field solve");
    assert!(app.state.parse_error.is_empty());
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, wide, 3);

    // Edit the live Formula text to a valid 3D field while the ODE scene is
    // still 2D. The text parses, but the solver rejects the dimension mismatch
    // and retains the previous trajectory.
    click_app_label(&ctx, &mut app, wide, "Formula");
    replace_editor_text(&ctx, &mut app, wide, source, "(t, -3*x, 0)");
    click_app_label(&ctx, &mut app, wide, "ODE");
    app_idle(&ctx, &mut app, wide, 3);
    assert!(app.formula_typeset.open);
    assert_eq!(
        app.state.ode.source,
        vector_field_explorer::ode::OdeSource::CurrentField
    );

    assert!(
        app.state.parse_error.is_empty(),
        "the 3D Formula text parses: {}",
        app.state.parse_error
    );
    assert!(
        app.state.ode_error.is_some(),
        "the 2D Current-field scene cannot integrate the 3D field"
    );
    assert!(
        std::sync::Arc::ptr_eq(app.state.ode_solution.as_ref().unwrap(), &solution),
        "the last valid trajectory is retained"
    );

    let output = app_output(&ctx, &mut app, wide, Vec::new());
    let painted = texts(&output);
    let generic_notice = "The trajectory comes from the last valid solve.";
    let invalid_notice = "The current Formula text is invalid; the trajectory comes from the last valid solve. The rejected text is not shown and no linear fallback is used.";
    let summary = domain_summary(&app.state.domain, app.state.field.dimension >= 3);
    let rhs = format!(
        "Right-hand side: the live Formula field, {}D over its durable domain {summary}.",
        app.state.field.dimension
    );
    let time_explanation = "ODE integrates this field at solver-local time. Formula uses shared playback time, so no equation or Open in Formula transfer is offered.";

    assert!(
        accesskit_has_text(&output, generic_notice),
        "a valid text with a failed solve keeps the generic last-valid notice; painted={painted:?}"
    );
    assert!(
        !accesskit_has_text(&output, invalid_notice),
        "a valid text must not claim the Formula text is invalid; painted={painted:?}"
    );
    assert!(
        painted.iter().any(|text| text == &rhs),
        "the retained field still shows the durable RHS identity; painted={painted:?}"
    );
    assert!(
        painted.iter().any(|text| text == time_explanation),
        "the time explanation stays visible; painted={painted:?}"
    );
    assert!(
        !nodes(&output)
            .iter()
            .any(|(role, text)| *role == egui::Role::Button && text == "Open in Formula"),
        "Current field must not offer an Open in Formula action"
    );
}

#[test]
fn compact_current_field_equation_opens_and_explains_the_live_formula_field() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let source = "(t, -3*x)";
    app.state.set_formula(source.into());
    let compact = vec2(640.0, 900.0);
    app_idle(&ctx, &mut app, compact, 3);
    click_app_label(&ctx, &mut app, compact, "ODE");
    click_app_label(&ctx, &mut app, compact, "Open ODE");
    app.sheet_expanded = vector_field_explorer::ui::layout::SheetSize::Expanded;
    app_idle(&ctx, &mut app, compact, 3);
    click_app_label(&ctx, &mut app, compact, "Current field");
    assert_eq!(
        app.state.ode.source,
        vector_field_explorer::ode::OdeSource::CurrentField
    );
    click_app_label(&ctx, &mut app, compact, TOGGLE_SHOW);
    app.sheet_expanded = vector_field_explorer::ui::layout::SheetSize::Collapsed;
    app_idle(&ctx, &mut app, compact, 3);
    assert!(app.formula_typeset.open);

    let shown = texts(&app_output(&ctx, &mut app, compact, Vec::new())).join("\n");
    assert!(shown.contains("Typeset formula"), "{shown}");
    let summary = domain_summary(&app.state.domain, app.state.field.dimension >= 3);
    let rhs = format!(
        "Right-hand side: the live Formula field, {}D over its durable domain {summary}.",
        app.state.field.dimension
    );
    assert!(shown.contains(&rhs), "compact panel missing RHS: {shown}");
    assert!(
        shown.contains("ODE integrates this field at solver-local time."),
        "compact panel missing the time explanation: {shown}"
    );
}

#[test]
fn open_in_formula_transfers_the_committed_ode_rhs() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    let mut scene = app.state.ode.clone();
    scene.equations = ["y+t".into(), "-2*x".into(), "z".into()];
    app.state.set_ode_scene(scene).expect("valid typed RHS");
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "ODE");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);
    app.clock.set_playing(false);
    app.clock.seek(0.75);
    let shown = texts(&app_output(&ctx, &mut app, size, Vec::new())).join("\n");
    assert!(shown.contains("shared playback time for t"), "{shown}");
    assert!(shown.contains("The trajectory stays in ODE"), "{shown}");
    click_app_button(&ctx, &mut app, "Open in Formula");
    assert_eq!(app.state.field_mode, FieldMode::Formula);
    assert_eq!(app.state.active_source(), "(y+t, -2*x)");
    assert_eq!(app.state.field.dimension, 2);
    assert!(app.state.parse_error.is_empty());
    assert_eq!(app.state.time, 0.75);
    for (point, time) in [
        (glam::Vec3::new(2.0, 3.0, 9.0), app.state.time),
        (glam::Vec3::new(-1.0, 4.0, 9.0), 1.25),
    ] {
        let expected = glam::Vec3::new(point.y + time, -2.0 * point.x, 0.0);
        assert_eq!(app.state.field.eval3_at(point, time), Some(expected));
    }
}

#[test]
fn ode_transfer_does_not_bind_a_formula_parameter_to_the_rhs() {
    let ctx = context();
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.state
        .commit_parameters(ParameterSet {
            entries: vec![Parameter {
                name: "gain".into(),
                value: 2.0,
                step: 1.0,
                ..Parameter::default()
            }],
            ..ParameterSet::default()
        })
        .expect("valid Formula parameters");
    let mut scene = app.state.ode.clone();
    scene.equations[0] = "gain*x".into();
    // The solver may retain the finite seed when an RHS cannot be evaluated.
    // Formula could bind gain, which would make this a different model.
    app.state
        .set_ode_scene(scene)
        .expect("ODE retains the finite seed");
    let size = vec2(1280.0, 1000.0);
    app_idle(&ctx, &mut app, size, 3);
    click_app_label(&ctx, &mut app, size, "ODE");
    click_app_button(&ctx, &mut app, TOGGLE_SHOW);
    app_idle(&ctx, &mut app, size, 3);
    let shown = texts(&app_output(&ctx, &mut app, size, Vec::new())).join("\n");
    assert!(
        shown.contains("These ODE equations cannot be opened in Formula."),
        "{shown}"
    );
    assert!(!shown.contains("Open in Formula"), "{shown}");
}

#[test]
fn committed_ode_rhs_transfers_without_a_solved_trajectory() {
    for solve_error in [None, Some("trajectory solve failed".to_owned())] {
        let ctx = context();
        let mut app = VfApp::new();
        app.layout.help_visible = false;
        let mut scene = app.state.ode.clone();
        scene.equations = ["y+t".into(), "-2*x".into(), "0".into()];
        app.state.set_ode_scene(scene).expect("valid typed RHS");
        let size = vec2(1280.0, 1000.0);
        app_idle(&ctx, &mut app, size, 3);
        click_app_label(&ctx, &mut app, size, "ODE");
        app_idle(&ctx, &mut app, size, 3);

        // Fixture: the scene is still committed, but its runtime trajectory
        // is unavailable. The Equation launcher and transfer are normal clicks.
        app.state.ode_solution = None;
        let status = if solve_error.is_some() {
            "Trajectory unavailable. The ODE workbench reports an error."
        } else {
            "No solved trajectory is available."
        };
        app.state.ode_error = solve_error;
        click_app_button(&ctx, &mut app, TOGGLE_SHOW);
        app_idle(&ctx, &mut app, size, 3);
        assert!(app.state.ode_solution.is_none());

        let shown = texts(&app_output(&ctx, &mut app, size, Vec::new())).join("\n");
        assert!(shown.contains("Committed ODE RHS · 2D"), "{shown}");
        assert!(shown.contains("dx/dt = y+t"), "{shown}");
        assert!(shown.contains(status), "{shown}");
        click_app_button(&ctx, &mut app, "Open in Formula");
        assert_eq!(app.state.field_mode, FieldMode::Formula);
        assert_eq!(app.state.active_source(), "(y+t, -2*x)");
        assert!(app.state.parse_error.is_empty());
    }
}
