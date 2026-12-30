//! Conventional top menu bar (ticket 15): File / Edit / View / Help, the
//! top-bar Appearance gear, and the screenshot action at the right end. It
//! replaces ticket 14's View/Settings/Help button row.
//!
//! The bar renders [`crate::ui::menu::MENUS`] and reports the picked
//! [`MenuAction`]; the app applies it through `menu::apply_action`, so menu
//! behaviour is testable without a window. The Appearance popover and the About
//! dialog are the only stateful surfaces left here — they need egui anchoring
//! and therefore cannot live in the pure seam.

use eframe::egui;

use crate::plot::PlotKind;
use crate::screenshot::Screenshot;
use crate::ui::branding;
use crate::ui::menu::{self, MENUS, MenuAction};
use crate::ui::style_panel::{self, AppStyle};

/// The gear button that anchors the Appearance popover. Ticket 59 replaced the
/// Settings menu (whose only item was Appearance…) with this button, leaving
/// `View > Appearance…` as the one menu command.
pub const APPEARANCE_BUTTON_LABEL: &str = "⚙";

/// One point of wheel scroll zooms by `exp(rate * points)`: about 10.5% per
/// typical 50-point notch, and the reciprocal when scrolling the other way.
pub const WHEEL_ZOOM_RATE: f32 = 0.002;

/// The pure part of the wheel zoom: map wheel points to a multiplicative zoom
/// factor (`> 1` = closer). A negative delta zooms out, and a nonsense delta
/// leaves the view alone.
pub fn wheel_zoom_factor(scroll_points: f32) -> f32 {
    if !scroll_points.is_finite() {
        return 1.0;
    }
    let factor = (scroll_points * WHEEL_ZOOM_RATE).exp();
    if factor.is_finite() && factor > 0.0 {
        factor
    } else {
        1.0
    }
}

/// This frame's viewport zoom factor: the pinch/ctrl-scroll delta egui reports
/// times the plain-wheel delta (egui routes ctrl-scroll into `zoom_delta`, so
/// the two never double-count the same wheel notch).
pub fn wheel_zoom(ctx: &egui::Context) -> f32 {
    ctx.input(|i| {
        let pinch = i.zoom_delta();
        let pinch = if pinch.is_finite() && pinch > 0.0 {
            pinch
        } else {
            1.0
        };
        let factor = pinch * wheel_zoom_factor(i.smooth_scroll_delta.y);
        if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        }
    })
}

/// Whether a click this frame dismisses the Appearance popover.
///
/// The popover owns a nested color-picker popup, which egui draws as a separate
/// floating area — often beyond the popover's own rect. `CloseOnClickOutside`
/// compares layers, so it treated every picker click as an outside click and
/// closed the popover mid-pick (ticket 41). A click on the popover, or on the
/// picker's own layer while it is open, is inside; any other click dismisses.
pub fn dismisses_appearance_popover(
    any_click: bool,
    click_pos: Option<egui::Pos2>,
    popover_rect: egui::Rect,
    layer_under_pointer: Option<egui::LayerId>,
    accent_popup_layer: Option<egui::LayerId>,
) -> bool {
    if !any_click {
        return false;
    }
    let Some(pos) = click_pos else {
        return false;
    };
    if popover_rect.contains(pos) {
        return false;
    }
    if accent_popup_layer.is_some() && accent_popup_layer == layer_under_pointer {
        return false;
    }
    true
}

/// The compact bar's hamburger button. It opens one flat dropdown with every
/// [`MENUS`] group, so the same commands stay one tap away on a phone.
pub const HAMBURGER_LABEL: &str = "☰";

/// Inline SVG path for the GitHub mark (rendered as a texture).
pub const GITHUB_SVG_PATH: &str = "M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38C13.71 14.53 16 11.54 16 8c0-4.42-3.58-8-8-8z";

