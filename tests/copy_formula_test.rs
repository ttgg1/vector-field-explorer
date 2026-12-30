//! Issue #423: Copy formula copies the active model source or disables with a
//! clear reason. Every `FieldMode` × `PlotKind` combination is exercised through
//! the real app menu (wide and compact) and shortcut paths, plus the disabled
//! tooltip/toast and empty-draft states. No command palette exists on BASE.

use eframe::egui;

use crate::support;

use vector_field_explorer::VfApp;
use vector_field_explorer::plot::PlotKind;
use vector_field_explorer::source_scene::FieldMode;
use vector_field_explorer::ui::layout::COMPACT_WIDTH;
use vector_field_explorer::ui::top_bar::HAMBURGER_LABEL;

// Deliberately pinned independently of the production constant so any
// user-facing wording drift fails the UX-text tests.
const COPY_REASON: &str =
    "No formula source in this mode; switch to Formula or a Curve/Surface plot to copy.";

const NON_FORMULA_MODES: [FieldMode; 5] = [
    FieldMode::Sources,
    FieldMode::Induction,
    FieldMode::Ode,
    FieldMode::Materials,
    FieldMode::Maxwell,
];

struct Harness {
    ctx: egui::Context,
    app: VfApp,
    width: f32,
    clipboard: Vec<String>,
}

impl Harness {
    fn new(width: f32) -> Self {
        let ctx = support::context();
        ctx.enable_accesskit();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let mut app = VfApp::new();
        app.layout.help_visible = false;
        Self {
            ctx,
            app,
            width,
            clipboard: Vec::new(),
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut native = eframe::Frame::_new_kittest();
        let mut out = self.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(self.width, 900.0),
                )),
                events,
                ..Default::default()
            },
            |ui| eframe::App::ui(&mut self.app, ui, &mut native),
        );
        out.textures_delta.clear();
        for command in &out.platform_output.commands {
            if let egui::OutputCommand::CopyText(text) = command {
                self.clipboard.push(text.clone());
            }
        }
        out
    }

    fn idle(&mut self) -> egui::FullOutput {
        for _ in 0..2 {
            let _ = self.frame(Vec::new());
        }
        self.frame(Vec::new())
    }

    fn clear_clipboard(&mut self) {
        self.clipboard.clear();
    }

    fn click(&mut self, pos: egui::Pos2) {
        let _ = self.frame(pointer(pos, true));
        let _ = self.frame(pointer(pos, false));
    }

    fn pick(&mut self, label: &str) {
        let out = self.idle();
        let node = button_named(&out, label)
            .unwrap_or_else(|| panic!("missing button {label:?} at width {}", self.width));
        self.click(node.rect.center());
    }

    fn press_copy_shortcut(&mut self) -> egui::FullOutput {
        let modifiers = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);
        self.frame(vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::Key {
                key: egui::Key::C,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
        ])
    }

    fn open_copy_menu(&mut self) -> WidgetNode {
        self.idle();
        let opener = if self.width <= COMPACT_WIDTH {
            HAMBURGER_LABEL
        } else {
            "Edit"
        };
        self.pick(opener);
        let out = self.idle();
        button_prefix(&out, "Copy formula").expect("Copy formula must remain a visible menu item")
    }

    fn menu_copy_formula(&mut self) -> (bool, Vec<String>) {
        let item = self.open_copy_menu();
        self.clear_clipboard();
        self.click(item.rect.center());
        (item.disabled, std::mem::take(&mut self.clipboard))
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

#[derive(Clone)]
struct WidgetNode {
    role: egui::Role,
    label: Option<String>,
    rect: egui::Rect,
    disabled: bool,
}

fn nodes(out: &egui::FullOutput) -> Vec<WidgetNode> {
    let Some(update) = out.platform_output.accesskit_update.as_ref() else {
        return Vec::new();
    };
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let bounds = node.bounds()?;
            Some(WidgetNode {
                role: node.role(),
                label: node.label().map(str::to_owned),
                rect: egui::Rect::from_min_max(
                    egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                    egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                ),
                disabled: node.is_disabled(),
            })
        })
        .collect()
}

fn button_named(out: &egui::FullOutput, label: &str) -> Option<WidgetNode> {
    nodes(out)
        .into_iter()
        .find(|node| node.role == egui::Role::Button && node.label.as_deref() == Some(label))
}

fn button_prefix(out: &egui::FullOutput, prefix: &str) -> Option<WidgetNode> {
    nodes(out).into_iter().find(|node| {
        node.role == egui::Role::Button
            && node
                .label
                .as_deref()
                .is_some_and(|label| label.starts_with(prefix))
    })
}

