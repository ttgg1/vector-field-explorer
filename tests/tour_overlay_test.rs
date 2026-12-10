//! Guided-tour overlay, keyboard and Help-entry coverage (#99 slice B).
//!
//! The model and stop table are covered by `tests/tour_test.rs`. These tests
//! drive the real app frame so the overlay, the session-only progress value,
//! the normal layout toggles and the keyboard routing are all exercised
//! together.

use eframe::egui;

use crate::support;
use vector_field_explorer::VfApp;
use vector_field_explorer::tour::{AdvanceRule, TOUR};
use vector_field_explorer::ui::menu::MenuAction;
use vector_field_explorer::ui::tour_overlay::advance_ready;

struct Harness {
    ctx: egui::Context,
    app: VfApp,
    width: f32,
    height: f32,
}

impl Harness {
    fn new(width: f32, height: f32) -> Self {
        let ctx = support::context();
        ctx.enable_accesskit();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let mut app = VfApp::new();
        // The persistent first-launch help overlay would add unrelated text to
        // every card assertion. It is independent of the tour.
        app.layout.help_visible = false;
        Self {
            ctx,
            app,
            width,
            height,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(self.width, self.height),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut self.app, ui, &mut frame),
        );
        out.textures_delta.clear();
        out
    }

    fn idle(&mut self) -> egui::FullOutput {
        for _ in 0..3 {
            self.frame(Vec::new());
        }
        self.frame(Vec::new())
    }

    fn key(&mut self, key: egui::Key) -> egui::FullOutput {
        self.frame(vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }])
    }

    fn click(&mut self, pos: egui::Pos2) -> egui::FullOutput {
        let pointer = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![egui::Event::PointerMoved(pos), pointer(true)]);
        self.frame(vec![pointer(false)])
    }

    fn start(&mut self) {
        self.app
            .apply_menu_action_for_test(MenuAction::StartTour, &self.ctx);
    }
}

/// Move the live progress to the stop with `id` without painting a frame; the
/// next frame's prepare phase sees the changed index, exactly like Next/Back.
fn go_to(h: &mut Harness, id: &str) {
    let progress = h.app.tour.as_mut().expect("the tour is active");
    let target = TOUR
        .iter()
        .position(|stop| stop.id == id)
        .expect("the stop exists in the tour table");
    while progress.index() < target {
        progress.advance();
    }
    while progress.index() > target {
        progress.back();
    }
}

fn index(h: &Harness) -> usize {
    h.app
        .tour
        .as_ref()
        .expect("the tour is active or finished")
        .index()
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

fn text_input_value(out: &egui::FullOutput, value: &str) -> Option<egui::Rect> {
    out.platform_output
        .accesskit_update
        .as_ref()?
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.role() == egui::Role::TextInput && node.value() == Some(value)).then(|| {
                let b = node.bounds().expect("text input bounds");
                egui::Rect::from_min_max(
                    egui::pos2(b.x0 as f32, b.y0 as f32),
                    egui::pos2(b.x1 as f32, b.y1 as f32),
                )
            })
        })
}

fn node_rect(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    out.platform_output
        .accesskit_update
        .as_ref()?
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.label() == Some(label) || node.value() == Some(label)).then(|| {
                let b = node.bounds().expect("widget bounds");
                egui::Rect::from_min_max(
                    egui::pos2(b.x0 as f32, b.y0 as f32),
                    egui::pos2(b.x1 as f32, b.y1 as f32),
                )
            })
        })
}

fn widget_rects(out: &egui::FullOutput) -> Vec<(egui::Role, String, egui::Rect)> {
    let Some(update) = out.platform_output.accesskit_update.as_ref() else {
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
            Some((
                node.role(),
                label,
                egui::Rect::from_min_max(
                    egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                    egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                ),
            ))
        })
        .collect()
}

fn find_widget(out: &egui::FullOutput, label: &str) -> Option<(egui::Role, String, egui::Rect)> {
    widget_rects(out)
        .into_iter()
        .find(|(_, text, _)| text == label)
}

fn find_option(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    widget_rects(out)
        .into_iter()
        .find(|(role, text, _)| *role != egui::Role::ComboBox && text == label)
        .map(|(_, _, rect)| rect)
}

fn combo_for_label(out: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    let label_rect = find_widget(out, label)?.2;
    widget_rects(out)
        .into_iter()
        .filter(|(role, _, _)| *role == egui::Role::ComboBox)
        .filter(|(_, _, rect)| (rect.center().y - label_rect.center().y).abs() < 8.0)
        .filter(|(_, _, rect)| rect.left() >= label_rect.right() - 2.0)
        .min_by(|a, b| a.2.left().total_cmp(&b.2.left()))
        .map(|(_, _, rect)| rect)
}