/// Parse a number from `s` starting at `i`, advancing `i`.
pub fn parse_num(s: &str, i: &mut usize) -> f32 {
    let bytes = s.as_bytes();
    while *i < bytes.len() && (bytes[*i].is_ascii_whitespace() || bytes[*i] == b',') {
        *i += 1;
    }
    let start = *i;
    if *i < bytes.len() && matches!(bytes[*i], b'+' | b'-') {
        *i += 1;
    }
    let digits_before = *i;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
    }
    let mut has_digits = *i > digits_before;
    if *i < bytes.len() && bytes[*i] == b'.' {
        *i += 1;
        let digits_after = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        has_digits |= *i > digits_after;
    }
    if !has_digits {
        *i = start;
        return 0.0;
    }
    let mantissa_end = *i;
    if *i < bytes.len() && matches!(bytes[*i], b'e' | b'E') {
        let exponent = *i;
        *i += 1;
        if *i < bytes.len() && matches!(bytes[*i], b'+' | b'-') {
            *i += 1;
        }
        let exponent_digits = *i;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
        }
        if *i == exponent_digits {
            *i = mantissa_end;
            let _ = exponent;
        }
    }
    s[start..*i].parse().unwrap_or(0.0)
}

/// Rasterise [`GITHUB_SVG_PATH`] into a polygon (sampled cubic beziers).
pub fn github_path_points() -> Vec<(f32, f32)> {
    let path = GITHUB_SVG_PATH;
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let mut i = 0usize;
    let mut cmd = ' ';
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;
    let mut sx = 0.0f32;
    let mut sy = 0.0f32;
    let bytes = path.as_bytes();
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = bytes[i] as char;
            i += 1;
            continue;
        }
        match cmd {
            'M' => {
                let x = parse_num(path, &mut i);
                let y = parse_num(path, &mut i);
                cx = x;
                cy = y;
                sx = cx;
                sy = cy;
                pts.push((cx, cy));
            }
            'm' => {
                let x = parse_num(path, &mut i);
                let y = parse_num(path, &mut i);
                cx += x;
                cy += y;
                sx = cx;
                sy = cy;
                pts.push((cx, cy));
            }
            'L' => {
                let x = parse_num(path, &mut i);
                let y = parse_num(path, &mut i);
                cx = x;
                cy = y;
                pts.push((cx, cy));
            }
            'l' => {
                let x = parse_num(path, &mut i);
                let y = parse_num(path, &mut i);
                cx += x;
                cy += y;
                pts.push((cx, cy));
            }
            'C' => {
                let x1 = parse_num(path, &mut i);
                let y1 = parse_num(path, &mut i);
                let x2 = parse_num(path, &mut i);
                let y2 = parse_num(path, &mut i);
                let x = parse_num(path, &mut i);
                let y = parse_num(path, &mut i);
                let (ox, oy) = (cx, cy);
                for k in 1..=16 {
                    let t = k as f32 / 16.0;
                    let u = 1.0 - t;
                    pts.push((
                        u * u * u * ox
                            + 3.0 * u * u * t * x1
                            + 3.0 * u * t * t * x2
                            + t * t * t * x,
                        u * u * u * oy
                            + 3.0 * u * u * t * y1
                            + 3.0 * u * t * t * y2
                            + t * t * t * y,
                    ));
                }
                cx = x;
                cy = y;
            }
            'c' => {
                let x1 = cx + parse_num(path, &mut i);
                let y1 = cy + parse_num(path, &mut i);
                let x2 = cx + parse_num(path, &mut i);
                let y2 = cy + parse_num(path, &mut i);
                let x = cx + parse_num(path, &mut i);
                let y = cy + parse_num(path, &mut i);
                let (ox, oy) = (cx, cy);
                for k in 1..=16 {
                    let t = k as f32 / 16.0;
                    let u = 1.0 - t;
                    pts.push((
                        u * u * u * ox
                            + 3.0 * u * u * t * x1
                            + 3.0 * u * t * t * x2
                            + t * t * t * x,
                        u * u * u * oy
                            + 3.0 * u * u * t * y1
                            + 3.0 * u * t * t * y2
                            + t * t * t * y,
                    ));
                }
                cx = x;
                cy = y;
            }
            'Z' | 'z' => {
                pts.push((sx, sy));
                cx = sx;
                cy = sy;
            }
            _ => {
                let _ = parse_num(path, &mut i);
            }
        }
    }
    pts
}