fn painted_text(output: &egui::FullOutput) -> String {
    fn collect(shape: &egui::Shape, out: &mut String) {
        match shape {
            egui::Shape::Text(text) => {
                out.push_str(text.galley.text());
                out.push('\n');
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut out);
    }
    out
}

#[test]
fn shortcut_copies_formula_draft_curve_and_surface_sources() {
    for width in [1200.0, 390.0] {
        let mut h = Harness::new(width);
        h.idle();

        assert!(h.app.state.set_formula("(-y, x)".into()));
        h.clear_clipboard();
        let out = h.press_copy_shortcut();
        assert_eq!(h.clipboard, vec!["(-y, x)"]);
        assert!(h.app.screenshot.toast_text().is_none());
        assert!(!painted_text(&out).contains(COPY_REASON));

        let draft = ")( not a formula";
        assert!(h.app.state.set_formula(draft.into()));
        h.clear_clipboard();
        let _ = h.press_copy_shortcut();
        assert_eq!(
            h.clipboard,
            vec![draft],
            "Copy formula copies the current draft text even when it does not parse"
        );

        assert!(h.app.state.set_plot_kind(PlotKind::Curve2D));
        assert!(h.app.state.set_active_source("sin(2*x)+0.5".into()));
        h.clear_clipboard();
        let _ = h.press_copy_shortcut();
        assert_eq!(h.clipboard, vec!["sin(2*x)+0.5"]);

        assert!(h.app.state.set_plot_kind(PlotKind::Surface3D));
        assert!(h.app.state.set_active_source("exp(-(x^2+y^2))+0.25".into()));
        h.clear_clipboard();
        let _ = h.press_copy_shortcut();
        assert_eq!(h.clipboard, vec!["exp(-(x^2+y^2))+0.25"]);
    }
}

#[test]
fn copy_formula_copies_empty_active_drafts_without_falling_back() {
    let mut h = Harness::new(1200.0);
    assert!(h.app.state.set_formula(String::new()));
    h.idle();
    h.clear_clipboard();
    let _ = h.press_copy_shortcut();
    assert_eq!(h.clipboard, vec![""]);

    assert!(h.app.state.set_plot_kind(PlotKind::Curve2D));
    assert!(h.app.state.set_active_source(String::new()));
    h.clear_clipboard();
    let _ = h.press_copy_shortcut();
    assert_eq!(h.clipboard, vec![""]);

    assert!(h.app.state.set_plot_kind(PlotKind::Surface3D));
    assert!(h.app.state.set_active_source(String::new()));
    h.clear_clipboard();
    let _ = h.press_copy_shortcut();
    assert_eq!(h.clipboard, vec![""]);
}

#[test]
fn shortcut_disables_copy_formula_for_every_non_formula_vector_mode_and_recovers() {
    for width in [1200.0, 390.0] {
        for mode in NON_FORMULA_MODES {
            let mut h = Harness::new(width);
            assert!(h.app.state.set_formula("(y, x)".into()));
            assert!(h.app.state.set_field_mode(mode));
            h.idle();

            h.clear_clipboard();
            let out = h.press_copy_shortcut();
            assert!(
                h.clipboard.is_empty(),
                "{mode:?} at width {width} must not copy the hidden stale formula; copied {:?}",
                h.clipboard
            );
            assert_eq!(
                h.app.screenshot.toast_text(),
                Some(COPY_REASON),
                "{mode:?} at width {width} must report why Copy formula is unavailable"
            );
            assert!(
                painted_text(&out).contains(COPY_REASON),
                "{mode:?} at width {width} must show the unavailable reason in the top bar"
            );
            assert_eq!(h.app.state.formula, "(y, x)");

            assert!(h.app.state.set_field_mode(FieldMode::Formula));
            assert!(h.app.state.set_formula("(x, -y)".into()));
            h.clear_clipboard();
            let _ = h.press_copy_shortcut();
            assert_eq!(
                h.clipboard,
                vec!["(x, -y)"],
                "{mode:?} at width {width} must recover when switching back to Formula"
            );
        }
    }
}

#[test]
fn scalar_plot_source_is_copied_for_every_non_formula_field_mode_and_plot_kind() {
    for width in [1200.0, 390.0] {
        for mode in NON_FORMULA_MODES {
            for (kind, source) in [
                (PlotKind::Curve2D, "cos(x)"),
                (PlotKind::Surface3D, "x + y"),
            ] {
                let mut h = Harness::new(width);
                assert!(h.app.state.set_formula("(y, x)".into()));
                assert!(h.app.state.set_field_mode(mode));
                assert!(h.app.state.set_plot_kind(kind));
                assert!(h.app.state.set_active_source(source.into()));
                h.idle();

                h.clear_clipboard();
                let _ = h.press_copy_shortcut();
                assert_eq!(
                    h.clipboard,
                    vec![source],
                    "{mode:?} {kind:?} at width {width} must copy the active scalar source"
                );

                assert!(h.app.state.set_plot_kind(PlotKind::VectorField));
                h.idle();
                h.clear_clipboard();
                let out = h.press_copy_shortcut();
                assert!(
                    h.clipboard.is_empty(),
                    "{mode:?} {kind:?} at width {width} returning to vector mode must disable Copy formula again"
                );
                assert_eq!(h.app.screenshot.toast_text(), Some(COPY_REASON));
                assert!(painted_text(&out).contains(COPY_REASON));
            }
        }
    }
}

fn menu_case(width: f32, setup: impl FnOnce(&mut VfApp), expected: Option<&str>, what: &str) {
    let mut h = Harness::new(width);
    setup(&mut h.app);
    let (disabled, copied) = h.menu_copy_formula();
    match expected {
        Some(text) => {
            assert!(
                !disabled,
                "{what} at width {width}: Copy formula must be enabled"
            );
            assert_eq!(
                copied,
                vec![text.to_owned()],
                "{what} at width {width}: menu must copy the active source"
            );
        }
        None => {
            assert!(
                disabled,
                "{what} at width {width}: Copy formula must be visibly disabled"
            );
            assert!(
                copied.is_empty(),
                "{what} at width {width}: disabled menu item must not touch the clipboard: {copied:?}"
            );
        }
    }
}

#[test]
fn menu_copies_or_disables_for_every_field_mode_and_plot_kind() {
    for width in [1200.0, 390.0] {
        menu_case(
            width,
            |app| assert!(app.state.set_formula("(-y, x)".into())),
            Some("(-y, x)"),
            "Formula vector",
        );
        menu_case(
            width,
            |app| assert!(app.state.set_formula(")( not a formula".into())),
            Some(")( not a formula"),
            "Formula draft",
        );
        menu_case(
            width,
            |app| {
                assert!(app.state.set_plot_kind(PlotKind::Curve2D));
                assert!(app.state.set_active_source("sin(2*x)".into()));
            },
            Some("sin(2*x)"),
            "Curve",
        );
        menu_case(
            width,
            |app| {
                assert!(app.state.set_plot_kind(PlotKind::Surface3D));
                assert!(app.state.set_active_source("x^2+y^2".into()));
            },
            Some("x^2+y^2"),
            "Surface",
        );
        for mode in NON_FORMULA_MODES {
            menu_case(
                width,
                |app| {
                    assert!(app.state.set_formula("(y, x)".into()));
                    assert!(app.state.set_field_mode(mode));
                },
                None,
                &format!("{mode:?} vector"),
            );
            menu_case(
                width,
                |app| {
                    assert!(app.state.set_formula("(y, x)".into()));
                    assert!(app.state.set_field_mode(mode));
                    assert!(app.state.set_plot_kind(PlotKind::Curve2D));
                    assert!(app.state.set_active_source("sin(x)".into()));
                },
                Some("sin(x)"),
                &format!("{mode:?} Curve2D"),
            );
            menu_case(
                width,
                |app| {
                    assert!(app.state.set_formula("(y, x)".into()));
                    assert!(app.state.set_field_mode(mode));
                    assert!(app.state.set_plot_kind(PlotKind::Surface3D));
                    assert!(app.state.set_active_source("x + y".into()));
                },
                Some("x + y"),
                &format!("{mode:?} Surface3D"),
            );
        }
    }
}

#[test]
fn disabled_menu_item_tooltip_states_the_reason_and_enablement() {
    for width in [1200.0, 390.0] {
        for mode in NON_FORMULA_MODES {
            let mut h = Harness::new(width);
            assert!(h.app.state.set_formula("(y, x)".into()));
            assert!(h.app.state.set_field_mode(mode));
            let item = h.open_copy_menu();
            assert!(item.disabled, "{mode:?} at width {width} must be disabled");

            let _ = h.frame(vec![egui::Event::PointerMoved(item.rect.center())]);
            let mut text = String::new();
            for _ in 0..60 {
                let out = h.frame(Vec::new());
                text.push_str(&painted_text(&out));
            }
            assert!(
                text.contains(COPY_REASON),
                "disabled Copy formula tooltip for {mode:?} at width {width} must state the reason and enablement"
            );
        }
    }
}