/// Scroll the Controls body until `label` is inside the screen. The guided tour
/// anchors to real controls but does not guarantee that a tall Controls panel
/// has already scrolled them into the viewport.
fn scroll_controls(h: &mut Harness, delta: f32) {
    let scroll_pos = if h.width > 700.0 {
        egui::pos2(80.0, h.height * 0.25)
    } else {
        egui::pos2(8.0, h.height * 0.5)
    };
    h.frame(vec![
        egui::Event::PointerMoved(scroll_pos),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, delta),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
}

fn scroll_until_visible(h: &mut Harness, label: &str) {
    for _ in 0..20 {
        let out = h.idle();
        let rect = node_rect(&out, label)
            .unwrap_or_else(|| panic!("{label:?} is painted while scrolling"));
        // Keep a clear margin above the compact tab/status bars so a control
        // clipped by the bottom sheet is actually clickable.
        if h.ctx.content_rect().contains_rect(rect)
            && rect.top() > 40.0
            && rect.bottom() < h.height - 40.0
        {
            return;
        }
        let delta = if rect.center().y > h.height * 0.5 {
            -280.0
        } else {
            280.0
        };
        scroll_controls(h, delta);
    }
    panic!("{label:?} never scrolled into the viewport");
}

fn click_at(h: &mut Harness, pos: egui::Pos2) {
    let pointer = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.frame(vec![pointer(true)]);
    h.frame(vec![pointer(false)]);
}

fn select_editing(h: &mut Harness, option: &str) {
    let out = h.idle();
    let combo =
        combo_for_label(&out, "Editing").expect("the Sources inspector shows an Editing picker");
    click_at(h, combo.center());
    let mut out = h.frame(Vec::new());
    if find_option(&out, option).is_none() {
        click_at(h, combo.center());
        out = h.frame(Vec::new());
    }
    let target = find_option(&out, option)
        .unwrap_or_else(|| panic!("the Editing picker offers {option:?}"))
        .center();
    click_at(h, target);
    h.idle();
}

fn edit_spin(h: &mut Harness, label: &str, text: &str) {
    let out = h.idle();
    let label_rect = find_widget(&out, label)
        .unwrap_or_else(|| panic!("the inspector paints {label}"))
        .2;
    let spin = widget_rects(&out)
        .into_iter()
        .filter(|(role, _, _)| *role == egui::Role::SpinButton)
        .filter(|(_, _, rect)| (rect.center().y - label_rect.center().y).abs() < 8.0)
        .filter(|(_, _, rect)| rect.left() >= label_rect.right() - 2.0)
        .min_by(|a, b| a.2.left().total_cmp(&b.2.left()))
        .unwrap_or_else(|| panic!("{label} has a spin button"))
        .2;
    h.click(egui::pos2(spin.center().x, spin.top() + 4.0));
    // The focus frame selects the current text; type on the next frame.
    h.idle();
    h.frame(vec![egui::Event::Text(text.to_owned())]);
    h.frame(vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    h.idle();
}

fn painted_text(out: &egui::FullOutput) -> String {
    texts(out).join("\n")
}

fn expected_probe_readout(
    status: &vector_field_explorer::field_probe::IntegralStatus,
    samples: u32,
) -> String {
    use vector_field_explorer::field_probe::IntegralStatus;
    match status {
        IntegralStatus::Estimate { value, error } => {
            format!("{value:.4} ± {error:.4} ({samples} samples)")
        }
        IntegralStatus::Unresolved { reason } => {
            format!("unresolved: {reason} ({samples} samples)")
        }
        IntegralStatus::Singular { reason } => {
            format!("singular: {reason} ({samples} samples)")
        }
    }
}

#[test]
fn flux_stop_anchors_to_the_real_integral_surface_control_in_wide_and_compact_layouts() {
    use vector_field_explorer::source_scene::FieldMode;

    for (width, height) in [(1200.0, 800.0), (360.0, 640.0)] {
        let mut h = Harness::new(width, height);
        // The app's real default is the Formula adapter, which cannot supply a
        // probe field. The probes stop must reach a probe-capable adapter
        // through the shipped mode switch without the test forcing Sources.
        assert_eq!(
            h.app.state.field_mode,
            FieldMode::Formula,
            "{width} pt: the test starts from the shipped default adapter"
        );
        h.start();
        h.idle();
        go_to(&mut h, "probes");
        // The tour opens the Controls panel/sheet, switches the adapter and
        // reveals the Field probes body; the scroll request then brings the
        // Add sphere row into view.
        for _ in 0..8 {
            h.frame(Vec::new());
        }
        let out = h.frame(Vec::new());
        assert_eq!(
            h.app.state.field_mode,
            FieldMode::Sources,
            "{width} pt: the probes stop switches to a probe-capable adapter"
        );
        let add = node_rect(&out, "Add sphere")
            .unwrap_or_else(|| panic!("{width} pt: the tour reveals the real Add sphere control"));
        let rect = h
            .app
            .tour_highlight_rect_for_test()
            .unwrap_or_else(|| panic!("{width} pt: the flux anchor resolves"));
        assert!(
            rect.width() > 0.0 && rect.height() > 0.0,
            "{width} pt: the highlight is non-empty"
        );
        assert!(
            (rect.center() - add.center()).length() < 2.0,
            "{width} pt: the highlight {rect:?} covers the Add sphere control {add:?}"
        );
    }
}

#[test]
fn probe_size_changes_the_committed_measurement_with_undo() {
    use vector_field_explorer::source_scene::{FieldMode, SourceDisplay, SourceKindTag};
    use vector_field_explorer::sources::SourceKind;

    // 360 pt still selects the Compact layout; the taller viewport lets the
    // expanded Controls sheet show the whole measurement card.
    for (width, height) in [(1200.0, 800.0), (360.0, 1000.0)] {
        let mut h = Harness::new(width, height);
        // An enclosed charge supplies a sampleable electric flux in both
        // layouts, reached through the real tour entry point.
        let mut charge = SourceKindTag::PointCharge.default_source();
        charge.kind = SourceKind::PointCharge { charge: 1.0 };
        let mut scene = h.app.state.sources.clone();
        scene.entries.clear();
        scene.display = SourceDisplay::Electric;
        scene.add(charge).unwrap();
        h.app.state.set_source_scene(scene);

        h.start();
        h.idle();
        go_to(&mut h, "probes");
        for _ in 0..8 {
            h.frame(Vec::new());
        }
        let out = h.frame(Vec::new());
        if width <= 700.0 {
            // The compact Controls sheet opens at its default height; expand it
            // as a user would so the whole card is reachable.
            h.app.sheet_expanded = vector_field_explorer::ui::layout::SheetSize::Expanded;
            h.idle();
        }
        assert_eq!(
            h.app.state.field_mode,
            FieldMode::Sources,
            "{width} pt: the probes stop reaches a sampleable adapter"
        );
        assert!(
            node_rect(&out, "Add sphere").is_some(),
            "{width} pt: the tour reveals the real Add sphere"
        );
        // The compact tour card can sit over the bottom sheet's real control.
        // Dismiss the overlay after reaching the stop, then use the same real
        // Add sphere control directly.
        h.key(egui::Key::Escape);
        h.idle();
        assert!(
            h.app.tour.as_ref().is_some_and(|tour| tour.is_finished()),
            "{width} pt: Escape dismisses the tour card"
        );
        scroll_until_visible(&mut h, "Add sphere");
        let out = h.idle();
        let add = node_rect(&out, "Add sphere")
            .unwrap_or_else(|| panic!("{width} pt: the real Add sphere is painted"));
        // Click near the top of the row; the compact sheet clips the bottom of
        // the last visible row just above the tab/status bars.
        h.click(egui::pos2(add.center().x, add.top() + 5.0));
        h.idle();
        assert_eq!(
            h.app.state.probe_surfaces().len(),
            1,
            "{width} pt: the real Add sphere control adds a surface"
        );

        // Read the measurement from the card before opening any geometry. The
        // compact sheet clips the rows below Add sphere, so scroll the sheet
        // until the card's readout and geometry header are visible.
        if width <= 700.0 {
            for _ in 0..4 {
                scroll_controls(&mut h, -280.0);
                h.idle();
            }
        }
        scroll_until_visible(&mut h, "Geometry & sampling");
        let out = h.idle();
        let before = h
            .app
            .state
            .probe_surface_report(0)
            .expect("the open section builds a report")
            .clone();
        let before_geometry = h.app.state.probe_surfaces()[0];
        let before_text = painted_text(&out);
        assert!(
            before_text.contains("Flux"),
            "{width} pt: the card names Flux before geometry: {before_text}"
        );
        assert!(
            before_text.contains(&expected_probe_readout(&before.status, before.samples)),
            "{width} pt: the card paints the public reading before geometry: {before_text}"
        );

        // Change the size under Geometry & sampling and let the committed
        // report refresh.
        scroll_until_visible(&mut h, "Geometry & sampling");
        let out = h.idle();
        let geometry = find_widget(&out, "Geometry & sampling")
            .unwrap_or_else(|| panic!("{width} pt: the card exposes Geometry & sampling"))
            .2
            .center();
        h.click(geometry);
        h.idle();
        scroll_until_visible(&mut h, "size");
        edit_spin(&mut h, "size", "2");
        for _ in 0..3 {
            h.idle();
        }
        let after_geometry = h.app.state.probe_surfaces()[0];
        assert_ne!(
            after_geometry, before_geometry,
            "{width} pt: the size edit reaches the committed surface"
        );
        let after = h
            .app
            .state
            .probe_surface_report(0)
            .expect("the committed size refreshes the report")
            .clone();

        // Collapse geometry: the refreshed reading stays painted from the card.
        scroll_until_visible(&mut h, "Geometry & sampling");
        let out = h.idle();
        let geometry = find_widget(&out, "Geometry & sampling")
            .unwrap_or_else(|| panic!("{width} pt: the geometry header stays exposed"))
            .2
            .center();
        h.click(geometry);
        h.idle();
        let out = h.idle();
        let after_text = painted_text(&out);
        assert!(
            after_text.contains(&expected_probe_readout(&after.status, after.samples)),
            "{width} pt: the painted reading matches the refreshed public report: {after_text}"
        );

        // Undo restores the prior geometry and its reading.
        assert!(
            h.app.undo_document(&h.ctx),
            "{width} pt: the size edit is undoable"
        );
        h.idle();
        assert_eq!(
            h.app.state.probe_surfaces()[0],
            before_geometry,
            "{width} pt: Undo restores the prior sphere size"
        );
        let restored = h
            .app
            .state
            .probe_surface_report(0)
            .expect("the restored geometry refreshes the report")
            .clone();
        assert_eq!(
            restored.status, before.status,
            "{width} pt: Undo restores the prior reading"
        );
        scroll_until_visible(&mut h, "Flux");
        let out = h.idle();
        assert!(
            painted_text(&out).contains(&expected_probe_readout(&before.status, before.samples)),
            "{width} pt: the restored reading is painted"
        );
    }
}

#[test]
fn probe_stop_explains_when_only_the_scalar_plot_view_is_available() {
    use vector_field_explorer::plot::PlotKind;

    let mut h = Harness::new(1200.0, 800.0);
    // The scalar plot view has no vector field, and switching the field adapter
    // alone cannot restore one. The card must name the next step instead of
    // presenting a dead Field probes section.
    h.app.state.set_plot_kind(PlotKind::Curve2D);
    h.start();
    h.idle();
    go_to(&mut h, "probes");
    let out = h.frame(Vec::new());
    let text = texts(&out).join("\n");
    assert!(
        text.contains("Switch back to the vector view to use Field probes."),
        "the card explains how to reach the probes: {text}"
    );
    assert!(
        h.app.tour_highlight_rect_for_test().is_none(),
        "an unavailable Field probes body produces no anchor"
    );
}

#[test]
fn an_absent_integral_control_does_not_fall_back_to_the_whole_panel() {
    let mut h = Harness::new(1200.0, 800.0);
    h.app
        .state
        .set_field_mode(vector_field_explorer::source_scene::FieldMode::Sources);
    h.start();
    h.idle();
    go_to(&mut h, "probes");
    for _ in 0..8 {
        h.frame(Vec::new());
    }
    assert!(
        h.app.tour_highlight_rect_for_test().is_some(),
        "the control is visible first"
    );

    // Closing the Controls panel leaves the control absent. The tour must not
    // fabricate a highlight from the panel rectangle or reopen the panel.
    h.app.layout.toggle_controls();
    for _ in 0..4 {
        h.frame(Vec::new());
    }
    assert!(
        h.app.tour_highlight_rect_for_test().is_none(),
        "an absent integral control produces no anchor"
    );
    assert!(
        !h.app.layout.controls_expanded,
        "the user's close is respected for the rest of the stop"
    );
}

#[test]
fn starting_the_tour_changes_only_the_probe_adapter_and_records_one_undoable_switch() {
    use vector_field_explorer::source_scene::FieldMode;

    let mut h = Harness::new(1200.0, 800.0);
    h.idle();

    let document = h.app.capture_document_for_test();
    assert_eq!(
        document.view.field_mode,
        FieldMode::Formula,
        "the default document starts in Formula"
    );
    let history = h.app.history_len();
    let redo = h.app.history_redo_len();

    h.start();
    assert_eq!(index(&h), 0);
    for _ in 0..TOUR.len() {
        h.frame(Vec::new());
        h.app.tour.as_mut().expect("tour progress").advance();
    }
    h.frame(Vec::new());
    assert!(
        h.app
            .tour
            .as_ref()
            .is_some_and(|progress| progress.is_finished()),
        "advancing past the last stop finishes the session tour"
    );

    let after = h.app.capture_document_for_test();
    // The probes stop deliberately switches to a probe-capable adapter through
    // the shipped `set_field_mode` seam. Nothing else in the view record may
    // change: the formula, domain, probes and every durable scene stay exact.
    let mut expected_view = document.view.clone();
    expected_view.field_mode = FieldMode::Sources;
    assert_eq!(
        after.view, expected_view,
        "the only view change is the documented probes-step adapter switch"
    );
    assert_eq!(
        after.parameters, document.parameters,
        "the tour must not mutate named parameters"
    );
    assert_eq!(
        after.appearance, document.appearance,
        "the tour must not mutate appearance"
    );
    // The adapter switch re-frames the camera for the new scene; the pose is
    // otherwise untouched.
    let mut expected_camera = document.camera.clone();
    expected_camera.scale = after.camera.scale;
    expected_camera.ortho_zoom = after.camera.ortho_zoom;
    assert_eq!(
        after.camera, expected_camera,
        "the adapter switch may re-frame but must not orbit or move the camera"
    );
    assert_eq!(
        h.app.history_len(),
        history + 1,
        "the one deliberate adapter switch is the only undo entry"
    );
    assert_eq!(
        h.app.history_redo_len(),
        redo,
        "walking the tour forward records no redo entry"
    );
}

#[test]
fn next_and_back_follow_the_stop_table() {
    let mut h = Harness::new(1200.0, 800.0);
    h.start();
    h.idle();
    assert_eq!(index(&h), 0);
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        TOUR[0].id
    );

    h.key(egui::Key::Enter);
    assert_eq!(index(&h), 1);
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        TOUR[1].id
    );

    h.key(egui::Key::ArrowRight);
    assert_eq!(index(&h), 2);
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        TOUR[2].id
    );

    // The fourth stop waits on `Changed("camera_fit")`; navigation still lands
    // on it, but Enter alone cannot move past it in this test.
    h.key(egui::Key::Enter);
    assert_eq!(index(&h), 3);
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        TOUR[3].id
    );

    h.key(egui::Key::ArrowLeft);
    assert_eq!(index(&h), 2);
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        TOUR[2].id
    );

    h.key(egui::Key::ArrowLeft);
    assert_eq!(index(&h), 1);
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        TOUR[1].id
    );
}