/// Cached GitHub mark texture, built from [`GITHUB_SVG_PATH`].
pub fn github_icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let key = "vfe-github-icon";
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::unique(key))) {
        return t;
    }
    let size = 32usize;
    let mut img =
        egui::ColorImage::new([size, size], vec![egui::Color32::TRANSPARENT; size * size]);
    let pts = github_path_points();
    let scale = size as f32 / 16.0;
    let n = pts.len();
    if n >= 3 {
        for y in 0..size {
            let mut xs: Vec<f32> = Vec::new();
            for k in 0..n {
                let (x1, y1) = pts[k];
                let (x2, y2) = pts[(k + 1) % n];
                let yf = (y as f32 + 0.5) / scale;
                if (y1 <= yf && y2 > yf) || (y2 <= yf && y1 > yf) {
                    let x = x1 + (yf - y1) / (y2 - y1) * (x2 - x1);
                    xs.push(x);
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for x in 0..size {
                let xf = (x as f32 + 0.5) / scale;
                let count = xs.iter().filter(|&&ix| ix < xf).count();
                if count % 2 == 1 {
                    img[(x, y)] = egui::Color32::WHITE;
                }
            }
        }
    }
    let t = ctx.load_texture(key, img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(key), t.clone()));
    t
}

/// Render-time menu availability and labels shared by the wide and compact
/// bars. Keeping them together stops the two call stacks from drifting and
/// keeps [`add_menu_item`] to one availability context.
#[derive(Clone, Copy)]
pub struct MenuContext<'a> {
    pub bindings: &'a crate::interaction::Bindings,
    pub mode_3d: bool,
    pub kind: PlotKind,
    pub animation_reason: Option<&'static str>,
    pub copy_formula_reason: Option<&'static str>,
    pub undo_label: Option<&'a str>,
    pub redo_label: Option<&'a str>,
}

impl<'a> MenuContext<'a> {
    /// Plain context for a view with no disabled-action or history labels.
    pub fn new(mode_3d: bool, kind: PlotKind, bindings: &'a crate::interaction::Bindings) -> Self {
        Self {
            bindings,
            mode_3d,
            kind,
            animation_reason: None,
            copy_formula_reason: None,
            undo_label: None,
            redo_label: None,
        }
    }
}

/// Add one menu item and close the current dropdown when it is picked. Shared
/// by the wide menu bar and the compact hamburger so the two cannot drift.
fn add_menu_item(ui: &mut egui::Ui, item: &menu::MenuItem, context: &MenuContext<'_>) -> bool {
    style_panel::restore_menu_button_padding(ui);
    // Ticket 65: no menu item is a toggle any more; the fly control lives in
    // the sidebar Camera section.
    let named = match item.action {
        MenuAction::Undo => context.undo_label.map(|label| format!("Undo {label}")),
        MenuAction::Redo => context.redo_label.map(|label| format!("Redo {label}")),
        _ => None,
    };
    let text = named.as_deref().unwrap_or(item.label);
    let shortcut = menu::item_shortcut_label(item, context.bindings);
    let mut button = egui::Button::new(text);
    if let Some(label) = &shortcut {
        button = button.shortcut_text(label.clone());
    }
    let reason = match item.action {
        MenuAction::ExportScreenshotSvg => svg_disabled_reason(context.kind, context.mode_3d),
        MenuAction::ExportAnimation => context.animation_reason,
        MenuAction::CopyFormula => context.copy_formula_reason,
        MenuAction::Undo if context.undo_label.is_none() => Some("Nothing to undo"),
        MenuAction::Redo if context.redo_label.is_none() => Some("Nothing to redo"),
        _ => None,
    };
    let scope_tip = menu::action_tooltip(item.action);
    let response = match reason {
        Some(reason) => ui.add_enabled(false, button).on_disabled_hover_text(reason),
        None => {
            let response = ui.add(button);
            // The menu row already carries the name; the tooltip repeats it
            // with the keyboard path so the label is readable before clicking.
            // Reset actions show their explicit scope instead.
            let tooltip =
                scope_tip
                    .map(str::to_owned)
                    .or_else(|| match (named.as_deref(), shortcut) {
                        (Some(label), Some(shortcut)) => Some(format!("{label} ({shortcut})")),
                        (Some(label), None) => Some(label.to_owned()),
                        _ => None,
                    });
            match tooltip {
                Some(tooltip) => response.on_hover_text(tooltip),
                None => response,
            }
        }
    };
    let clicked = response.clicked();
    if clicked {
        // Every item is a one-shot command: close the dropdown so the next
        // click lands on the app, not the menu.
        ui.close();
    }
    clicked
}

