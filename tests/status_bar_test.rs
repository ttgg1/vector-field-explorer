//! Status bar coverage: the FPS meter, the compact stats formatter, the
//! width-driven mask contract that ticket 53 consumes, and the transient hint's
//! frame-time expiry.

use eframe::egui;
use vector_field_explorer::app::StatusBarState;
use vector_field_explorer::ui::layout::LayoutMode;
use vector_field_explorer::ui::status_bar::{
    COMPACT_STATS_SIZE, FpsMeter, RECEIPT_LIFETIME, ResetReceipt, StatsMask, advance_hint,
    advance_receipt, format_status, restart_hint, visible_stats,
};

use crate::support;

fn all_stats() -> StatsMask {
    StatsMask {
        sim_time: true,
        density: true,
        trails: true,
        particles: true,
    }
}

#[test]
fn fps_meter_seeds_from_the_first_valid_frame() {
    let mut meter = FpsMeter::default();
    assert_eq!(meter.fps(), 0.0);
    assert_eq!(meter.frame_ms(), 0.0);

    meter.update(1.0 / 60.0);
    assert!((meter.fps() - 60.0).abs() < 1e-3);
    assert!((meter.frame_ms() - 1000.0 / 60.0).abs() < 1e-2);
}

#[test]
fn fps_meter_smooths_later_samples() {
    let mut meter = FpsMeter::default();
    meter.update(1.0 / 60.0);
    meter.update(1.0 / 30.0);
    // 0.9 * 60 + 0.1 * 30
    assert!((meter.fps() - 57.0).abs() < 1e-3);
    assert!((meter.frame_ms() - 1000.0 / 57.0).abs() < 1e-2);
}

#[test]
fn fps_meter_takes_exactly_one_sample_per_update() {
    let mut meter = FpsMeter::default();
    meter.update(0.02); // 50 fps seed
    assert_eq!(meter.fps(), 50.0);

    // One 100 fps sample must move the EMA by exactly 10 points once:
    // 0.9 * 50 + 0.1 * 100 = 55. A second application in the same call would
    // land at 59.5, so this pins one sample per `update`.
    meter.update(0.01);
    assert!((meter.fps() - 55.0).abs() < 1e-3);
}

#[test]
fn fps_meter_ignores_zero_negative_and_non_finite_dt() {
    let mut fresh = FpsMeter::default();
    for dt in [0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        fresh.update(dt);
    }
    assert_eq!(fresh.fps(), 0.0, "no valid sample yet");

    let mut meter = FpsMeter::default();
    meter.update(1.0 / 60.0);
    let before = meter.fps();
    for dt in [0.0, -0.5, f32::NAN, f32::INFINITY] {
        meter.update(dt);
    }
    assert_eq!(meter.fps(), before, "invalid frames keep the last reading");
}

#[test]
fn format_status_prints_zero_counts_with_plurals() {
    let status = StatusBarState::default();
    let text = format_status(&status, all_stats());
    assert_eq!(
        text,
        "0 fps · 0.0 ms | 0 arrows · 0 streamlines · 0 particles · 0 trail segs | n²=0"
    );
}

#[test]
fn format_status_uses_singular_nouns_for_one() {
    let status = StatusBarState {
        arrow_count: 1,
        streamline_count: 1,
        particle_count: 1,
        trail_count: 1,
        ..StatusBarState::default()
    };
    let text = format_status(&status, all_stats());
    assert!(
        text.contains("| 1 arrow · 1 streamline · 1 particle · 1 trail seg |"),
        "singular counts read naturally: {text}"
    );
}

#[test]
fn format_status_compacts_thousands_and_millions() {
    let status = StatusBarState {
        arrow_count: 1_200,
        streamline_count: 12_400,
        particle_count: 1_200_000,
        trail_count: 999,
        ..StatusBarState::default()
    };
    let text = format_status(&status, all_stats());
    assert!(text.contains("1.2k arrows"), "1.2k arrows: {text}");
    assert!(text.contains("12.4k streamlines"), "12.4k streamlines: {text}");
    assert!(text.contains("1.2M particles"), "1.2M particles: {text}");
    assert!(text.contains("999 trail segs"), "small counts stay exact: {text}");
}

