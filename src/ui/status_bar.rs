//! Bottom status bar: the formula parse state (or a transient hint) on the
//! left, and a compact live readout of frame timing and scene composition on
//! the right.
//!
//! Counts are snapshot-derived, never maintained separately: arrows, particles
//! and trail segments come from the built scene, while streamlines stay the
//! app's field-geometry segment count (the scene's line collection also holds
//! the decorative backdrop). Width decides how much of the readout is worth
//! drawing through [`visible_stats`]; the pure [`format_status`] and
//! [`StatsMask`] seam is stable for ticket 53's compact layout.

use eframe::egui;

use crate::app::StatusBarState;
use crate::ui::layout::LayoutMode;

/// How long a transient hint stays live, in seconds of frame time.
pub const HINT_LIFETIME: f32 = 2.5;

/// How long a post-reset receipt stays live, in seconds of frame time.
pub const RECEIPT_LIFETIME: f32 = 6.0;

/// Button label on an undoable reset receipt.
const RECEIPT_UNDO_LABEL: &str = "Undo";

/// A concise post-action scope receipt for a reset, rendered in the status
/// bar's left slot with an Undo affordance while its history entry is current.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetReceipt {
    /// Concise summary of what the reset changed and preserved.
    pub summary: String,
    /// The history label shown as the Undo hover hint, when undoable.
    pub undo_label: Option<String>,
    /// Stable history-entry id `Undo` targets. `None` when the reset changed
    /// no document entry (runtime/CAS-only or non-undoable simulation).
    pub undo_token: Option<u64>,
}

/// One frame's status-bar interaction result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatusBarResponse {
    /// Whether the receipt's Undo button was clicked this frame.
    pub undo_clicked: bool,
    /// Screen rect of the painted receipt Undo button, when one was shown.
    pub undo_rect: Option<egui::Rect>,
}

/// Parse-error colour, matching the old status bar's red.
const PARSE_ERROR_COLOR: egui::Color32 = egui::Color32::from_rgb(230, 70, 70);

/// Largest font size the compact readout uses, points.
///
/// Ticket 53: the mask ticket 51 pins keeps particle counts at 360 pt, but the
/// full readable string at the 13 pt body size is ~355 pt wide and does not fit
/// a 360 pt panel beside the message. Compact stacks the message and readout and
/// pins the readout to this size; the mask itself is unchanged.
pub const COMPACT_STATS_SIZE: f32 = 12.0;

/// Which optional readouts fit at a given width. FPS, frame time, arrow count
/// and streamline count are never masked.
///
/// This is the public contract ticket 53's compact status bar consumes:
/// [`visible_stats`] returns a strict subset of the full mask as width shrinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsMask {
    pub sim_time: bool,
    pub density: bool,
    pub trails: bool,
    pub particles: bool,
}

impl StatsMask {
    /// Every optional readout.
    pub const FULL: StatsMask = StatsMask {
        sim_time: true,
        density: true,
        trails: true,
        particles: true,
    };
}

/// The readouts that fit in `width` points. Priority (drops first to last):
/// simulation time → density → trail segments → particle count. The first four
/// readouts (FPS, frame ms, arrows, streamlines) are always present.
pub fn visible_stats(width: f32) -> StatsMask {
    StatsMask {
        sim_time: width >= 960.0,
        density: width >= 700.0,
        trails: width >= 520.0,
        particles: width >= 360.0,
    }
}

/// Smoothed frame-rate meter fed from egui's stable frame time.
///
/// The first valid sample seeds the average with `1/dt`; later samples use a
/// 90/10 exponential moving average so the readout does not flicker. Non-finite
/// and non-positive frame times are ignored, leaving the last good value.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FpsMeter {
    ema: f32,
}

impl FpsMeter {
    /// Current smoothed frames per second; zero until the first valid sample.
    pub fn fps(&self) -> f32 {
        self.ema
    }

    /// Current smoothed frame time in milliseconds; zero until the first valid
    /// sample.
    pub fn frame_ms(&self) -> f32 {
        if self.ema > 0.0 {
            1000.0 / self.ema
        } else {
            0.0
        }
    }

    /// Consume one frame's stable delta time, seconds.
    pub fn update(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let sample = 1.0 / dt;
        if self.ema <= 0.0 {
            self.ema = sample;
        } else {
            self.ema = 0.9 * self.ema + 0.1 * sample;
        }
    }
}