/// The screenshot button shared by both bars. Returns whether it was clicked.
fn screenshot_button(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    bindings: &crate::interaction::Bindings,
) -> bool {
    let tooltip = match menu::shortcut_label(MenuAction::ExportScreenshot, bindings) {
        Some(label) => format!("Save the viewport exactly as it looks now ({label})"),
        None => "Save the viewport exactly as it looks now".to_string(),
    };
    let clicked = ui.button("Screenshot").on_hover_text(tooltip).clicked();
    screenshot.toast(ui);
    clicked
}

fn screenshot_svg_button(ui: &mut egui::Ui, mode_3d: bool, kind: PlotKind) -> bool {
    let reason = svg_disabled_reason(kind, mode_3d);
    let response = ui
        .add_enabled(reason.is_none(), egui::Button::new("Screenshot as SVG"))
        .on_hover_text("Save the 2D viewport as a vector SVG");
    let response = match reason {
        Some(reason) => response.on_disabled_hover_text(reason),
        None => response,
    };
    response.clicked()
}

/// Why the SVG export is unavailable, or `None` when it is enabled. Scalar
/// kinds use the exact shared constant; the existing vector 3D-only reason is
/// unchanged.
pub fn svg_disabled_reason(kind: PlotKind, mode_3d: bool) -> Option<&'static str> {
    if let Err(message) = crate::screenshot::svg_export_allowed(kind) {
        return Some(message);
    }
    if !crate::screenshot::svg_export_enabled(mode_3d) {
        return Some("SVG export is 2D only; use PNG in 3D");
    }
    None
}

/// The Appearance popover anchored to the gear, including ticket 41's
/// color-picker dismissal rule. Returns whether the style record changed.
fn appearance_popover(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    button: &egui::Response,
    appearance_open: &mut bool,
) -> bool {
    let mut style_changed = false;
    let mut accent_popup_id = egui::Id::NULL;
    let response = egui::Popup::new(
        button.id.with("appearance_popover"),
        ui.ctx().clone(),
        button,
        button.layer_id,
    )
    .anchor_widget(button.id)
    .open_bool(appearance_open)
    // Dismissal is decided below, where the nested color picker's layer
    // can be excluded from "outside" (ticket 41).
    .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
    .show(|ui| {
        ui.set_width(260.0);
        ui.label(egui::RichText::new("Appearance").strong());
        let controls = style_panel::show_controls(ui, style);
        style_changed = controls.changed;
        accent_popup_id = controls.accent_popup_id;
    });

    if let Some(popover) = response {
        let accent_open =
            accent_popup_id != egui::Id::NULL && egui::Popup::is_id_open(ui.ctx(), accent_popup_id);
        let accent_layer =
            accent_open.then(|| egui::LayerId::new(egui::Order::Foreground, accent_popup_id));
        let (any_click, click_pos) = ui
            .ctx()
            .input(|input| (input.pointer.any_click(), input.pointer.interact_pos()));
        let layer_under_pointer = click_pos.and_then(|pos| ui.ctx().layer_id_at(pos));
        // The gear click that opens the popover is outside its rect this
        // frame, so it must not immediately dismiss what it just opened.
        if !button.clicked()
            && dismisses_appearance_popover(
                any_click,
                click_pos,
                popover.response.rect,
                layer_under_pointer,
                accent_layer,
            )
        {
            *appearance_open = false;
        }
    }
    style_changed
}