#[test]
fn format_status_labels_density_for_the_sampling_dimension() {
    let flat = StatusBarState {
        density: 32,
        is_3d: false,
        ..StatusBarState::default()
    };
    assert!(format_status(&flat, all_stats()).contains("n²=32"));

    let volume = StatusBarState {
        density: 24,
        is_3d: true,
        ..StatusBarState::default()
    };
    assert!(format_status(&volume, all_stats()).contains("n³=24"));
}

#[test]
fn format_status_shows_sim_time_only_when_some() {
    let status = StatusBarState {
        sim_time: Some(12.4),
        ..StatusBarState::default()
    };
    assert!(format_status(&status, all_stats()).contains("| t 12.4 s"));

    let hidden = format_status(&StatusBarState::default(), all_stats());
    assert!(!hidden.contains("| t "), "no clock, no time: {hidden}");

    let masked = StatusBarState {
        sim_time: Some(12.4),
        ..StatusBarState::default()
    };
    let mask = StatsMask {
        sim_time: false,
        ..all_stats()
    };
    assert!(!format_status(&masked, mask).contains("| t "));
}

#[test]
fn format_status_prefixes_fly_when_flying() {
    let status = StatusBarState {
        flying: true,
        ..StatusBarState::default()
    };
    let text = format_status(&status, all_stats());
    assert!(text.starts_with("fly | "), "flying readout: {text}");
}

#[test]
fn visible_stats_is_full_at_960_and_drops_in_priority_order() {
    assert_eq!(visible_stats(960.0), StatsMask::FULL);
    assert_eq!(visible_stats(1280.0), StatsMask::FULL);

    let below_960 = visible_stats(959.0);
    assert!(!below_960.sim_time, "simulation time drops first");
    assert!(below_960.density);
    assert!(below_960.trails);
    assert!(below_960.particles);

    assert!(visible_stats(700.0).density, "700 keeps density");
    let below_700 = visible_stats(699.0);
    assert!(!below_700.density);
    assert!(below_700.trails);
    assert!(below_700.particles);

    assert!(visible_stats(520.0).trails, "520 keeps trails");
    let below_520 = visible_stats(519.0);
    assert!(!below_520.trails);
    assert!(below_520.particles);

    assert!(visible_stats(360.0).particles, "360 keeps particles");
    let below_360 = visible_stats(359.0);
    assert!(!below_360.particles);
}

#[test]
fn visible_stats_is_a_strict_subset_and_never_hides_fps() {
    let full = StatsMask::FULL;
    let narrow = visible_stats(0.0);
    assert!(!narrow.sim_time && !narrow.density && !narrow.trails && !narrow.particles);

    let status = StatusBarState {
        fps: 60.0,
        frame_ms: 16.7,
        arrow_count: 12,
        streamline_count: 8,
        ..StatusBarState::default()
    };
    let text = format_status(&status, narrow);
    assert!(text.contains("60 fps"), "FPS is always present: {text}");
    assert!(text.contains("16.7 ms"), "frame time is always present: {text}");
    assert!(text.contains("12 arrows") && text.contains("8 streamlines"));
    assert!(!text.contains("particles"));
    assert!(!text.contains("trail segs"));
    assert!(!text.contains("n²"));
    assert!(!text.contains("| t "));

    for width in [960.0, 700.0, 520.0, 360.0, 0.0] {
        let mask = visible_stats(width);
        assert!(
            (!mask.sim_time || full.sim_time)
                && (!mask.density || full.density)
                && (!mask.trails || full.trails)
                && (!mask.particles || full.particles),
            "the mask at {width} is a subset of the full readout"
        );
    }
}

/// Ticket 53 consumes this exact mask for the phone layout: the compact bar is
/// whatever `visible_stats` yields at that width, never a second priority list.
#[test]
fn compact_widths_keep_fps_and_frame_time_through_the_same_mask() {
    let mask = visible_stats(360.0);
    assert!(mask.particles, "360 pt keeps particles");
    assert!(!mask.trails && !mask.density && !mask.sim_time);

    let status = StatusBarState {
        fps: 60.0,
        frame_ms: 16.7,
        arrow_count: 1_200,
        streamline_count: 240,
        particle_count: 800,
        trail_count: 1_200,
        density: 32,
        sim_time: Some(12.4),
        ..StatusBarState::default()
    };
    let text = format_status(&status, mask);
    assert!(text.contains("60 fps") && text.contains("16.7 ms"), "{text}");
    assert!(text.contains("1.2k arrows") && text.contains("240 streamlines"), "{text}");
    assert!(text.contains("800 particles"), "{text}");
    assert!(!text.contains("trail segs") && !text.contains("n²") && !text.contains("| t "), "{text}");
}