#[test]
fn escape_dismisses_and_the_menu_restarts_at_the_first_stop() {
    let mut h = Harness::new(1200.0, 800.0);
    h.start();
    h.idle();
    h.key(egui::Key::Enter);
    assert_eq!(index(&h), 1);

    let out = h.key(egui::Key::Escape);
    assert!(
        h.app.tour.as_ref().unwrap().is_finished(),
        "Escape ends the tour for the session"
    );
    assert_eq!(h.app.tour.as_ref().unwrap().current(), None);
    assert!(
        !texts(&out).iter().any(|text| text == TOUR[1].title),
        "the card is gone after dismissal"
    );

    h.app
        .apply_menu_action_for_test(MenuAction::StartTour, &h.ctx);
    assert_eq!(index(&h), 0);
    assert!(!h.app.tour.as_ref().unwrap().is_finished());
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        TOUR[0].id
    );
}

#[test]
fn changed_rule_advances_only_after_the_control_changes() {
    let rule = AdvanceRule::Changed("play");
    assert!(
        !advance_ready(rule, Some("false"), Some("false")),
        "an unchanged value keeps the stop"
    );
    assert!(
        advance_ready(rule, Some("false"), Some("true")),
        "a real change satisfies the stop"
    );
    assert!(
        !advance_ready(rule, None, Some("true")),
        "no snapshot is not a change"
    );
    assert!(
        !advance_ready(rule, Some("false"), None),
        "an unavailable value cannot satisfy the stop"
    );
    assert!(
        advance_ready(AdvanceRule::Next, None, None),
        "explicit Next stops are always ready"
    );
}

