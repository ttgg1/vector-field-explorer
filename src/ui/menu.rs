//! The pure menu seam (ticket 15): the menu table, the shortcut table, and
//! `apply_action`, which turns a picked [`MenuAction`] into the mutations the
//! UI state owns plus the [`SideEffect`] only the app can run (open a popover,
//! request a capture, quit, copy text).
//!
//! The top bar renders [`MENUS`] and looks shortcut labels up in [`SHORTCUTS`];
//! it never wires behaviour itself, so the menu contents and the keyboard are
//! one table each and stay in step with [`MenuAction::ALL`] under the tests in
//! `tests/menu_test.rs`.

use eframe::egui;

use crate::camera::OrbitCamera;
use crate::edit_history::EditScope;
use crate::fly_camera::{FlyCamera, toggle_fly};
use crate::interaction::{Bindings, InteractionAction, KeyChord};
use crate::render::Camera;
use crate::source_scene::FieldMode;
use crate::ui::layout::LayoutState;
use crate::ui::sidebar::Controls;
use crate::view_command;
use crate::viewmodel::State;

/// Display-only fly-centre label (ticket 70). Fly toggle and movement stay on
/// the physical-key path and are not part of the binding model.
pub const FLY_SHORTCUT: &str = "C";
/// Reserved edit-history labels. Undo and redo are never remappable.
pub const UNDO_SHORTCUT: &str = "Ctrl+Z";
pub const REDO_SHORTCUT: &str = "Ctrl+Shift+Z";

/// About dialog facts, all from the package metadata except the display name.
/// The version is the compile-time seam, so a nightly build reports its
/// `<version>-nightly.<date>+<sha>` string (ticket 42).
pub const ABOUT_NAME: &str = "Vector Field Explorer";
pub const ABOUT_VERSION: &str = crate::version::VERSION;
pub const ABOUT_LICENSE: &str = "GPL-3.0-only";
pub const ABOUT_URL: &str = "https://github.com/ttgg1/vector-field-explorer";
/// The one-line pitch shown in About and on the browser page.
pub const ABOUT_TAGLINE: &str = "A formula-driven vector-field explorer for 2D and 3D fields.";
/// Legal holder while the project has no separate legal entity (ticket 19 may
/// replace it once the owner confirms a name).
pub const ABOUT_COPYRIGHT: &str = "Copyright © 2026 The Vector Field Explorer authors.";
/// The deployed browser build, linked from About.
pub const ABOUT_SITE_URL: &str = "https://ttgg1.github.io/vector-field-explorer/";
/// The static native-download page beside the browser build (ticket 16a),
/// linked from Help. The URL 404s until the first Pages deploy (gated on the
/// `v0.1.0` release); the menu item only opens it. A deliberate public UI-link
/// constant mirroring [`ABOUT_SITE_URL`], not test-only API widening.
pub const DOWNLOAD_URL: &str = "https://ttgg1.github.io/vector-field-explorer/download.html";