/// Ticket 53: the compact readout is stacked on two rows and pinned to
/// [`COMPACT_STATS_SIZE`]. Measured with the shipped faces, each row must fit
/// the 360 pt panel's inner budget (8 pt frame each side).
#[test]
fn compact_readout_lines_fit_a_360_point_panel_with_production_faces() {
    let ctx = support::context();
    let status = StatusBarState {
        fps: 60.0,
        frame_ms: 16.7,
        arrow_count: 1_200,
        streamline_count: 240,
        particle_count: 800,
        ..StatusBarState::default()
    };
    let text = format_status(&status, visible_stats(360.0));

    // Same documented split as the status bar: the separator follows " ms".
    let after_frame_ms = text.find(" ms").map(|ms| ms + " ms".len()).unwrap();
    let split = after_frame_ms + text[after_frame_ms..].find(" | ").unwrap();
    let timing = &text[..split];
    let composition = &text[split + " | ".len()..];

    let inner = 360.0 - 16.0;
    for (name, line, size) in [
        ("timing", timing, COMPACT_STATS_SIZE),
        ("composition", composition, COMPACT_STATS_SIZE),
        ("message", "ready", 13.0),
    ] {
        let width = measure_text(&ctx, line, size);
        assert!(
            width <= inner,
            "the compact {name} line is {width:.1} pt; the 360 pt panel allows {inner:.1}"
        );
    }
    let first_row = measure_text(&ctx, "ready", 13.0)
        + 8.0
        + measure_text(&ctx, timing, COMPACT_STATS_SIZE);
    assert!(
        first_row <= inner,
        "the compact message plus timing is {first_row:.1} pt; the panel allows {inner:.1}"
    );
}

fn measure_text(ctx: &egui::Context, text: &str, size: f32) -> f32 {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 200.0));
    let mut width = 0.0;
    let mut output = ctx.run_pass(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ctx| {
            let ui = egui::Ui::new(
                ctx.clone(),
                egui::Id::unique(("measure_status_text", text)),
                egui::UiBuilder::new().max_rect(screen),
            );
            width = ui
                .painter()
                .layout_no_wrap(
                    text.to_owned(),
                    egui::FontId::proportional(size),
                    egui::Color32::WHITE,
                )
                .size()
                .x;
        },
    );
    output.textures_delta.clear();
    width
}

#[test]
fn advance_hint_expires_after_the_frame_time_lifetime() {
    let mut hint = Some("particles are off".to_owned());
    advance_hint(&mut hint, 0.0);
    assert_eq!(hint.as_deref(), Some("particles are off"));

    advance_hint(&mut hint, 2.49);
    assert!(hint.is_some(), "still live just before the lifetime");

    advance_hint(&mut hint, 2.5);
    assert!(hint.is_none(), "expires at exactly 2.5 s of frame time");

    // Accumulating frame time the way the app does clears at the same point.
    let mut hint = Some("2D view".to_owned());
    let mut elapsed = 0.0;
    for _ in 0..149 {
        elapsed += 1.0 / 60.0;
        advance_hint(&mut hint, elapsed);
    }
    assert!(hint.is_some());
    for _ in 0..2 {
        elapsed += 1.0 / 60.0;
        advance_hint(&mut hint, elapsed);
    }
    assert!(hint.is_none());
}

#[test]
fn restart_hint_gives_a_repeated_no_op_a_fresh_lifetime() {
    // The bug: a second S two seconds later re-set the same hint text, so the
    // status bar saw no text change and the old countdown expired it shortly
    // after. `restart_hint` resets the accumulated frame time with the event.
    let mut hint = None;
    let mut elapsed = 0.0_f32;

    restart_hint(&mut hint, &mut elapsed, "Streamlines are off");
    advance_hint(&mut hint, elapsed);
    assert!(hint.is_some());

    elapsed = 2.0;
    advance_hint(&mut hint, elapsed);
    assert!(hint.is_some(), "the first hint is still live after 2 s");

    restart_hint(&mut hint, &mut elapsed, "Streamlines are off");
    assert_eq!(elapsed, 0.0, "the repeated event restarts the countdown");
    advance_hint(&mut hint, 2.49);
    assert!(hint.is_some(), "and the same text stays live for another 2.49 s");
    advance_hint(&mut hint, 2.5);
    assert!(hint.is_none(), "then expires on the fresh 2.5 s lifetime");
}