#[test]
fn opening_a_collapsed_panel_uses_the_normal_layout_toggle() {
    let mut h = Harness::new(1200.0, 800.0);
    h.app.layout.presets_expanded = false;
    h.idle();

    let mut expected = h.app.layout.clone();
    expected.toggle_presets();

    h.start();
    h.frame(Vec::new());
    h.key(egui::Key::Enter);
    assert_eq!(index(&h), 1, "the Presets stop is current");
    h.frame(Vec::new());

    assert!(
        h.app.layout.presets_expanded,
        "the tour opens the collapsed target panel"
    );
    assert_eq!(
        h.app.layout, expected,
        "the tour must go through LayoutState::toggle_presets, not a parallel path"
    );
}

#[test]
fn resolved_anchor_paints_a_highlight() {
    let mut h = Harness::new(1200.0, 800.0);
    h.start();
    h.idle();
    go_to(&mut h, "presets");
    h.frame(Vec::new());

    let rect = h
        .app
        .tour_highlight_rect_for_test()
        .expect("a resolved anchor paints a highlight");
    assert!(
        rect.width() > 0.0 && rect.height() > 0.0,
        "the highlight must cover the real panel rect, got {rect:?}"
    );
}

#[test]
fn closing_the_target_panel_keeps_it_closed_for_the_rest_of_the_stop() {
    let mut h = Harness::new(1200.0, 800.0);
    h.app.layout.presets_expanded = false;
    h.start();
    h.idle();

    go_to(&mut h, "presets");
    h.frame(Vec::new());
    assert!(
        h.app.layout.presets_expanded,
        "the tour opens the stop's panel on its first frame"
    );

    // The user closes the panel the tour opened. It must stay closed: the tour
    // only opens a target once per stop, never every frame.
    h.app.layout.toggle_presets();
    assert!(!h.app.layout.presets_expanded);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert!(
        !h.app.layout.presets_expanded,
        "closing the panel must not have it yanked back open while the stop is current"
    );
    assert_eq!(
        h.app.tour.as_ref().unwrap().current().unwrap().id,
        "presets",
        "the same stop is still current"
    );

    // A later stop that needs the same panel opens it again.
    go_to(&mut h, "saved_scenes");
    h.frame(Vec::new());
    assert!(
        h.app.layout.presets_expanded,
        "the next stop that needs Presets opens it again"
    );
}

