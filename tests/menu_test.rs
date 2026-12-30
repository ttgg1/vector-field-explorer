// Ticket 15: the pure menu seam. The UI only renders the menu table and
// dispatches `MenuAction`s; everything that can be decided without a window is
// pinned here.

use eframe::egui;

use crate::support;
use crate::support::menu_fixture::{MenuFixture, effect_of};

use glam::Vec3;
use vector_field_explorer::camera::OrbitCamera;
use vector_field_explorer::colormap::Colormap;
use vector_field_explorer::edit_history::EditScope;
use vector_field_explorer::fly_camera::FlyCamera;
use vector_field_explorer::interaction::{Bindings, InteractionAction};
use vector_field_explorer::render::Camera;
use vector_field_explorer::ui::layout::LayoutState;
use vector_field_explorer::ui::menu::{
    self, ABOUT_COPYRIGHT, ABOUT_LICENSE, ABOUT_SITE_URL, ABOUT_TAGLINE, ABOUT_URL, ABOUT_VERSION,
    MenuAction, SHORTCUTS, SideEffect, apply_action,
};
use vector_field_explorer::viewmodel::State;

/// Run one egui pass with one key press and report what the real shortcut loop
/// fires. `run_pass` may run more than one pass; only the first sees the key,
/// so its result is captured once.
fn fired_shortcuts(modifiers: egui::Modifiers, key: egui::Key) -> Vec<MenuAction> {
    let ctx = support::context();
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::ModifiersChanged(modifiers));
    input.events.push(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    let mut fired = None;
    let mut output = ctx.run_pass(input, |ctx| {
        if fired.is_none() {
            fired = Some(menu::shortcut_actions(ctx, &Bindings::default_bindings()));
        }
    });
    // The pass is only here to feed input to the shortcut loop; no painting
    // happens, so the texture delta must be cleared before it is dropped.
    output.textures_delta.clear();
    fired.unwrap_or_default()
}