#[test]
fn advance_hint_ignores_invalid_elapsed_and_none() {
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        let mut hint = Some("live".to_owned());
        advance_hint(&mut hint, bad);
        assert_eq!(hint.as_deref(), Some("live"), "invalid {bad} is ignored");
    }

    let mut none: Option<String> = None;
    advance_hint(&mut none, 10.0);
    assert_eq!(none, None);
}

#[test]
fn advance_receipt_expires_after_its_lifetime() {
    let receipt = ResetReceipt {
        summary: "Reset done".to_owned(),
        undo_label: Some("reset all controls".to_owned()),
        undo_token: Some(1),
    };
    let mut live = Some(receipt);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        advance_receipt(&mut live, bad);
        assert!(live.is_some(), "invalid {bad} is ignored");
    }
    advance_receipt(&mut live, RECEIPT_LIFETIME - 0.1);
    assert!(live.is_some(), "receipt stays live before its lifetime");
    advance_receipt(&mut live, RECEIPT_LIFETIME);
    assert_eq!(live, None, "receipt expires at its lifetime");

    let mut none: Option<ResetReceipt> = None;
    advance_receipt(&mut none, 10.0);
    assert_eq!(none, None);
}

/// Headless status bar surface: accesskit publishes the label texts, so the
/// left slot can be asserted without hard-coded geometry.
struct Harness {
    ctx: egui::Context,
    status: StatusBarState,
    mode: LayoutMode,
    width: f32,
    last_undo_clicked: bool,
}

impl Harness {
    fn new(status: StatusBarState) -> Self {
        Self::with_mode(status, LayoutMode::Wide, 960.0)
    }

    fn with_mode(status: StatusBarState, mode: LayoutMode, width: f32) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            ctx,
            status,
            mode,
            width,
            last_undo_clicked: false,
        }
    }

    fn frame(&mut self) -> egui::FullOutput {
        self.frame_with_events(Vec::new())
    }

    fn frame_with_events(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(self.width, 600.0),
            )),
            events,
            ..Default::default()
        };
        let status = &self.status;
        let mode = self.mode;
        let mut undo_clicked = false;
        let mut output = self.ctx.run_ui(input, |ui| {
            egui::Panel::bottom("status_bar").show(ui, |ui| {
                undo_clicked = vector_field_explorer::ui::status_bar::show(ui, status, mode);
            });
        });
        self.last_undo_clicked = undo_clicked;
        output.textures_delta.clear();
        output
    }

    fn labels(&mut self) -> Vec<String> {
        // The first frame publishes nodes; the second settles label updates.
        self.frame();
        let output = self.frame();
        nodes(&output)
            .into_iter()
            .filter_map(|node| node.label)
            .collect()
    }
}

fn nodes(output: &egui::FullOutput) -> Vec<LabelNode> {
    let Some(update) = output.platform_output.accesskit_update.as_ref() else {
        return Vec::new();
    };
    update
        .nodes
        .iter()
        .filter_map(|(_, node)| {
            let label = node.label().or(node.value()).map(str::to_owned)?;
            let bounds = node.bounds()?;
            Some(LabelNode {
                role: node.role(),
                label: Some(label),
                rect: egui::Rect::from_min_max(
                    egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                    egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
                ),
            })
        })
        .collect()
}

struct LabelNode {
    role: egui::Role,
    label: Option<String>,
    rect: egui::Rect,
}

fn receipt(summary: &str, undo_token: Option<u64>) -> ResetReceipt {
    ResetReceipt {
        summary: summary.to_owned(),
        undo_label: undo_token.map(|_| "reset all controls".to_owned()),
        undo_token,
    }
}