/// Advance a transient hint by `elapsed` seconds of frame time since the hint
/// was set, clearing it once [`HINT_LIFETIME`] has passed.
///
/// Pure: the caller owns the accumulated frame time, because an
/// `Option<String>` has nowhere to store a countdown and no wall clock may
/// enter the status bar. A non-finite or negative elapsed time is ignored.
///
/// Caller contract: set [`StatusBarState::hint`] only on the triggering event,
/// never every frame. The app restarts the accumulated lifetime when the hint
/// text changes, so re-setting the same text each frame would make the message
/// flicker (live 2.5 s, gone, live again) instead of staying put.
pub fn advance_hint(hint: &mut Option<String>, elapsed: f32) {
    if hint.is_none() || !elapsed.is_finite() || elapsed < 0.0 {
        return;
    }
    if elapsed >= HINT_LIFETIME {
        *hint = None;
    }
}

/// Integration-test seam for the 2.5 s hint restart; production also calls it from `ClickActionPlan::Ignore`.
#[doc(hidden)]
pub fn restart_hint(hint: &mut Option<String>, elapsed: &mut f32, text: &str) {
    *hint = Some(text.to_owned());
    *elapsed = 0.0;
}

/// Advance a post-reset receipt by `elapsed` seconds of frame time, clearing it
/// once [`RECEIPT_LIFETIME`] has passed. Pure, like [`advance_hint`].
pub fn advance_receipt(receipt: &mut Option<ResetReceipt>, elapsed: f32) {
    if receipt.is_none() || !elapsed.is_finite() || elapsed < 0.0 {
        return;
    }
    if elapsed >= RECEIPT_LIFETIME {
        *receipt = None;
    }
}

/// Compact SI-style count: `999`, `1.2k`, `12.4k`, `1.2M`.
pub fn compact_count(count: usize) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}k", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

/// `count` with the right singular/plural noun, using [`compact_count`].
fn count_label(count: usize, singular: &str, plural: &str) -> String {
    let noun = if count == 1 { singular } else { plural };
    format!("{} {noun}", compact_count(count))
}

/// Format the right-hand stats readout for `mask`.
///
/// The full form is
/// `60 fps · 16.7 ms | 1.2k arrows · 240 streamlines · 800 particles · 1.2k
/// trail segs | n³=32 | t 12.4 s`, with `n²` in the 2D view, `t` omitted when
/// the clock is not visible, and a `fly | ` prefix while the fly camera is
/// active.
pub fn format_status(status: &StatusBarState, mask: StatsMask) -> String {
    let mut out = String::new();
    if status.flying {
        out.push_str("fly | ");
    }
    out.push_str(&format!(
        "{:.0} fps · {:.1} ms",
        status.fps, status.frame_ms
    ));
    out.push_str(" | ");
    out.push_str(&count_label(status.arrow_count, "arrow", "arrows"));
    out.push_str(" · ");
    out.push_str(&count_label(
        status.streamline_count,
        "streamline",
        "streamlines",
    ));
    if mask.particles {
        out.push_str(" · ");
        out.push_str(&count_label(status.particle_count, "particle", "particles"));
    }
    if mask.trails {
        out.push_str(" · ");
        out.push_str(&count_label(status.trail_count, "trail seg", "trail segs"));
    }
    if mask.density {
        let exponent = if status.is_3d { "³" } else { "²" };
        out.push_str(&format!(" | n{exponent}={}", status.density));
    }
    if mask.sim_time
        && let Some(time) = status.sim_time
    {
        out.push_str(&format!(" | t {time:.1} s"));
    }
    out
}

/// Paints the receipt across the available row with Undo pinned to the right,
/// so truncation never pushes the interactive button outside the panel clip.
/// Returns the Undo button rect when one was painted.
fn receipt_message(
    ui: &mut egui::Ui,
    receipt: &ResetReceipt,
    undo_clicked: &mut bool,
) -> Option<egui::Rect> {
    let mut undo_rect = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if receipt.undo_token.is_some() {
            let button = ui.button(RECEIPT_UNDO_LABEL);
            undo_rect = Some(button.rect);
            let clicked = match receipt.undo_label.as_deref() {
                Some(label) => button.on_hover_text(format!("Undo {label}")).clicked(),
                None => button.clicked(),
            };
            if clicked {
                *undo_clicked = true;
            }
        }
        ui.add(egui::Label::new(egui::RichText::new(&receipt.summary).weak()).truncate())
            .on_hover_text(receipt.summary.as_str());
    });
    undo_rect
}