#[test]
fn the_bar_carries_the_v1_menu_table() {
    let table: Vec<(&str, Vec<&str>)> = menu::MENUS
        .iter()
        .map(|menu| {
            (
                menu.title,
                menu.items.iter().map(|item| item.label).collect(),
            )
        })
        .collect();
    assert_eq!(
        table,
        vec![
            (
                "File",
                vec![
                    "Export screenshot…",
                    "Export screenshot (SVG)…",
                    "Export animation…",
                    "Quit",
                ]
            ),
            (
                "Edit",
                vec![
                    "Undo",
                    "Redo",
                    "Copy formula",
                    "Reset colour scope",
                    "Reset simulation",
                    "Reset all controls",
                    "Reset workspace",
                    "Reset document",
                ]
            ),
            (
                "View",
                vec![
                    "Toggle Controls",
                    #[cfg(not(target_arch = "wasm32"))]
                    "Toggle CAS",
                    "Toggle Presets",
                    "Reset layout",
                    "Reset camera",
                    "Appearance…",
                    "Toggle Interaction",
                    "Interaction…",
                ],
            ),
            (
                "Help",
                vec![
                    "Keyboard & mouse",
                    "Start or restart tour",
                    "Download desktop app",
                    "About Vector Field Explorer",
                ],
            ),
        ],
        "the v1 menu table is pinned; no placeholder entries",
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cas_is_reachable_without_an_invented_shortcut_and_toggles_independently() {
    let item = menu::MENUS
        .iter()
        .find(|m| m.title == "View")
        .unwrap()
        .items
        .iter()
        .find(|i| i.action == MenuAction::ToggleCas)
        .unwrap();
    assert_eq!(item.label, "Toggle CAS");
    assert!(!SHORTCUTS.iter().any(|s| s.action == MenuAction::ToggleCas));
    let mut f = MenuFixture::new();
    let before = f.layout.clone();
    apply_action(MenuAction::ToggleCas, &mut f.ui());
    assert!(f.layout.cas_expanded);
    assert_eq!(f.layout.controls_expanded, before.controls_expanded);
    assert_eq!(f.layout.presets_expanded, before.presets_expanded);
}

#[test]
fn svg_menu_item_enabled_only_in_2d() {
    let file = menu::MENUS.iter().find(|m| m.title == "File").unwrap();
    let item = file
        .items
        .iter()
        .find(|i| i.action == MenuAction::ExportScreenshotSvg)
        .unwrap();
    assert!(
        vector_field_explorer::screenshot::svg_export_enabled(false),
        "SVG is enabled in 2D"
    );
    assert!(
        !vector_field_explorer::screenshot::svg_export_enabled(true),
        "SVG remains present but disabled in 3D"
    );
    assert_eq!(item.label, "Export screenshot (SVG)…");
    assert_eq!(
        file.items[0].action,
        MenuAction::ExportScreenshot,
        "PNG remains available"
    );
}

#[test]
fn every_action_maps_to_its_side_effect() {
    let expected = [
        (MenuAction::ExportScreenshot, SideEffect::Screenshot),
        (MenuAction::ExportScreenshotSvg, SideEffect::ScreenshotSvg),
        (MenuAction::ExportAnimation, SideEffect::Animation),
        (MenuAction::Quit, SideEffect::Quit),
        (
            MenuAction::CopyFormula,
            SideEffect::CopyText(State::new(false).formula),
        ),
        (MenuAction::ResetAllControls, SideEffect::ResetAllControls),
        (MenuAction::ResetWorkspace, SideEffect::ResetWorkspace),
        (MenuAction::ToggleControls, SideEffect::None),
        #[cfg(not(target_arch = "wasm32"))]
        (MenuAction::ToggleCas, SideEffect::None),
        (MenuAction::TogglePresets, SideEffect::None),
        (MenuAction::ToggleFly, SideEffect::None),
        (MenuAction::ResetLayout, SideEffect::ResetLayout),
        (
            MenuAction::ResetColorScope,
            SideEffect::ResetScope(EditScope::Color),
        ),
        (
            MenuAction::ResetSimulation,
            SideEffect::ResetScope(EditScope::Simulation),
        ),
        (
            MenuAction::ResetDocument,
            SideEffect::ResetScope(EditScope::All),
        ),
        (
            MenuAction::ResetCamera,
            SideEffect::ResetScope(EditScope::Camera),
        ),
        (MenuAction::ToggleHelp, SideEffect::None),
        (MenuAction::ShowHelpTable, SideEffect::ShowHelp),
        (MenuAction::StartTour, SideEffect::StartTour),
        (MenuAction::OpenAppearance, SideEffect::OpenAppearance),
        (
            MenuAction::OpenDownloadPage,
            SideEffect::OpenUrl(menu::DOWNLOAD_URL.to_string()),
        ),
        (MenuAction::About, SideEffect::ShowAbout),
    ];
    for (action, expected) in expected {
        assert_eq!(
            effect_of(action),
            expected,
            "{action:?} must report {expected:?}"
        );
    }
}

#[test]
fn reset_layout_restores_expanded_panels_widths_and_help() {
    let mut fixture = MenuFixture::new();
    fixture.layout = LayoutState {
        controls_expanded: false,
        presets_expanded: false,
        controls_width: 400.0,
        presets_width: 350.0,
        help_visible: false,
        ..Default::default()
    };
    let effect = apply_action(MenuAction::ResetLayout, &mut fixture.ui());
    assert_eq!(
        effect,
        SideEffect::ResetLayout,
        "the app must bump the panel ids"
    );
    assert_eq!(
        fixture.layout,
        LayoutState::default(),
        "every layout knob returns"
    );
    assert!(
        fixture.layout.controls_expanded,
        "reset re-expands rather than hiding"
    );
    assert!(fixture.layout.presets_expanded);
    assert!(
        fixture.layout.help_visible,
        "help visibility returns to its default"
    );
}

#[test]
fn reset_camera_restores_the_default_framing() {
    let mut fixture = MenuFixture::new();
    fixture.orbit.yaw = 2.4;
    fixture.orbit.pitch = -0.2;
    fixture.orbit.distance = 9.0;
    fixture.orbit.target = Vec3::new(4.0, -3.0, 1.0);
    fixture.orbit.ortho_zoom = 7.0;
    fixture.camera.position = [5.0, 6.0];
    fixture.camera.scale = 3.0;
    fixture.fly = Some(FlyCamera::from_orbit(&fixture.orbit, 1.0));

    let effect = apply_action(MenuAction::ResetCamera, &mut fixture.ui());
    assert_eq!(
        effect,
        SideEffect::ResetScope(EditScope::Camera),
        "the app runs the one recorded camera-reset seam"
    );
    assert_eq!(
        fixture.orbit.yaw, 2.4,
        "the pure menu seam only reports the scope; the app owns the reset"
    );

    // The one framing rule shared by the menu action and the app seam.
    menu::reset_camera_pose(&mut fixture.orbit, &mut fixture.camera, &mut fixture.fly);
    assert!(
        fixture.fly.is_none(),
        "Reset camera leaves fly mode before resetting"
    );
    assert_eq!(
        fixture.orbit,
        OrbitCamera::default(),
        "orbit framing returns"
    );
    let default_camera = Camera::default();
    assert_eq!(
        fixture.camera.position, default_camera.position,
        "the 2D camera record returns"
    );
    assert_eq!(fixture.camera.scale, default_camera.scale);
}

#[test]
fn copy_formula_reads_the_formula_at_invocation_time() {
    let mut fixture = MenuFixture::new();
    assert!(fixture.state.set_formula("(-y, x)".to_string()));
    let effect = apply_action(MenuAction::CopyFormula, &mut fixture.ui());
    assert_eq!(effect, SideEffect::CopyText("(-y, x)".to_string()));

    assert!(fixture.state.set_formula("(y, -x)".to_string()));
    assert_eq!(
        apply_action(MenuAction::CopyFormula, &mut fixture.ui()),
        SideEffect::CopyText("(y, -x)".to_string()),
        "a later invocation copies the later formula",
    );
}

#[test]
fn copy_formula_copies_even_an_unparseable_edit() {
    let mut fixture = MenuFixture::new();
    let broken = ")( not a formula";
    assert!(fixture.state.set_formula(broken.to_string()));
    assert!(
        !fixture.state.parse_error.is_empty(),
        "the edit is unparseable: `formula` holds the typed text, `field` keeps the last good expression",
    );
    assert_eq!(
        apply_action(MenuAction::CopyFormula, &mut fixture.ui()),
        SideEffect::CopyText(broken.to_string()),
        "Copy formula copies the text the user typed, parseable or not",
    );
}

#[test]
fn copy_formula_is_unavailable_without_a_formula_source() {
    use vector_field_explorer::plot::PlotKind;
    use vector_field_explorer::source_scene::FieldMode;

    let reason = menu::COPY_FORMULA_UNAVAILABLE_REASON;
    assert!(
        reason.contains("No formula source") && reason.contains("Curve/Surface"),
        "the disabled reason states why and how to enable copy: {reason:?}"
    );
    for mode in [
        FieldMode::Sources,
        FieldMode::Induction,
        FieldMode::Ode,
        FieldMode::Materials,
        FieldMode::Maxwell,
    ] {
        let mut fixture = MenuFixture::new();
        assert!(fixture.state.set_formula("(y, x)".into()));
        assert!(fixture.state.set_field_mode(mode));
        assert_eq!(
            apply_action(MenuAction::CopyFormula, &mut fixture.ui()),
            SideEffect::Unavailable(reason),
            "{mode:?} must report its reason instead of copying the hidden Formula text"
        );

        // A scalar plot has its own editable source even when the preserved
        // adapter is a non-Formula mode.
        for (kind, source) in [
            (PlotKind::Curve2D, "sin(x)"),
            (PlotKind::Surface3D, "x + y"),
        ] {
            assert!(fixture.state.set_plot_kind(kind));
            assert!(fixture.state.set_active_source(source.into()));
            assert_eq!(
                apply_action(MenuAction::CopyFormula, &mut fixture.ui()),
                SideEffect::CopyText(source.into()),
                "{mode:?} {kind:?} must copy the active scalar source"
            );
        }
    }
}

#[test]
fn reset_all_controls_delegates_its_scope_to_the_app_seam() {
    let mut fixture = MenuFixture::new();
    assert!(fixture.state.set_formula("(-y, x)".to_string()));
    assert!(fixture.state.set_density(99));
    fixture.controls.density = 99;
    fixture.controls.colormap = Colormap::Turbo;

    assert_eq!(
        apply_action(MenuAction::ResetAllControls, &mut fixture.ui()),
        SideEffect::ResetAllControls,
        "the app seam owns the scope, saved-scene protection and history entry",
    );
    assert_eq!(
        fixture.state.density, 99,
        "the pure menu seam does not mutate document state directly",
    );
    assert_eq!(fixture.state.formula, "(-y, x)");
}

#[test]
fn reset_menu_scopes_are_described_before_activation() {
    let expected: [(MenuAction, &str); 6] = [
        (
            MenuAction::ResetColorScope,
            "Resets only the colour mapping: palette, ramp, scale, quantity and range. A real reset leaves the active saved scene's content untouched and unbinds it; keeps formula, parameters, density, domain, overlays/probes, mode scenes, plot state, camera and clock. A document change is one undoable step; a no-op changes nothing and records no undo.",
        ),
        (
            MenuAction::ResetSimulation,
            "Resets runtime simulation only: restarts the clock at 0, playing, 1x and clears live particles, trails and click seeds. Leaves the document and the active saved-scene binding (including autosave) unchanged. Not undoable.",
        ),
        (
            MenuAction::ResetAllControls,
            "Resets view/display controls: density, colour mapping/range, domain, arrows, grid/axes, streamline and particle settings, left-click action, fly mode and scalar grid/contours. Leaves formula, parameters, mode scenes, plot state, overlays/probes, CAS, camera pose, clock and click seeds intact; a real reset unbinds any active saved scene without changing it. Resetting particles off clears the live particle cloud. A document change is one undoable step; a no-op or fly-only reset records no document undo.",
        ),
        (
            MenuAction::ResetWorkspace,
            "Clears durable mode scenes (Sources, Induction, ODE, Materials, Maxwell), plot state and the native CAS session, returning to Formula. Keeps formula, parameters, display controls, camera pose and fly mode, clock, simulation time, runtime simulation, overlays and probes intact; a real reset unbinds any active saved scene without changing it. A document change is one undoable document step; undo restores the document but CAS stays cleared. CAS clearing is not undoable, and a CAS-only or no-op reset records no document undo.",
        ),
        (
            MenuAction::ResetDocument,
            "Resets the whole document: all mode scenes, formula, parameters, overlays/probes, camera pose and fly mode, display controls and plot state. Preserves the CAS session, clock, simulation time and click seeds; a real reset unbinds any active saved scene without changing it. Resetting particles/streamlines off clears the live particle cloud. A document change is one undoable step; a no-op or fly-only reset records no document undo.",
        ),
        (
            MenuAction::ResetCamera,
            "Resets the orbit/2D camera pose to its default and leaves fly mode. Leaves the document, plot state and saved scene content intact; a real reset unbinds any active saved scene. A document change is one undoable step; a no-op or fly-only reset records no document undo.",
        ),
    ];
    for (action, expected_tip) in expected {
        assert_eq!(
            menu::action_tooltip(action),
            Some(expected_tip),
            "{action:?} tooltip pins its full scope wording"
        );
    }
    assert_eq!(menu::action_tooltip(MenuAction::Undo), None);
}

#[test]
fn reset_history_labels_and_receipts_come_from_the_ui_module() {
    let cases: [(MenuAction, Option<&str>, &str, bool); 6] = [
        (
            MenuAction::ResetColorScope,
            Some("reset colour"),
            "Colour scope reset: palette, ramp, scale, quantity and range.",
            true,
        ),
        (
            MenuAction::ResetSimulation,
            None,
            "Simulation reset: clock 0 (playing, 1x), particles and click seeds cleared; saved-scene binding kept. Not undoable.",
            false,
        ),
        (
            MenuAction::ResetAllControls,
            Some("reset all controls"),
            "Display controls reset: density, colour/range, domain, arrows, grid/axes, streamlines, particles, fly, click and scalar grid/contours.",
            true,
        ),
        (
            MenuAction::ResetWorkspace,
            Some("reset workspace"),
            "Workspace reset: mode scenes, plot state and CAS cleared; formula, parameters, camera/fly, controls, overlays/probes, clock and runtime kept.",
            true,
        ),
        (
            MenuAction::ResetDocument,
            Some("reset document"),
            "Document reset: all scenes, formula, parameters, overlays/probes, camera/fly, controls and plot cleared; CAS, clock, time and click seeds kept.",
            true,
        ),
        (
            MenuAction::ResetCamera,
            Some("reset camera"),
            "Camera reset: default pose, fly left.",
            true,
        ),
    ];
    for (action, label, base, document_changing) in cases {
        assert_eq!(menu::reset_history_label(action), label, "{action:?}");
        assert_eq!(
            menu::reset_receipt_text(action, false, document_changing),
            Some(base.to_owned()),
            "{action:?} receipt base wording"
        );
        if document_changing {
            assert_eq!(
                menu::reset_receipt_text(action, true, true),
                Some(format!("{base} Saved scene unbound.")),
                "{action:?} receipt discloses an actual saved-scene unbind"
            );
            assert_eq!(
                menu::reset_receipt_text(action, false, false),
                Some(format!("{base} Document unchanged; no undo entry.")),
                "{action:?} receipt states a document no-op/runtime-only scope change"
            );
        }
    }
    assert_eq!(menu::reset_history_label(MenuAction::Undo), None);
    assert_eq!(
        menu::reset_receipt_text(MenuAction::Undo, false, false),
        None
    );
}

#[test]
fn toggles_flip_visibility() {
    let mut fixture = MenuFixture::new();
    apply_action(MenuAction::ToggleControls, &mut fixture.ui());
    assert!(!fixture.layout.controls_expanded);
    apply_action(MenuAction::TogglePresets, &mut fixture.ui());
    assert!(!fixture.layout.presets_expanded);
    apply_action(MenuAction::ToggleHelp, &mut fixture.ui());
    assert!(!fixture.layout.help_visible);
}

#[test]
fn the_shortcut_table_has_no_duplicates() {
    for (i, first) in SHORTCUTS.iter().enumerate() {
        for second in &SHORTCUTS[i + 1..] {
            assert_ne!(
                (first.key, first.modifiers),
                (second.key, second.modifiers),
                "{:?} and {:?} share one key combination",
                first.action,
                second.action,
            );
            assert_ne!(
                first.action, second.action,
                "{:?} has more than one shortcut",
                first.action,
            );
            assert_ne!(first.label, second.label, "two actions show one label");
        }
    }
}

#[test]
fn every_enum_variant_is_reachable_from_a_menu_item_or_shortcut() {
    // A variant is dead only when nothing dispatches it: no menu item and no
    // shortcut. Ticket 28 removed the View > Help overlay entry, so ToggleHelp
    // is now keyboard-only (F1 / ?), which is reachable but not a menu home.
    let menu_actions: Vec<MenuAction> = menu::MENUS
        .iter()
        .flat_map(|menu| menu.items.iter().map(|item| item.action))
        .collect();
    for action in MenuAction::ALL {
        let has_menu_home = menu_actions.contains(action);
        let has_shortcut = SHORTCUTS.iter().any(|shortcut| shortcut.action == *action)
            || menu::interaction_action_for(*action).is_some_and(|interaction| {
                Bindings::default_bindings().chord(interaction).is_some()
            });
        assert!(
            has_menu_home || has_shortcut,
            "{action:?} is dead: no menu item and no shortcut",
        );
    }
}

#[test]
fn no_action_has_more_than_one_menu_home() {
    // Ticket 28: the View and Help menus both offered the help toggle. A
    // command may appear in several places in the UI (the top-bar Screenshot
    // button dispatches ExportScreenshot), but only one menu item may own it.
    // There is no intentional menu-item exception; a second home is a
    // duplicate command and must be removed.
    let homes: Vec<(&str, &str, MenuAction)> = menu::MENUS
        .iter()
        .flat_map(|menu| {
            menu.items
                .iter()
                .map(move |item| (menu.title, item.label, item.action))
        })
        .collect();
    for (i, (menu, label, action)) in homes.iter().enumerate() {
        for (other_menu, other_label, other_action) in &homes[i + 1..] {
            assert_ne!(
                action, other_action,
                "{action:?} appears twice: {menu} > {label} and {other_menu} > {other_label}",
            );
        }
    }
}

#[test]
fn every_menu_item_is_backed_by_a_variant() {
    for menu in menu::MENUS {
        assert!(
            !menu.items.is_empty(),
            "{} must not be an empty menu",
            menu.title
        );
        for item in menu.items {
            assert!(
                MenuAction::ALL.contains(&item.action),
                "{} item {:?} is missing from MenuAction::ALL",
                menu.title,
                item.label,
            );
        }
    }
}

#[test]
fn shortcuts_are_shown_from_the_one_table() {
    let bindings = Bindings::default_bindings();
    assert_eq!(
        menu::shortcut_label(MenuAction::ToggleControls, &bindings),
        Some("Ctrl+B".to_owned())
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::TogglePresets, &bindings),
        Some("Ctrl+P".to_owned())
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::ExportScreenshot, &bindings),
        Some("Ctrl+Shift+S".to_owned())
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::Quit, &bindings),
        Some("Ctrl+Q".to_owned())
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::CopyFormula, &bindings),
        Some("Ctrl+Shift+C".to_owned())
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::ToggleHelp, &bindings),
        Some("F1".to_owned())
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::ToggleInteractionPanel, &bindings),
        Some("Ctrl+Shift+L".to_owned()),
        "the Interaction panel chord is a real binding now"
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::ToggleFly, &bindings),
        Some("C".to_owned())
    );
    assert_eq!(
        menu::shortcut_label(MenuAction::ResetCamera, &bindings),
        None,
        "items without a shortcut show no key hint",
    );
}