/// Every command a menu item (or a shortcut) can dispatch. Adding a variant
/// requires adding it to a menu: `tests/menu_test.rs` pins reachability.
///
/// The macro defines the enum and `MenuAction::ALL` from one token list, so
/// the reachability test's variant list can never drift from the enum without
/// the compiler noticing.
macro_rules! menu_actions {
    ($( $(#[$attr:meta])* $variant:ident),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum MenuAction {
            $( $(#[$attr])* $variant),+
        }

        impl MenuAction {
            /// Every variant, in menu order. Used by the reachability test so
            /// a new variant cannot be forgotten in the table.
            pub const ALL: &'static [MenuAction] = &[$( $(#[$attr])* MenuAction::$variant),+];
        }
    };
}

menu_actions! {
    ExportScreenshot,
    ExportScreenshotSvg,
    ExportAnimation,
    Quit,
    CopyFormula,
    Undo,
    Redo,
    ResetColorScope,
    ResetSimulation,
    ResetDocument,
    ResetAllControls,
    ResetWorkspace,
    ToggleControls,
    #[cfg(not(target_arch = "wasm32"))]
    ToggleCas,
    TogglePresets,
    ToggleAppearancePanel,
    ToggleInteractionPanel,
    OpenInteraction,
    ToggleFly,
    ResetLayout,
    ResetCamera,
    ToggleHelp,
    ShowHelpTable,
    StartTour,
    OpenAppearance,
    OpenDownloadPage,
    About,
}

/// What the app must do after the pure state mutation: the effects the menu
/// seam cannot perform without a window or a GPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideEffect {
    /// The action only mutated [`UiState`].
    None,
    /// Show the appearance popover anchored to the top-bar gear.
    OpenAppearance,
    /// Show the About dialog.
    ShowAbout,
    /// Show the full keyboard & mouse window (all three help groups).
    ShowHelp,
    /// Start the guided tour, or restart it at the first stop.
    StartTour,
    /// Show the animation export dialog.
    Animation,
    /// Ask the screenshot capture for one frame.
    Screenshot,
    /// Ask for an SVG (vector) screenshot of the current 2D view.
    ScreenshotSvg,
    /// Close the window.
    Quit,
    /// Put `text` on the clipboard.
    CopyText(String),
    /// The action is unavailable in this view; report `reason` and perform no
    /// side effect.
    Unavailable(&'static str),
    /// Open `url` in the user's browser.
    OpenUrl(String),
    /// Give the side panels fresh ids so the default widths apply again.
    ResetLayout,
    /// Apply the previous edit-history snapshot.
    Undo,
    /// Re-apply the next edit-history snapshot.
    Redo,
    /// Run the one recorded scoped-reset seam in the app.
    ResetScope(EditScope),
    /// Reset the sidebar's view/display controls through the app reset seam.
    ResetAllControls,
    /// Reset mode scenes, plot state and the CAS session through the app seam.
    ResetWorkspace,
}

/// One entry in a dropdown. The shortcut hint (if any) is looked up in
/// [`SHORTCUTS`] by action, so it is defined exactly once.
#[derive(Debug, Clone, Copy)]
pub struct MenuItem {
    pub label: &'static str,
    pub action: MenuAction,
}

/// One top-level menu.
#[derive(Debug, Clone, Copy)]
pub struct Menu {
    pub title: &'static str,
    pub items: &'static [MenuItem],
}

/// The v1 menu bar. No dead or greyed-out entries: every item dispatches an
/// action that does something today.
pub const MENUS: &[Menu] = &[
    Menu {
        title: "File",
        items: &[
            MenuItem {
                label: "Export screenshot…",
                action: MenuAction::ExportScreenshot,
            },
            MenuItem {
                label: "Export screenshot (SVG)…",
                action: MenuAction::ExportScreenshotSvg,
            },
            MenuItem {
                label: "Export animation…",
                action: MenuAction::ExportAnimation,
            },
            MenuItem {
                label: "Quit",
                action: MenuAction::Quit,
            },
        ],
    },
    Menu {
        title: "Edit",
        items: &[
            MenuItem {
                label: "Undo",
                action: MenuAction::Undo,
            },
            MenuItem {
                label: "Redo",
                action: MenuAction::Redo,
            },
            MenuItem {
                label: "Copy formula",
                action: MenuAction::CopyFormula,
            },
            MenuItem {
                label: "Reset colour scope",
                action: MenuAction::ResetColorScope,
            },
            MenuItem {
                label: "Reset simulation",
                action: MenuAction::ResetSimulation,
            },
            MenuItem {
                label: "Reset all controls",
                action: MenuAction::ResetAllControls,
            },
            MenuItem {
                label: "Reset workspace",
                action: MenuAction::ResetWorkspace,
            },
            MenuItem {
                label: "Reset document",
                action: MenuAction::ResetDocument,
            },
        ],
    },
    Menu {
        title: "View",
        items: &[
            MenuItem {
                label: "Toggle Controls",
                action: MenuAction::ToggleControls,
            },
            #[cfg(not(target_arch = "wasm32"))]
            MenuItem {
                label: "Toggle CAS",
                action: MenuAction::ToggleCas,
            },
            MenuItem {
                label: "Toggle Presets",
                action: MenuAction::TogglePresets,
            },
            // Ticket 65: the sidebar Camera section is the one visible fly
            // control; C keeps dispatching `ToggleFly` through this table.
            MenuItem {
                label: "Reset layout",
                action: MenuAction::ResetLayout,
            },
            MenuItem {
                label: "Reset camera",
                action: MenuAction::ResetCamera,
            },
            // The user reported looking for color controls under View (ticket
            // 41). Ticket 59 removed the duplicate Settings entry, so this is
            // the one menu command that opens the Appearance popover.
            MenuItem {
                label: "Appearance…",
                action: MenuAction::OpenAppearance,
            },
            MenuItem {
                label: "Toggle Interaction",
                action: MenuAction::ToggleInteractionPanel,
            },
            MenuItem {
                label: "Interaction…",
                action: MenuAction::OpenInteraction,
            },
        ],
    },
    Menu {
        title: "Help",
        items: &[
            MenuItem {
                label: "Keyboard & mouse",
                action: MenuAction::ShowHelpTable,
            },
            // One truthful label for both states: the action starts an idle
            // tour and restarts a running or finished one at the first stop.
            MenuItem {
                label: "Start or restart tour",
                action: MenuAction::StartTour,
            },
            MenuItem {
                label: "Download desktop app",
                action: MenuAction::OpenDownloadPage,
            },
            MenuItem {
                label: "About Vector Field Explorer",
                action: MenuAction::About,
            },
        ],
    },
];

/// One keyboard shortcut that is not part of the interaction binding model:
/// the reserved undo/redo chords and the display-only fly toggle. Remappable
/// actions resolve through [`Bindings`] instead.
#[derive(Debug, Clone, Copy)]
pub struct Shortcut {
    pub action: MenuAction,
    pub label: &'static str,
    pub key: egui::Key,
    pub modifiers: egui::Modifiers,
    pub global: bool,
}

/// The static shortcut table: reserved chords plus the physical fly hint. The
/// remappable actions live in `Bindings`, so their labels and routing have one
/// source of truth each.
pub const SHORTCUTS: &[Shortcut] = &[
    Shortcut {
        action: MenuAction::Undo,
        label: UNDO_SHORTCUT,
        key: egui::Key::Z,
        modifiers: egui::Modifiers::COMMAND,
        global: false,
    },
    Shortcut {
        action: MenuAction::Redo,
        label: REDO_SHORTCUT,
        key: egui::Key::Z,
        modifiers: egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
        global: false,
    },
    Shortcut {
        action: MenuAction::ToggleFly,
        label: FLY_SHORTCUT,
        key: egui::Key::C,
        modifiers: egui::Modifiers::NONE,
        global: false,
    },
];

/// The interaction-model action backing `action`, for the menu commands that
/// are remappable. View actions are handled by their separate keyboard/view
/// seam and are deliberately absent.
pub fn interaction_action_for(action: MenuAction) -> Option<InteractionAction> {
    Some(match action {
        MenuAction::ToggleControls => InteractionAction::ToggleControls,
        MenuAction::TogglePresets => InteractionAction::TogglePresets,
        MenuAction::ToggleAppearancePanel => InteractionAction::ToggleAppearance,
        MenuAction::ToggleInteractionPanel => InteractionAction::ToggleInteraction,
        MenuAction::ToggleHelp => InteractionAction::ToggleHelp,
        MenuAction::ExportScreenshot => InteractionAction::Screenshot,
        MenuAction::CopyFormula => InteractionAction::CopyFormula,
        MenuAction::Quit => InteractionAction::Quit,
        _ => return None,
    })
}

/// The menu command an interaction action dispatches, if it has a menu entry.
pub fn menu_action_for(action: InteractionAction) -> Option<MenuAction> {
    Some(match action {
        InteractionAction::ToggleControls => MenuAction::ToggleControls,
        InteractionAction::TogglePresets => MenuAction::TogglePresets,
        InteractionAction::ToggleAppearance => MenuAction::ToggleAppearancePanel,
        InteractionAction::ToggleInteraction => MenuAction::ToggleInteractionPanel,
        InteractionAction::ToggleHelp => MenuAction::ToggleHelp,
        InteractionAction::Screenshot => MenuAction::ExportScreenshot,
        InteractionAction::CopyFormula => MenuAction::CopyFormula,
        InteractionAction::Quit => MenuAction::Quit,
        _ => return None,
    })
}

/// A chord label in the menu's platform spelling: `Mod` becomes `Ctrl` on
/// Linux/Windows and `Cmd` on macOS, matching the labels the menus have always
/// shown. The Interaction panel uses [`KeyChord::label`]'s `Mod` spelling.
pub fn chord_shortcut_label(chord: KeyChord) -> String {
    let mod_name = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    let mut label = chord.label();
    if let Some(rest) = label.strip_prefix("Mod+") {
        label = format!("{mod_name}+{rest}");
    }
    label
}

/// The shortcut bound to a static (non-remappable) action, if any.
pub fn shortcut_for(action: MenuAction) -> Option<&'static Shortcut> {
    SHORTCUTS.iter().find(|shortcut| shortcut.action == action)
}

/// The label shown beside `action`'s menu item, read from the active bindings
/// for remappable commands and from the static table for reserved ones.
pub fn shortcut_label(action: MenuAction, bindings: &Bindings) -> Option<String> {
    if let Some(interaction) = interaction_action_for(action) {
        return bindings.chord(interaction).map(chord_shortcut_label);
    }
    if action == MenuAction::ShowHelpTable {
        return shortcut_label(MenuAction::ToggleHelp, bindings);
    }
    shortcut_for(action).map(|shortcut| shortcut.label.to_owned())
}

/// The hint shown beside `item`. Help > Keyboard & mouse opens the full table
/// while F1 toggles the compact overlay, so it shows the help chord too.
pub fn item_shortcut_label(item: &MenuItem, bindings: &Bindings) -> Option<String> {
    match item.action {
        MenuAction::ShowHelpTable => shortcut_label(MenuAction::ToggleHelp, bindings),
        action => shortcut_label(action, bindings),
    }
}

/// Whether `shortcut` may fire this frame. Every shortcut stays inert while a
/// text field has focus except the global ones (Ctrl+Q).
pub fn shortcut_allowed(shortcut: &Shortcut, text_edit_focused: bool) -> bool {
    shortcut.global || !text_edit_focused
}

/// Consume this frame's pressed shortcuts and report the actions to dispatch,
/// in binding-table order followed by the static reserved table. Called before
/// any widget so a focused text field never receives a key the menu owns.
/// Matching is exact: an extra modifier never fires a plain chord.
pub fn shortcut_actions(ctx: &egui::Context, bindings: &Bindings) -> Vec<MenuAction> {
    let text_edit_focused = ctx.text_edit_focused();
    ctx.input_mut(|input| {
        let modifiers = input.modifiers;
        let mut actions = Vec::new();
        for action in InteractionAction::REMAPPABLE {
            let Some(menu_action) = menu_action_for(action) else {
                continue;
            };
            if !action.is_global() && text_edit_focused {
                continue;
            }
            let Some(chord) = bindings.chord(action) else {
                continue;
            };
            if modifiers.matches_exact(view_command::egui_modifiers(chord))
                && input.consume_key(view_command::egui_modifiers(chord), chord.key)
            {
                actions.push(menu_action);
            }
        }
        for shortcut in SHORTCUTS {
            // Ticket 70: ToggleFly is handled on the physical key.
            if shortcut.action == MenuAction::ToggleFly
                || !shortcut_allowed(shortcut, text_edit_focused)
            {
                continue;
            }
            if modifiers.matches_exact(shortcut.modifiers)
                && input.consume_key(shortcut.modifiers, shortcut.key)
            {
                actions.push(shortcut.action);
            }
        }
        actions
    })
}

/// Whether this frame pressed `?` (Shift+/ on a US layout), the secondary help
/// shortcut. It is not in [`SHORTCUTS`] because that table keeps exactly one
/// key per action (F1); the help overlay documents both. Inert while a text
/// field has focus, like every camera/view key.
pub fn help_key_pressed(ctx: &egui::Context) -> bool {
    if ctx.text_edit_focused() {
        return false;
    }
    ctx.input(|input| {
        let modifiers = input.modifiers;
        modifiers.shift
            && !modifiers.ctrl
            && !modifiers.command
            && !modifiers.alt
            && !modifiers.mac_cmd
            && input.key_pressed(egui::Key::Slash)
    })
}

/// The state a menu action mutates: everything the pure seam can touch. The
/// app builds one per dispatch from its own fields, so there is no second copy
/// of the layout, camera, viewmodel or controls records.
pub struct UiState<'a> {
    pub layout: &'a mut LayoutState,
    pub orbit: &'a mut OrbitCamera,
    /// The active fly camera, if any (ticket 46). Shared so the menu can leave
    /// fly mode before an orbit command and toggle it from View > Fly camera.
    pub fly: &'a mut Option<FlyCamera>,
    pub camera: &'a mut Camera,
    pub state: &'a mut State,
    pub controls: &'a mut Controls,
}

/// Reset the orbit/2D camera pose to its documented defaults and leave fly
/// mode. The framing rule behind the app's recorded `EditScope::Camera` reset;
/// the pure menu seam only reports that scope through `SideEffect`.
pub fn reset_camera_pose(
    orbit: &mut OrbitCamera,
    camera: &mut Camera,
    fly: &mut Option<FlyCamera>,
) {
    // Reset is an orbit framing command: leave fly first so the reset applies
    // to the view the user sees, and the old fly pose is gone.
    *fly = None;
    *orbit = OrbitCamera::default();
    *camera = Camera::default();
}

/// Scope text shown on hover for reset actions, matching their labels.
pub fn action_tooltip(action: MenuAction) -> Option<&'static str> {
    Some(match action {
        MenuAction::ResetColorScope => {
            "Resets only the colour mapping: palette, ramp, scale, quantity and range. A real reset leaves the active saved scene's content untouched and unbinds it; keeps formula, parameters, density, domain, overlays/probes, mode scenes, plot state, camera and clock. A document change is one undoable step; a no-op changes nothing and records no undo."
        }
        MenuAction::ResetSimulation => {
            "Resets runtime simulation only: restarts the clock at 0, playing, 1x and clears live particles, trails and click seeds. Leaves the document and the active saved-scene binding (including autosave) unchanged. Not undoable."
        }
        MenuAction::ResetAllControls => {
            "Resets view/display controls: density, colour mapping/range, domain, arrows, grid/axes, streamline and particle settings, left-click action, fly mode and scalar grid/contours. Leaves formula, parameters, mode scenes, plot state, overlays/probes, CAS, camera pose, clock and click seeds intact; a real reset unbinds any active saved scene without changing it. Resetting particles off clears the live particle cloud. A document change is one undoable step; a no-op or fly-only reset records no document undo."
        }
        MenuAction::ResetWorkspace => {
            "Clears durable mode scenes (Sources, Induction, ODE, Materials, Maxwell), plot state and the native CAS session, returning to Formula. Keeps formula, parameters, display controls, camera pose and fly mode, clock, simulation time, runtime simulation, overlays and probes intact; a real reset unbinds any active saved scene without changing it. A document change is one undoable document step; undo restores the document but CAS stays cleared. CAS clearing is not undoable, and a CAS-only or no-op reset records no document undo."
        }
        MenuAction::ResetDocument => {
            "Resets the whole document: all mode scenes, formula, parameters, overlays/probes, camera pose and fly mode, display controls and plot state. Preserves the CAS session, clock, simulation time and click seeds; a real reset unbinds any active saved scene without changing it. Resetting particles/streamlines off clears the live particle cloud. A document change is one undoable step; a no-op or fly-only reset records no document undo."
        }
        MenuAction::ResetCamera => {
            "Resets the orbit/2D camera pose to its default and leaves fly mode. Leaves the document, plot state and saved scene content intact; a real reset unbinds any active saved scene. A document change is one undoable step; a no-op or fly-only reset records no document undo."
        }
        _ => return None,
    })
}