/// The left slot: the parse error wins, otherwise a live transient hint, else
/// "ready". Reset receipts are handled by [`show`] so their Undo button gets
/// the full row width.
fn status_message(ui: &mut egui::Ui, status: &StatusBarState) {
    if !status.parse_message.is_empty() {
        ui.colored_label(PARSE_ERROR_COLOR, status.parse_message.as_str());
    } else if let Some(hint) = status.hint.as_deref() {
        ui.weak(hint);
    } else if let Some(animation) = status.animation_status.as_deref() {
        ui.weak(animation);
    } else {
        ui.weak("ready");
    }
}

/// Split a formatted readout into the timing line (`fps · frame ms`, with the
/// optional `fly | ` prefix) and the composition line (counts, density, time).
///
/// The separator is the `|` that follows the frame-time field, so a `fly | `
/// prefix stays with the timing line. A string without that shape (an empty
/// readout, or future formats) is returned whole as the timing line.
fn status_lines(text: &str) -> (&str, &str) {
    if let Some(after_frame_ms) = text.find(" ms").map(|ms| ms + " ms".len())
        && let Some(offset) = text[after_frame_ms..].find(" | ")
    {
        let split = after_frame_ms + offset;
        return (&text[..split], &text[split + " | ".len()..]);
    }
    (text, "")
}

/// Draw the status bar: the parse error wins on the left, then a reset
/// receipt, then a live transient hint or "ready"; the right side is the stats
/// readout reduced to what fits the current width. Returns whether the receipt's
/// Undo affordance was clicked and the painted Undo rect for click tracking.
///
/// `mode` is the frame's layout mode, passed in by the app; the readout mask
/// still comes from the window width exactly as ticket 51 pinned it.
pub fn show_with_response(
    ui: &mut egui::Ui,
    status: &StatusBarState,
    mode: LayoutMode,
) -> StatusBarResponse {
    // The mask is a window contract (ticket 53 pins the thresholds), so feed it
    // the full egui content width rather than this panel's inner budget: the
    // bottom panel's own margins make `available_width()` ~16 pt narrower and
    // would drop the 960 pt "all readouts" case at a 960 pt window.
    let width = ui.ctx().content_rect().width();
    let mask = visible_stats(width);
    let text = format_status(status, mask);
    let mut response = StatusBarResponse::default();
    let receipt = status
        .parse_message
        .is_empty()
        .then_some(status.receipt.as_ref())
        .flatten();

    if mode == LayoutMode::Compact {
        // Phone/compact: the message and the full masked readout do not fit on
        // one row at 360-390 pt, so stack the timing row above the composition
        // row. The mask is ticket 51's, not a compact re-derivation; only the
        // layout and type size adapt. A receipt gets its own row so its Undo
        // button stays reachable above the readout.
        let (timing, composition) = status_lines(&text);
        ui.vertical(|ui| {
            if let Some(receipt) = receipt {
                response.undo_rect = ui
                    .horizontal(|ui| receipt_message(ui, receipt, &mut response.undo_clicked))
                    .inner;
                ui.horizontal(|ui| {
                    ui.weak(egui::RichText::new(timing).size(COMPACT_STATS_SIZE));
                    if !composition.is_empty() {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(composition).size(COMPACT_STATS_SIZE),
                            )
                            .truncate(),
                        );
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    status_message(ui, status);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak(egui::RichText::new(timing).size(COMPACT_STATS_SIZE));
                    });
                });
                if !composition.is_empty() {
                    ui.add(
                        egui::Label::new(egui::RichText::new(composition).size(COMPACT_STATS_SIZE))
                            .truncate(),
                    );
                }
            }
        });
    } else {
        ui.horizontal(|ui| {
            if let Some(receipt) = receipt {
                response.undo_rect = receipt_message(ui, receipt, &mut response.undo_clicked);
            } else {
                status_message(ui, status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(text);
                });
            }
        });
    }
    response
}

/// Draw the status bar and report only whether the receipt Undo was clicked.
pub fn show(ui: &mut egui::Ui, status: &StatusBarState, mode: LayoutMode) -> bool {
    show_with_response(ui, status, mode).undo_clicked
}