#[test]
fn closing_the_compact_sheet_keeps_it_closed_for_the_rest_of_the_stop() {
    use vector_field_explorer::ui::layout::SheetState;

    let mut h = Harness::new(360.0, 640.0);
    h.start();
    h.idle();

    go_to(&mut h, "presets");
    h.frame(Vec::new());
    assert_eq!(
        h.app.sheet,
        SheetState::Presets,
        "compact mode opens the stop's sheet"
    );

    h.app.sheet.close();
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert_eq!(
        h.app.sheet,
        SheetState::None,
        "the tour must not force the closed sheet open every frame"
    );

    go_to(&mut h, "saved_scenes");
    h.frame(Vec::new());
    assert_eq!(
        h.app.sheet,
        SheetState::Presets,
        "the next stop that needs Presets opens the sheet again"
    );
}

#[test]
fn camera_stop_continues_only_after_fit_domain() {
    let mut h = Harness::new(1200.0, 800.0);
    h.start();
    h.idle();
    go_to(&mut h, "viewport");
    h.frame(Vec::new());
    let viewport_index = index(&h);

    // Orbiting is exploration; the card asks for Fit domain to continue.
    h.app.orbit.yaw += 0.4;
    h.frame(Vec::new());
    h.key(egui::Key::Enter);
    assert_eq!(
        index(&h),
        viewport_index,
        "a free orbit must not continue the viewport stop"
    );

    // Fit domain produces the framing change the card names.
    h.key(egui::Key::F);
    h.key(egui::Key::Enter);
    assert_eq!(
        index(&h),
        viewport_index + 1,
        "Fit domain continues the viewport stop"
    );
}