/// Draw the menu bar. Returns the action the user picked (if any) and whether
/// the appearance popover changed the style record (the app re-applies it in
/// the same frame). `appearance_open` is the popover's visibility flag, toggled
/// by the gear and set by the `View > Appearance…` command.
pub fn show(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    screenshot: &Screenshot,
    appearance_open: &mut bool,
    mode_3d: bool,
) -> (Option<MenuAction>, bool) {
    show_with_context(
        ui,
        style,
        screenshot,
        appearance_open,
        MenuContext::new(
            mode_3d,
            PlotKind::VectorField,
            &crate::interaction::Bindings::default_bindings(),
        ),
    )
}

/// [`show`] with the active interaction bindings driving the shortcut labels.
pub fn show_with_bindings(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    screenshot: &Screenshot,
    appearance_open: &mut bool,
    mode_3d: bool,
    bindings: &crate::interaction::Bindings,
) -> (Option<MenuAction>, bool) {
    show_with_context(
        ui,
        style,
        screenshot,
        appearance_open,
        MenuContext::new(mode_3d, PlotKind::VectorField, bindings),
    )
}

/// Wide menu bar with the active plot kind, so scalar SVG is disabled with its
/// exact explanation instead of the vector 3D reason.
pub fn show_with_plot_kind(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    screenshot: &Screenshot,
    appearance_open: &mut bool,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
) -> (Option<MenuAction>, bool) {
    let bindings = crate::interaction::Bindings::default_bindings();
    let mut context = MenuContext::new(mode_3d, kind, &bindings);
    context.animation_reason = animation_reason;
    show_with_context(ui, style, screenshot, appearance_open, context)
}

/// [`show_with_plot_kind`] with the active interaction bindings.
#[allow(clippy::too_many_arguments)]
pub fn show_with_plot_kind_bindings(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    screenshot: &Screenshot,
    appearance_open: &mut bool,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
    bindings: &crate::interaction::Bindings,
) -> (Option<MenuAction>, bool) {
    let mut context = MenuContext::new(mode_3d, kind, bindings);
    context.animation_reason = animation_reason;
    show_with_context(ui, style, screenshot, appearance_open, context)
}

/// Wide menu bar with explicit edit-history availability. Undo/Redo stay in
/// the table but are disabled (with the reason as their tooltip) while their
/// stack is empty; the pure menu table never silently ignores a click.
#[allow(clippy::too_many_arguments)]
pub fn show_with_plot_kind_history(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    screenshot: &Screenshot,
    appearance_open: &mut bool,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
    undo_label: Option<&str>,
    redo_label: Option<&str>,
) -> (Option<MenuAction>, bool) {
    let bindings = crate::interaction::Bindings::default_bindings();
    let mut context = MenuContext::new(mode_3d, kind, &bindings);
    context.animation_reason = animation_reason;
    context.undo_label = undo_label;
    context.redo_label = redo_label;
    show_with_context(ui, style, screenshot, appearance_open, context)
}

/// [`show_with_plot_kind_history`] with the active interaction bindings.
#[allow(clippy::too_many_arguments)]
pub fn show_with_plot_kind_history_bindings(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    screenshot: &Screenshot,
    appearance_open: &mut bool,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
    copy_formula_reason: Option<&'static str>,
    undo_label: Option<&str>,
    redo_label: Option<&str>,
    bindings: &crate::interaction::Bindings,
) -> (Option<MenuAction>, bool) {
    let mut context = MenuContext::new(mode_3d, kind, bindings);
    context.animation_reason = animation_reason;
    context.copy_formula_reason = copy_formula_reason;
    context.undo_label = undo_label;
    context.redo_label = redo_label;
    show_with_context(ui, style, screenshot, appearance_open, context)
}