#[test]
fn shortcuts_stay_out_of_text_fields_except_quit() {
    let bindings = Bindings::default_bindings();
    assert!(
        bindings.chord(InteractionAction::ToggleControls).is_some(),
        "Ctrl+B is bound outside a text field"
    );
    assert!(
        !InteractionAction::ToggleControls.is_global(),
        "typing B must not toggle panels"
    );
    assert!(
        InteractionAction::Quit.is_global(),
        "Ctrl+Q quits even while typing"
    );
    assert!(
        bindings.chord(InteractionAction::Quit).is_some(),
        "quit keeps its chord"
    );
}

#[test]
fn extra_modifiers_do_not_fire_the_plain_shortcuts() {
    // Ticket-15 re-review: the loop matches modifiers exactly, so an extra
    // Shift never turns Ctrl+B into a panel toggle or Shift+F1 into help.
    assert_eq!(
        fired_shortcuts(egui::Modifiers::COMMAND, egui::Key::B),
        vec![MenuAction::ToggleControls],
        "plain Ctrl+B still toggles Controls",
    );
    assert!(
        fired_shortcuts(
            egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            egui::Key::B,
        )
        .is_empty(),
        "Ctrl+Shift+B must not toggle Controls",
    );
    assert_eq!(
        fired_shortcuts(egui::Modifiers::NONE, egui::Key::F1),
        vec![MenuAction::ToggleHelp],
        "plain F1 still toggles help",
    );
    assert!(
        fired_shortcuts(egui::Modifiers::SHIFT, egui::Key::F1).is_empty(),
        "Shift+F1 must not toggle help",
    );
    assert_eq!(
        fired_shortcuts(egui::Modifiers::COMMAND, egui::Key::Q),
        vec![MenuAction::Quit],
        "Ctrl+Q still quits",
    );
}