#[test]
fn unresolved_anchor_still_shows_the_card_without_a_highlight() {
    let mut h = Harness::new(1200.0, 800.0);
    h.start();
    h.idle();

    // The Maxwell panel body only exists in the Maxwell adapter. The tour must
    // not switch adapters or invent a rectangle; it shows the card plain.
    while h.app.tour.as_ref().unwrap().current().unwrap().id != "maxwell" {
        h.app.tour.as_mut().unwrap().advance();
    }
    assert_ne!(
        h.app.state.field_mode,
        vector_field_explorer::source_scene::FieldMode::Maxwell
    );
    let out = h.frame(Vec::new());

    assert!(
        texts(&out)
            .iter()
            .any(|text| text == "Maxwell teaching case"),
        "the card still renders from the stop table"
    );
    assert!(
        h.app.tour_highlight_rect_for_test().is_none(),
        "an unresolved anchor must not fabricate a highlight"
    );
    let nodes = out
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit is enabled for this harness");
    assert!(
        nodes
            .nodes
            .iter()
            .any(|(_, node)| node.role() == egui::Role::Dialog),
        "the card is exposed as a dialog"
    );
    assert!(
        nodes.nodes.iter().any(|(_, node)| {
            node.label() == Some("Maxwell teaching case")
                || node.value() == Some("Maxwell teaching case")
        }),
        "the card dialog carries its title"
    );
}