/// The history entry label for a reset action. Runtime-only simulation reset
/// is undo-free, so it has no history label.
pub fn reset_history_label(action: MenuAction) -> Option<&'static str> {
    Some(match action {
        MenuAction::ResetColorScope => "reset colour",
        MenuAction::ResetCamera => "reset camera",
        MenuAction::ResetAllControls => "reset all controls",
        MenuAction::ResetWorkspace => "reset workspace",
        MenuAction::ResetDocument => "reset document",
        _ => return None,
    })
}

/// Concise post-action reset receipt naming the changed scope. `saved_scene_unbound`
/// is true only when the reset actually dropped an active binding, and
/// `document_changed` reports whether a document undo entry was recorded; a
/// document reset that changed only runtime/CAS view state says so truthfully.
/// Returns `None` for non-reset actions.
pub fn reset_receipt_text(
    action: MenuAction,
    saved_scene_unbound: bool,
    document_changed: bool,
) -> Option<String> {
    let summary = match action {
        MenuAction::ResetColorScope => {
            "Colour scope reset: palette, ramp, scale, quantity and range."
        }
        MenuAction::ResetSimulation => {
            "Simulation reset: clock 0 (playing, 1x), particles and click seeds cleared; saved-scene binding kept. Not undoable."
        }
        MenuAction::ResetAllControls => {
            "Display controls reset: density, colour/range, domain, arrows, grid/axes, streamlines, particles, fly, click and scalar grid/contours."
        }
        MenuAction::ResetWorkspace => {
            "Workspace reset: mode scenes, plot state and CAS cleared; formula, parameters, camera/fly, controls, overlays/probes, clock and runtime kept."
        }
        MenuAction::ResetDocument => {
            "Document reset: all scenes, formula, parameters, overlays/probes, camera/fly, controls and plot cleared; CAS, clock, time and click seeds kept."
        }
        MenuAction::ResetCamera => "Camera reset: default pose, fly left.",
        _ => return None,
    };
    let mut text = summary.to_owned();
    if saved_scene_unbound {
        text.push_str(" Saved scene unbound.");
    }
    if reset_history_label(action).is_some() && !document_changed {
        text.push_str(" Document unchanged; no undo entry.");
    }
    Some(text)
}