/// Wide menu bar rendered from one [`MenuContext`]. The app passes the live
/// copy, export and edit-history availability here; the wrappers above supply
/// plain defaults for tests and legacy callers.
pub fn show_with_context(
    ui: &mut egui::Ui,
    style: &mut AppStyle,
    screenshot: &Screenshot,
    appearance_open: &mut bool,
    context: MenuContext<'_>,
) -> (Option<MenuAction>, bool) {
    let mut action = None;
    let mut style_changed = false;
    let mut appearance_button = None;
    let bindings = context.bindings;
    let mode_3d = context.mode_3d;
    let kind = context.kind;

    egui::MenuBar::new().ui(ui, |ui| {
        style_panel::restore_menu_button_padding(ui);
        for menu in MENUS {
            ui.menu_button(menu.title, |ui| {
                for item in menu.items {
                    if add_menu_item(ui, item, &context) {
                        action = Some(item.action);
                    }
                }
            });
        }

        // Ticket 59: the Settings menu held only Appearance…, so it is now a
        // direct gear toggle that anchors the same popover as View > Appearance….
        let gear = ui
            .button(APPEARANCE_BUTTON_LABEL)
            .on_hover_text("Appearance");
        if gear.clicked() {
            *appearance_open = !*appearance_open;
        }
        appearance_button = Some(gear);

        // The screenshot action lives at the right end of the bar and
        // dispatches the same ExportScreenshot action as File > Export. Wrap
        // within the remaining space rather than painting over the menu group.
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
            |ui| {
                if screenshot_button(ui, screenshot, bindings) {
                    action = Some(MenuAction::ExportScreenshot);
                }
                if screenshot_svg_button(ui, mode_3d, kind) {
                    action = Some(MenuAction::ExportScreenshotSvg);
                }
            },
        );
    });

    if let Some(button) = appearance_button {
        style_changed = appearance_popover(ui, style, &button, appearance_open);
    }

    (action, style_changed)
}

/// Draw the compact bar: logo, hamburger, repository link, and Screenshot.
/// Appearance controls live in the Controls sheet. Same action return contract
/// as [`show`].
pub fn show_compact(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    mode_3d: bool,
) -> (Option<MenuAction>, bool) {
    show_compact_with_context(
        ui,
        screenshot,
        MenuContext::new(
            mode_3d,
            PlotKind::VectorField,
            &crate::interaction::Bindings::default_bindings(),
        ),
    )
}

/// [`show_compact`] with the active interaction bindings.
pub fn show_compact_with_bindings(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    mode_3d: bool,
    bindings: &crate::interaction::Bindings,
) -> (Option<MenuAction>, bool) {
    show_compact_with_context(
        ui,
        screenshot,
        MenuContext::new(mode_3d, PlotKind::VectorField, bindings),
    )
}

/// Compact bar with the active plot kind (same SVG guard as [`show_with_plot_kind`]).
pub fn show_compact_with_plot_kind(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
) -> (Option<MenuAction>, bool) {
    let bindings = crate::interaction::Bindings::default_bindings();
    let mut context = MenuContext::new(mode_3d, kind, &bindings);
    context.animation_reason = animation_reason;
    show_compact_with_context(ui, screenshot, context)
}

/// [`show_compact_with_plot_kind`] with the active interaction bindings.
pub fn show_compact_with_plot_kind_bindings(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
    bindings: &crate::interaction::Bindings,
) -> (Option<MenuAction>, bool) {
    let mut context = MenuContext::new(mode_3d, kind, bindings);
    context.animation_reason = animation_reason;
    show_compact_with_context(ui, screenshot, context)
}

/// Compact bar with explicit edit-history availability (same disabled rule as
/// [`show_with_plot_kind_history`]).
#[allow(clippy::too_many_arguments)]
pub fn show_compact_with_plot_kind_history(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
    undo_label: Option<&str>,
    redo_label: Option<&str>,
) -> (Option<MenuAction>, bool) {
    let bindings = crate::interaction::Bindings::default_bindings();
    let mut context = MenuContext::new(mode_3d, kind, &bindings);
    context.animation_reason = animation_reason;
    context.undo_label = undo_label;
    context.redo_label = redo_label;
    show_compact_with_context(ui, screenshot, context)
}