#[test]
fn compact_layout_keeps_the_card_on_screen() {
    let mut h = Harness::new(360.0, 640.0);
    h.start();
    h.idle();

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 640.0));
    for _ in 0..TOUR.len() {
        h.frame(Vec::new());
        let card = h
            .app
            .tour_card_rect_for_test()
            .expect("the card draws in the compact layout");
        assert!(
            screen.contains_rect(card),
            "card {card:?} must stay inside compact screen {screen:?}"
        );
        assert!(
            card.width() <= screen.width(),
            "the card must not be wider than a phone screen"
        );
        h.app.tour.as_mut().unwrap().advance();
    }
}

#[test]
fn tour_keys_do_not_reach_viewport_handlers_but_text_editing_still_works() {
    let mut h = Harness::new(1200.0, 800.0);
    h.start();
    h.idle();
    let orbit = h.app.orbit;

    h.key(egui::Key::ArrowRight);
    assert_eq!(index(&h), 1, "Right advances the tour instead of panning");
    assert_eq!(h.app.orbit, orbit, "the viewport must not pan");

    h.key(egui::Key::ArrowLeft);
    assert_eq!(index(&h), 0, "Left goes back instead of panning");
    assert_eq!(h.app.orbit, orbit, "the viewport must not pan back");

    // Focus the real formula editor through the accesskit tree, then confirm
    // tour keys keep their normal text-editing meaning.
    let out = h.idle();
    let formula = h.app.state.formula.clone();
    let rect = text_input_value(&out, &formula).expect("the formula editor is live");
    h.click(rect.center());
    h.idle();
    assert!(
        h.ctx.text_edit_focused(),
        "the formula editor owns the keyboard"
    );

    let before = index(&h);
    let formula_before = h.app.state.formula.clone();
    h.key(egui::Key::ArrowRight);
    assert_eq!(index(&h), before, "text editing keeps Right");
    assert_eq!(h.app.state.formula, formula_before);
    h.key(egui::Key::ArrowLeft);
    assert_eq!(index(&h), before, "text editing keeps Left");
    assert_eq!(h.app.state.formula, formula_before);
}

#[test]
fn help_menu_entry_is_labelled_start_or_restart_truthfully() {
    let help = vector_field_explorer::ui::menu::MENUS
        .iter()
        .find(|menu| menu.title == "Help")
        .expect("the Help menu exists");
    let item = help
        .items
        .iter()
        .find(|item| item.action == MenuAction::StartTour)
        .expect("Help carries the tour entry");
    assert_eq!(item.label, "Start or restart tour");
    assert!(item.label.contains("Start"));
    assert!(item.label.contains("restart"));

    let mut h = Harness::new(1200.0, 800.0);
    h.start();
    assert_eq!(index(&h), 0);
    h.app.tour.as_mut().unwrap().dismiss();
    h.app
        .apply_menu_action_for_test(MenuAction::StartTour, &h.ctx);
    assert_eq!(index(&h), 0, "the entry restarts a finished tour");
    assert!(!h.app.tour.as_ref().unwrap().is_finished());
}

#[test]
fn card_placement_avoids_the_target_and_stays_on_screen() {
    use vector_field_explorer::ui::tour_overlay::place_card;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
    let size = egui::vec2(340.0, 230.0);
    let targets = [
        egui::Rect::from_min_size(egui::pos2(0.0, 40.0), egui::vec2(260.0, 720.0)),
        egui::Rect::from_min_size(egui::pos2(940.0, 40.0), egui::vec2(260.0, 720.0)),
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 86.0)),
        egui::Rect::from_min_size(egui::pos2(0.0, 760.0), egui::vec2(1200.0, 40.0)),
        egui::Rect::from_center_size(egui::pos2(600.0, 400.0), egui::vec2(480.0, 320.0)),
    ];
    for target in targets {
        let card = place_card(Some(target), screen, size);
        assert!(
            screen.contains_rect(card),
            "card {card:?} must stay on screen for target {target:?}"
        );
        assert!(
            !card.intersects(target),
            "card {card:?} must not cover target {target:?}"
        );
    }

    let unresolved = place_card(None, screen, size);
    assert!(screen.contains_rect(unresolved));
}