#[test]
fn status_bar_receipt_renders_parse_priority_compact_and_undo_signal() {
    // Parse error wins over a reset receipt and hides its Undo affordance.
    let mut error = Harness::new(StatusBarState {
        parse_message: "bad formula".to_owned(),
        receipt: Some(receipt("Display controls reset receipt", Some(7))),
        ..StatusBarState::default()
    });
    let labels = error.labels();
    assert!(labels.iter().any(|label| label.contains("bad formula")));
    assert!(
        !labels
            .iter()
            .any(|label| label.contains("Display controls reset receipt")),
        "a parse error suppresses the receipt: {labels:?}"
    );
    assert!(
        !labels.iter().any(|label| label == "Undo"),
        "a parse error hides the receipt Undo button: {labels:?}"
    );

    // Compact mode gives the receipt its own row above the readout and keeps
    // Undo inside the 360 pt panel.
    let summary = "Display controls reset: density, colour/range, domain, arrows.";
    let mut compact = Harness::with_mode(
        StatusBarState {
            fps: 60.0,
            frame_ms: 16.7,
            arrow_count: 12,
            receipt: Some(receipt(summary, Some(7))),
            ..StatusBarState::default()
        },
        LayoutMode::Compact,
        360.0,
    );
    compact.frame();
    let out = compact.frame();
    let compact_nodes = nodes(&out);
    let receipt_node = compact_nodes
        .iter()
        .find(|node| node.label.as_deref() == Some(summary))
        .expect("compact renders the receipt summary");
    let undo_node = compact_nodes
        .iter()
        .find(|node| node.label.as_deref() == Some("Undo") && node.role == egui::Role::Button)
        .expect("compact renders the receipt Undo button");
    let stats = compact_nodes
        .iter()
        .find(|node| {
            node.label
                .as_deref()
                .is_some_and(|label| label.contains("fps"))
        })
        .expect("compact keeps the timing readout below the receipt");
    assert!(receipt_node.rect.left() >= 0.0 && receipt_node.rect.right() <= 360.0);
    assert!(undo_node.rect.left() >= 0.0 && undo_node.rect.right() <= 360.0);
    assert!(
        receipt_node.rect.bottom() <= stats.rect.top() + 1.0,
        "the compact receipt occupies its own row above the readout"
    );

    // Headless click on the wide receipt Undo returns the interaction signal.
    let mut wide = Harness::new(StatusBarState {
        receipt: Some(receipt("Display controls reset receipt", Some(7))),
        ..StatusBarState::default()
    });
    wide.frame();
    let out = wide.frame();
    let undo = nodes(&out)
        .into_iter()
        .find(|node| node.label.as_deref() == Some("Undo") && node.role == egui::Role::Button)
        .expect("wide receipt renders Undo")
        .rect;
    let _ = wide.frame_with_events(vec![
        egui::Event::PointerMoved(undo.center()),
        egui::Event::PointerButton {
            pos: undo.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    let _ = wide.frame_with_events(vec![egui::Event::PointerButton {
        pos: undo.center(),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(
        wide.last_undo_clicked,
        "status_bar::show returns true when Undo is clicked"
    );
}

#[test]
fn status_bar_uses_the_window_width_for_the_full_mask() {
    // The harness window is exactly the 960 pt minimum; `visible_stats(960)`
    // is the full mask, so every optional readout must be on screen. Feeding
    // the panel's inner width (~944) instead would drop simulation time here.
    let mut harness = Harness::new(StatusBarState {
        sim_time: Some(1.0),
        density: 32,
        particle_count: 5,
        trail_count: 2,
        ..StatusBarState::default()
    });
    let labels = harness.labels();
    let stats = labels
        .iter()
        .find(|label| label.contains("fps"))
        .unwrap_or_else(|| panic!("the stats readout is missing: {labels:?}"));
    assert!(stats.contains("5 particles"), "particles stay: {stats}");
    assert!(stats.contains("2 trail segs"), "trails stay: {stats}");
    assert!(stats.contains("n²=32"), "density stays: {stats}");
    assert!(stats.contains("t 1.0 s"), "sim time stays at 960 pt: {stats}");
}

#[test]
fn status_bar_renders_hint_until_the_parse_error_wins() {
    let mut hint = Harness::new(StatusBarState {
        hint: Some("particles are off".to_owned()),
        ..StatusBarState::default()
    });
    let labels = hint.labels();
    assert!(
        labels.iter().any(|label| label.contains("particles are off")),
        "the live hint takes the ready slot: {labels:?}"
    );
    assert!(
        labels.iter().any(|label| label.contains("fps")),
        "the stats readout is always present: {labels:?}"
    );

    let mut error = Harness::new(StatusBarState {
        parse_message: "bad formula".to_owned(),
        hint: Some("particles are off".to_owned()),
        ..StatusBarState::default()
    });
    let labels = error.labels();
    assert!(
        labels.iter().any(|label| label.contains("bad formula")),
        "the parse error wins: {labels:?}"
    );
    assert!(
        !labels.iter().any(|label| label.contains("particles are off")),
        "the hint is suppressed by a parse error: {labels:?}"
    );
}