/// [`show_compact_with_plot_kind_history`] with the active interaction bindings.
#[allow(clippy::too_many_arguments)]
pub fn show_compact_with_plot_kind_history_bindings(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    mode_3d: bool,
    kind: PlotKind,
    animation_reason: Option<&'static str>,
    copy_formula_reason: Option<&'static str>,
    undo_label: Option<&str>,
    redo_label: Option<&str>,
    bindings: &crate::interaction::Bindings,
) -> (Option<MenuAction>, bool) {
    let mut context = MenuContext::new(mode_3d, kind, bindings);
    context.animation_reason = animation_reason;
    context.copy_formula_reason = copy_formula_reason;
    context.undo_label = undo_label;
    context.redo_label = redo_label;
    show_compact_with_context(ui, screenshot, context)
}

/// Compact bar rendered from one [`MenuContext`].
pub fn show_compact_with_context(
    ui: &mut egui::Ui,
    screenshot: &Screenshot,
    context: MenuContext<'_>,
) -> (Option<MenuAction>, bool) {
    let mut action = None;
    let style_changed = false;
    let touch = crate::ui::layout::TOUCH_TARGET;
    let bindings = context.bindings;

    ui.spacing_mut().interact_size.y = touch;
    ui.horizontal_wrapped(|ui| {
        // Logo left of the hamburger (ticket 71).
        ui.add(crate::ui::branding::logo_image(ui.ctx(), 44.0));

        // The menu button needs the explicit compact hit target instead of the
        // row's height alone.
        let hamburger = egui::Button::new(HAMBURGER_LABEL).min_size(egui::vec2(touch, touch));
        let _hamburger = egui::menu::MenuButton::from_button(hamburger).ui(ui, |ui| {
            // One flat dropdown: nested submenus are awkward to hit with a
            // thumb, and every group title still labels its commands.
            for menu in MENUS {
                ui.label(egui::RichText::new(menu.title).strong());
                for item in menu.items {
                    if item.action == MenuAction::OpenAppearance {
                        continue;
                    }
                    if add_menu_item(ui, item, &context) {
                        action = Some(item.action);
                    }
                }
                ui.separator();
            }
        });
        // GitHub link button (ticket 71): inline SVG path rendered as a texture,
        // with the text as fallback.
        let github_texture = github_icon_texture(ui.ctx());
        let github = ui
            .add(egui::Button::image_and_text(&github_texture, "GitHub"))
            .on_hover_text("Open the repository on GitHub");
        if github.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(
                "https://github.com/ttgg1/vector-field-explorer",
            ));
        }

        if screenshot_button(ui, screenshot, bindings) {
            action = Some(MenuAction::ExportScreenshot);
        }
    });

    (action, style_changed)
}

/// The About dialog: the 128 px mark, name, build version, tagline, copyright,
/// licence and both project links. `open` is the visibility flag; the window's
/// × clears it. Ticket 68 replaced the text-only body with this identity card.
pub fn about_window(ctx: &egui::Context, open: &mut bool) {
    egui::Window::new(format!("About {}", menu::ABOUT_NAME))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    branding::logo_image(ui.ctx(), 128.0).alt_text("Vector Field Explorer logo"),
                );
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(menu::ABOUT_NAME).size(22.0).strong());
                    ui.label(format!("Version {}", menu::ABOUT_VERSION));
                    ui.add_space(4.0);
                    ui.label(menu::ABOUT_TAGLINE);
                });
            });
            ui.separator();
            ui.label(menu::ABOUT_COPYRIGHT);
            ui.label(format!("License: {}", menu::ABOUT_LICENSE));
            ui.add_space(4.0);
            ui.hyperlink_to(menu::ABOUT_URL, menu::ABOUT_URL);
            ui.hyperlink_to(menu::ABOUT_SITE_URL, menu::ABOUT_SITE_URL);
        });
}