/// Why Copy formula is unavailable in the current view. Scalar plots always
/// have an editable source; the vector view has one only in Formula mode.
/// Sources, Induction, ODE, Materials and Maxwell show their own models, so
/// copying the preserved Formula text would leak a hidden stale formula.
pub const COPY_FORMULA_UNAVAILABLE_REASON: &str =
    "No formula source in this mode; switch to Formula or a Curve/Surface plot to copy.";

/// The reason Copy formula is unavailable for `state`, or `None` when the
/// active source can be copied. One decision feeds the menu item, the
/// interaction shortcut and any future command-palette entry.
pub fn copy_formula_reason(state: &State) -> Option<&'static str> {
    (state.is_vector_mode() && state.field_mode != FieldMode::Formula)
        .then_some(COPY_FORMULA_UNAVAILABLE_REASON)
}

/// Apply `action` to the UI state and report what the app must still do.
pub fn apply_action(action: MenuAction, ui: &mut UiState<'_>) -> SideEffect {
    match action {
        MenuAction::ExportScreenshot => SideEffect::Screenshot,
        MenuAction::ExportScreenshotSvg => SideEffect::ScreenshotSvg,
        MenuAction::ExportAnimation => SideEffect::Animation,
        MenuAction::Quit => SideEffect::Quit,
        MenuAction::CopyFormula => match copy_formula_reason(ui.state) {
            Some(reason) => SideEffect::Unavailable(reason),
            None => SideEffect::CopyText(ui.state.active_source().to_string()),
        },
        MenuAction::Undo => SideEffect::Undo,
        MenuAction::Redo => SideEffect::Redo,
        MenuAction::ResetColorScope => SideEffect::ResetScope(EditScope::Color),
        MenuAction::ResetSimulation => SideEffect::ResetScope(EditScope::Simulation),
        MenuAction::ResetDocument => SideEffect::ResetScope(EditScope::All),
        MenuAction::ResetAllControls => SideEffect::ResetAllControls,
        MenuAction::ResetWorkspace => SideEffect::ResetWorkspace,
        #[cfg(not(target_arch = "wasm32"))]
        MenuAction::ToggleCas => {
            ui.layout.toggle_cas();
            SideEffect::None
        }
        MenuAction::ToggleControls => {
            ui.layout.toggle_controls();
            SideEffect::None
        }
        MenuAction::TogglePresets => {
            ui.layout.toggle_presets();
            SideEffect::None
        }
        MenuAction::ToggleAppearancePanel => {
            ui.layout.toggle_appearance();
            SideEffect::None
        }
        MenuAction::ToggleInteractionPanel => {
            ui.layout.toggle_interaction();
            SideEffect::None
        }
        MenuAction::OpenInteraction => {
            // Open is idempotent; the compact app routes it to its sheet.
            ui.layout.interaction_expanded = true;
            SideEffect::None
        }
        MenuAction::ToggleFly => {
            // Free flight is 3D-only; `toggle_fly` ignores the key in 2D.
            toggle_fly(ui.fly, ui.orbit, ui.state.is_3d(), ui.controls.sensitivity);
            SideEffect::None
        }
        MenuAction::ResetLayout => {
            ui.layout.reset();
            ui.controls.legend_panel.reset();
            SideEffect::ResetLayout
        }
        MenuAction::ResetCamera => SideEffect::ResetScope(EditScope::Camera),
        MenuAction::ToggleHelp => {
            ui.layout.toggle_help();
            SideEffect::None
        }
        MenuAction::ShowHelpTable => SideEffect::ShowHelp,
        MenuAction::StartTour => SideEffect::StartTour,
        MenuAction::OpenAppearance => SideEffect::OpenAppearance,
        MenuAction::OpenDownloadPage => SideEffect::OpenUrl(DOWNLOAD_URL.to_string()),
        MenuAction::About => SideEffect::ShowAbout,
    }
}