#[test]
fn plain_c_does_not_toggle_fly_through_logical_shortcuts() {
    // Ticket 70: ToggleFly is no longer dispatched through the logical shortcut
    // table; it is handled on the physical key (see app::input) so a non-QWERTY
    // layout cannot exit fly while strafing. Plain C therefore produces no
    // shortcut action here; modified C never did.
    assert!(
        fired_shortcuts(egui::Modifiers::NONE, egui::Key::C).is_empty(),
        "plain C is not a logical shortcut any more (handled physically)",
    );
    assert!(
        fired_shortcuts(egui::Modifiers::SHIFT, egui::Key::C).is_empty(),
        "Shift+C must not toggle fly",
    );
    assert!(
        fired_shortcuts(egui::Modifiers::COMMAND, egui::Key::C).is_empty(),
        "Ctrl/Cmd+C must not toggle fly",
    );
    assert!(
        fired_shortcuts(
            egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
            egui::Key::C,
        )
        .iter()
        .all(|action| *action != MenuAction::ToggleFly),
        "Ctrl+Shift+C is Copy formula, never the fly toggle",
    );
}

#[test]
fn c_types_in_a_focused_text_field_instead_of_toggling_fly() {
    // Ticket 65 keeps C as the fly shortcut, but the menu table's text-field
    // rule still wins: typing C in the formula bar inserts a character.
    let ctx = support::context();
    let mut text = String::new();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.text_edit_singleline(&mut text).request_focus();
    });
    output.textures_delta.clear();

    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Text("c".to_string()));
    input.events.push(egui::Event::Key {
        key: egui::Key::C,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let mut fired = None;
    let mut output = ctx.run_ui(input, |ui| {
        if fired.is_none() {
            fired = Some(menu::shortcut_actions(
                ui.ctx(),
                &Bindings::default_bindings(),
            ));
        }
        ui.text_edit_singleline(&mut text);
    });
    output.textures_delta.clear();

    assert_eq!(
        fired.unwrap_or_default(),
        Vec::<MenuAction>::new(),
        "C must not toggle fly while a text field owns the keyboard",
    );
    assert!(
        text.contains('c'),
        "the focused field receives the keystroke: {text:?}"
    );
}

#[test]
fn about_reports_the_build_version_and_gpl_license() {
    // Ticket 42: About shows the compile-time version seam, which is the
    // crate version unless a nightly build stamped VFE_BUILD_VERSION.
    assert_eq!(ABOUT_VERSION, vector_field_explorer::version::VERSION);
    assert_eq!(ABOUT_LICENSE, "GPL-3.0-only");
    assert_eq!(ABOUT_URL, "https://github.com/ttgg1/vector-field-explorer");
}

#[test]
fn about_carries_the_brand_tagline_copyright_and_site() {
    // Ticket 68: the About window is the in-app identity surface. The legal
    // holder is deliberately "The Vector Field Explorer authors" until ticket
    // 19 records a confirmed legal name.
    assert_eq!(
        ABOUT_TAGLINE,
        "A formula-driven vector-field explorer for 2D and 3D fields.",
    );
    assert_eq!(
        ABOUT_COPYRIGHT,
        "Copyright © 2026 The Vector Field Explorer authors.",
    );
    assert_eq!(
        ABOUT_SITE_URL,
        "https://ttgg1.github.io/vector-field-explorer/"
    );
}

#[test]
fn the_help_menu_entry_opens_the_full_help_window() {
    // Ticket 28: Help > Keyboard & mouse is the one canonical help entry. It
    // opens the full grouped table window; the compact overlay stays on
    // F1 / ? / × / Esc.
    let help = menu::MENUS
        .iter()
        .find(|menu| menu.title == "Help")
        .expect("the Help menu exists");
    let item = help
        .items
        .iter()
        .find(|item| item.label == "Keyboard & mouse")
        .expect("Help keeps the Keyboard & mouse entry");
    assert_eq!(item.action, MenuAction::ShowHelpTable);
    assert_eq!(
        menu::item_shortcut_label(item, &Bindings::default_bindings()),
        Some("F1".to_owned()),
        "the surviving item shows the F1 hint sourced from the bindings",
    );
    assert_eq!(
        effect_of(item.action),
        SideEffect::ShowHelp,
        "the menu entry opens the full help window",
    );
}

#[test]
fn help_has_exactly_one_menu_entry() {
    // Ticket 28: the View duplicate is gone, so the only help command in the
    // menus is Help > Keyboard & mouse. ToggleHelp stays keyboard-only.
    let help_actions = [MenuAction::ToggleHelp, MenuAction::ShowHelpTable];
    let homes: Vec<(&str, &str)> = menu::MENUS
        .iter()
        .flat_map(|menu| {
            menu.items
                .iter()
                .filter(|item| help_actions.contains(&item.action))
                .map(move |item| (menu.title, item.label))
        })
        .collect();
    assert_eq!(
        homes,
        vec![("Help", "Keyboard & mouse")],
        "one help entry, and it is the Help menu's",
    );
}

#[test]
fn f1_still_toggles_the_compact_overlay() {
    let fired = fired_shortcuts(egui::Modifiers::NONE, egui::Key::F1);
    assert_eq!(
        fired,
        vec![MenuAction::ToggleHelp],
        "F1 still dispatches the overlay toggle",
    );

    let mut fixture = MenuFixture::new();
    assert!(fixture.layout.help_visible, "the overlay starts visible");
    assert_eq!(apply_action(fired[0], &mut fixture.ui()), SideEffect::None);
    assert!(
        !fixture.layout.help_visible,
        "F1 dismisses the compact overlay"
    );
    apply_action(fired[0], &mut fixture.ui());
    assert!(fixture.layout.help_visible, "and brings it back");
}

#[test]
fn the_removed_view_help_overlay_entry_is_gone() {
    let view = menu::MENUS
        .iter()
        .find(|menu| menu.title == "View")
        .expect("the View menu exists");
    assert!(
        !view.items.iter().any(|item| item.label == "Help overlay"),
        "View no longer carries the duplicate help entry",
    );
    assert!(
        !menu::MENUS
            .iter()
            .flat_map(|menu| menu.items.iter())
            .any(|item| item.label == "Help overlay"),
        "the removed `Help overlay` label appears in no menu",
    );
}

#[test]
fn view_appearance_opens_the_existing_appearance_popover() {
    // Ticket 59: View > Appearance… is the only menu command that opens the
    // one Appearance popover. It must keep dispatching the open-appearance
    // side effect, never a second picker or a parallel appearance surface.
    let view = menu::MENUS
        .iter()
        .find(|menu| menu.title == "View")
        .expect("the View menu exists");
    let item = view
        .items
        .iter()
        .find(|item| item.label == "Appearance…")
        .expect("View > Appearance… exists");
    assert_eq!(item.action, MenuAction::OpenAppearance);
    assert_eq!(effect_of(item.action), SideEffect::OpenAppearance);
}

#[test]
fn appearance_has_exactly_one_menu_home_and_it_is_under_view() {
    // Ticket 59: Settings > Appearance… duplicated the command. The Settings
    // menu is gone entirely, leaving View > Appearance… as the one menu route.
    let homes: Vec<(&str, &str)> = menu::MENUS
        .iter()
        .flat_map(|menu| {
            menu.items
                .iter()
                .filter(|item| item.action == MenuAction::OpenAppearance)
                .map(move |item| (menu.title, item.label))
        })
        .collect();
    assert_eq!(
        homes,
        vec![("View", "Appearance…")],
        "one Appearance command, and it lives under View",
    );
    assert!(
        !menu::MENUS.iter().any(|menu| menu.title == "Settings"),
        "the empty Settings menu is replaced by the top-bar gear, not kept",
    );
    assert!(
        !menu::MENUS
            .iter()
            .flat_map(|menu| menu.items.iter())
            .any(|item| item.label == "Appearance…" && item.action != MenuAction::OpenAppearance),
        "no other menu item claims an Appearance label with a different action",
    );
}

/// Run one egui pass with one `?` press and report what the real help-key
/// check sees.
fn question_mark_fires(modifiers: egui::Modifiers) -> bool {
    let ctx = support::context();
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::ModifiersChanged(modifiers));
    input.events.push(egui::Event::Key {
        key: egui::Key::Slash,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    });
    let mut fired = None;
    let mut output = ctx.run_pass(input, |ctx| {
        if fired.is_none() {
            fired = Some(menu::help_key_pressed(ctx));
        }
    });
    output.textures_delta.clear();
    fired.unwrap_or(false)
}

#[test]
fn question_mark_toggles_help_without_firing_other_shortcuts() {
    assert!(
        question_mark_fires(egui::Modifiers::SHIFT),
        "Shift+/ (?) toggles the help overlay",
    );
    assert!(
        !question_mark_fires(egui::Modifiers::NONE),
        "a bare slash is not the help key",
    );
    assert!(
        !question_mark_fires(egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT)),
        "Ctrl+Shift+/ must not toggle help",
    );
}