#[test]
fn sources_inspector_rebinds_after_undo_and_same_length_load() {
    use vector_field_explorer::source_scene::{FieldMode, SourceKindTag, SourceRecord};
    use vector_field_explorer::sources::{Source, SourceKind};

    let mut h = Harness::new(1200.0, 900.0);
    h.app.layout.sources_expanded = true;
    h.app.state.set_field_mode(FieldMode::Sources);
    let mut ring = SourceKindTag::ChargedRing.default_source();
    ring.kind = SourceKind::ChargedRing {
        charge: 1.0,
        radius: 1.0,
    };
    let mut second = SourceKindTag::PointCharge.default_source();
    second.kind = SourceKind::PointCharge { charge: 2.0 };
    let mut scene = h.app.state.sources.clone();
    scene.entries.clear();
    scene.add(ring).unwrap();
    scene.add(second).unwrap();
    h.app.state.set_source_scene(scene);
    h.idle();

    let first_before: Source = h.app.state.sources.entries[0].source;
    let second_before: Source = h.app.state.sources.entries[1].source;
    let history_before = h.app.history_len();

    // Reverse only the second charge through the real Editing picker and
    // Charge editor in the app's Sources panel.
    select_editing(&mut h, "Point charge 1");
    edit_spin(&mut h, "Charge", "-2");
    let SourceKind::ChargedRing {
        charge: first_charge,
        ..
    } = h.app.state.sources.entries[0].source.kind
    else {
        panic!("the first source stays a charged ring");
    };
    let SourceKind::PointCharge {
        charge: second_charge,
    } = h.app.state.sources.entries[1].source.kind
    else {
        panic!("the second source stays a point charge");
    };
    assert_eq!(second_charge, -2.0, "only the selected charge is reversed");
    assert_eq!(first_charge, 1.0);
    assert_eq!(
        h.app.state.sources.entries[0].source, first_before,
        "the unselected first source is untouched"
    );
    assert_eq!(
        h.app.history_len(),
        history_before + 1,
        "reversing one charge records exactly one history edit"
    );

    assert!(h.app.undo_document(&h.ctx), "the charge edit is undoable");
    h.idle();
    assert_eq!(
        h.app.state.sources.entries[0].source, first_before,
        "Undo restores the second charge without changing the first"
    );
    assert_eq!(
        h.app.state.sources.entries[1].source, second_before,
        "Undo restores the reversed charge"
    );

    // Reject a radius, then load a same-length document with a different
    // source adapter. The inspector must rebind to the committed entries and
    // leave neither the selection nor the rejected draft behind.
    select_editing(&mut h, "Charged ring 1");
    edit_spin(&mut h, "Radius", "0");
    let out = h.idle();
    assert!(
        painted_text(&out).contains("radius must be a positive number"),
        "the rejected radius is visible on the ring draft"
    );
    assert_eq!(
        h.app.state.sources.entries[0].source, first_before,
        "a rejected radius never reaches the committed ring"
    );

    let mut snapshot = h.app.capture_document_for_test();
    snapshot.view.source_entries = vec![
        SourceRecord::from_source(&SourceKindTag::StraightWire.default_source()),
        SourceRecord::from_source(&SourceKindTag::CurrentLoop.default_source()),
    ];
    h.app.apply_document_for_test(&snapshot);
    h.idle();

    assert_eq!(h.app.state.sources.entries.len(), 2);
    assert!(matches!(
        h.app.state.sources.entries[0].source.kind,
        SourceKind::StraightWire { .. }
    ));
    assert!(matches!(
        h.app.state.sources.entries[1].source.kind,
        SourceKind::CurrentLoop { .. }
    ));

    // Reopen through the normal layout toggle and confirm the replacement
    // entries paint with no stale error or editor from the old document.
    h.app.layout.toggle_sources();
    h.idle();
    h.app.layout.toggle_sources();
    let out = h.idle();
    let text = painted_text(&out);
    assert!(
        !text.contains("radius must be a positive number"),
        "the loaded document leaves no stale radius error: {text}"
    );
    assert!(
        !text.contains("Source 1:"),
        "the loaded document leaves no stale source error: {text}"
    );
    assert!(
        find_widget(&out, "Current").is_some(),
        "the selected replacement straight wire shows its Current editor"
    );
    assert_eq!(
        find_widget(&out, "Point charge 1"),
        None,
        "the old Editing selection is gone"
    );

    // Keep the real Add target exercised: it still adds after the rebind.
    let add = find_widget(&out, "Add")
        .expect("the real Sources Add control is painted")
        .2
        .center();
    h.click(add);
    h.idle();
    assert_eq!(
        h.app.state.sources.entries.len(),
        3,
        "the real Add target still appends to the restored scene"
    );
}
