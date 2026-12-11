//! Issue #273: the in-context Help / Glossary beside `Interpret a prompt`.
//!
//! The glossary is a stable vocabulary table rendered inside the session-only
//! prompt section. These tests drive the real pointer and keyboard paths, keep
//! the typed prompt and parsed model across opening and closing, and check every
//! advertised example against the shipped `prompt_model::parse_prompt` grammar.

use eframe::egui;

use vector_field_explorer::VfApp;
use vector_field_explorer::prompt_model;
use vector_field_explorer::ui::prompt_help::{self, ExampleKind};
use vector_field_explorer::ui::prompt_model::{self as prompt_model_ui, PromptModelState};

use crate::support;

const DIPOLE: &str = "two equal and opposite charges separated by d along x";
const WIDE: f32 = 980.0;
const COMPACT: f32 = 280.0;
/// The accessibility label egui gives the title-bar X of a floating window.
const WINDOW_CLOSE_LABEL: &str = "Close window";

fn parsed_state() -> PromptModelState {
    let mut state = PromptModelState {
        input: DIPOLE.into(),
        ..PromptModelState::default()
    };
    state.parse();
    state
}

fn frame_at(
    ctx: &egui::Context,
    state: &mut PromptModelState,
    size: egui::Vec2,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        },
        |ui| {
            let _ = prompt_model_ui::show(ui, state);
        },
    );
    output.textures_delta.clear();
    output
}

fn frame(
    ctx: &egui::Context,
    state: &mut PromptModelState,
    width: f32,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    frame_at(ctx, state, egui::vec2(width, 6000.0), events)
}

fn idle_at(
    ctx: &egui::Context,
    state: &mut PromptModelState,
    size: egui::Vec2,
) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = frame_at(ctx, state, size, Vec::new());
    }
    frame_at(ctx, state, size, Vec::new())
}

fn window_id() -> egui::Id {
    egui::Id::unique(prompt_help::TITLE)
}

fn window_rect(ctx: &egui::Context) -> Option<egui::Rect> {
    ctx.memory(|memory| memory.area_rect(window_id()))
}

fn idle(ctx: &egui::Context, state: &mut PromptModelState, width: f32) -> egui::FullOutput {
    for _ in 0..3 {
        let _ = frame(ctx, state, width, Vec::new());
    }
    frame(ctx, state, width, Vec::new())
}

fn click(
    ctx: &egui::Context,
    state: &mut PromptModelState,
    width: f32,
    pos: egui::Pos2,
) -> egui::FullOutput {
    let _ = frame(
        ctx,
        state,
        width,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    frame(
        ctx,
        state,
        width,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )
}

fn key_event(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn button_node(
    output: &egui::FullOutput,
    label: &str,
) -> Option<(egui::accesskit::NodeId, egui::Rect)> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    update.nodes.iter().find_map(|(id, node)| {
        if node.role() != egui::Role::Button || node.label() != Some(label) {
            return None;
        }
        let bounds = node.bounds()?;
        let rect = egui::Rect::from_min_max(
            egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
            egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
        );
        Some((*id, rect))
    })
}

fn button_rect(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    button_node(output, label).map(|(_, rect)| rect)
}

fn texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
                Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
            }
            _ => None,
        })
        .collect()
}

fn visible_texts(output: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
                let rect = text.visual_bounding_rect();
                clipped
                    .clip_rect
                    .intersects(rect)
                    .then(|| (text.galley.text().to_owned(), rect))
            }
            _ => None,
        })
        .collect()
}

fn painted(output: &egui::FullOutput, needle: &str) -> bool {
    texts(output).iter().any(|(text, _)| text.contains(needle))
}

fn visible(output: &egui::FullOutput, needle: &str) -> bool {
    visible_texts(output)
        .iter()
        .any(|(text, _)| text.contains(needle))
}

fn paint_count(output: &egui::FullOutput, needle: &str) -> usize {
    texts(output)
        .iter()
        .filter(|(text, _)| text.contains(needle))
        .count()
}

fn text_rect(output: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
    texts(output)
        .into_iter()
        .find_map(|(text, rect)| text.contains(needle).then_some(rect))
}

fn text_input_rect(output: &egui::FullOutput, value: &str) -> Option<egui::Rect> {
    let update = output.platform_output.accesskit_update.as_ref()?;
    update.nodes.iter().find_map(|(_, node)| {
        (node.role() == egui::Role::TextInput && node.value() == Some(value)).then(|| {
            let bounds = node.bounds()?;
            Some(egui::Rect::from_min_max(
                egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
            ))
        })?
    })
}

fn glossary_strings() -> Vec<String> {
    let mut strings = vec![
        prompt_help::TITLE.to_owned(),
        prompt_help::CLOSE_LABEL.to_owned(),
    ];
    for section in prompt_help::GLOSSARY_SECTIONS {
        strings.push(section.title.to_owned());
        strings.push(section.intro.to_owned());
        for entry in section.entries {
            strings.push(entry.term.to_owned());
            strings.push(entry.detail.to_owned());
        }
    }
    for example in prompt_help::ACCEPTED_EXAMPLES {
        strings.push(example.prompt.to_owned());
        strings.push(example.meaning.to_owned());
    }
    for example in prompt_help::REJECTED_EXAMPLES {
        strings.push(example.prompt.to_owned());
        strings.push(example.reason.to_owned());
    }
    strings
}

fn drag(
    ctx: &egui::Context,
    state: &mut PromptModelState,
    width: f32,
    from: egui::Pos2,
    to: egui::Pos2,
) {
    let _ = frame(
        ctx,
        state,
        width,
        vec![
            egui::Event::PointerMoved(from),
            egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    let _ = frame(ctx, state, width, vec![egui::Event::PointerMoved(to)]);
    let _ = frame(
        ctx,
        state,
        width,
        vec![egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    );
}

#[test]
fn glossary_data_is_complete_and_names_the_shipped_grammar_topics() {
    assert!(!prompt_help::GLOSSARY_SECTIONS.is_empty());
    let mut corpus = String::new();
    for section in prompt_help::GLOSSARY_SECTIONS {
        assert!(!section.title.trim().is_empty());
        assert!(!section.intro.trim().is_empty());
        assert!(
            !section.entries.is_empty(),
            "{} has no terms",
            section.title
        );
        corpus.push_str(section.title);
        corpus.push(' ');
        corpus.push_str(section.intro);
        corpus.push(' ');
        for entry in section.entries {
            assert!(!entry.term.trim().is_empty(), "a term has no label");
            assert!(
                !entry.detail.trim().is_empty(),
                "`{}` has no content",
                entry.term
            );
            corpus.push_str(entry.term);
            corpus.push(' ');
            corpus.push_str(entry.detail);
            corpus.push(' ');
        }
    }
    for example in prompt_help::ACCEPTED_EXAMPLES {
        assert!(!example.prompt.trim().is_empty());
        assert!(!example.meaning.trim().is_empty());
        corpus.push_str(example.prompt);
        corpus.push(' ');
        corpus.push_str(example.meaning);
        corpus.push(' ');
    }
    for example in prompt_help::REJECTED_EXAMPLES {
        assert!(!example.prompt.trim().is_empty());
        assert!(!example.reason.trim().is_empty());
        corpus.push_str(example.prompt);
        corpus.push(' ');
        corpus.push_str(example.reason);
        corpus.push(' ');
    }
    let corpus = corpus.to_lowercase();
    for required in [
        "point charge",
        "dipole",
        "origin",
        "sign",
        "positive end",
        "axis",
        "separation",
        "cartesian",
        "normalized",
        "ideal",
        "softened",
        "question",
        "unsupported",
        "formula",
        "apply",
        "cancel",
        "units",
    ] {
        assert!(
            corpus.contains(required),
            "the glossary must explain `{required}`"
        );
    }
}

#[test]
fn every_accepted_example_parses_through_the_shipped_grammar() {
    let mut point = false;
    let mut dipole = false;
    for example in prompt_help::ACCEPTED_EXAMPLES {
        let model = prompt_model::parse_prompt(example.prompt)
            .unwrap_or_else(|error| panic!("`{}` must parse, got {error:?}", example.prompt));
        assert!(
            model.limitations.is_empty(),
            "`{}` is advertised as accepted but carries {:?}",
            example.prompt,
            model.limitations
        );
        match example.kind {
            ExampleKind::PointCharge => {
                point = true;
                assert_eq!(
                    model.sources.len(),
                    1,
                    "`{}` should be one point charge",
                    example.prompt
                );
                assert!(
                    model.dipole.is_none(),
                    "`{}` is not a dipole",
                    example.prompt
                );
            }
            ExampleKind::Dipole => {
                dipole = true;
                assert_eq!(
                    model.sources.len(),
                    2,
                    "`{}` should be two charges",
                    example.prompt
                );
                assert!(
                    model.dipole.is_some(),
                    "`{}` should carry dipole geometry",
                    example.prompt
                );
            }
        }
        assert!(
            model.can_apply() || !model.ambiguities.is_empty(),
            "`{}` is either ready to apply or asks a concrete question",
            example.prompt
        );
    }
    assert!(point, "the glossary advertises a point-charge example");
    assert!(dipole, "the glossary advertises a dipole example");
}

#[test]
fn every_rejected_example_fails_for_the_stated_reason() {
    for example in prompt_help::REJECTED_EXAMPLES {
        let model = prompt_model::parse_prompt(example.prompt).unwrap_or_else(|error| {
            panic!(
                "unsupported prompts are parsed into a stated limitation, got {error:?} for `{}`",
                example.prompt
            )
        });
        assert!(
            model.sources.is_empty(),
            "`{}` must not become a guessed source",
            example.prompt
        );
        assert!(
            !model.limitations.is_empty(),
            "`{}` must state why it is unsupported",
            example.prompt
        );
        assert!(
            model.limitations.join(" ").contains(example.reason),
            "`{}` should fail for `{}`, got {:?}",
            example.prompt,
            example.reason,
            model.limitations
        );
        assert!(!model.can_apply(), "`{}` cannot apply", example.prompt);
        assert!(
            model.formula_path().to_lowercase().contains("formula"),
            "`{}` points at the formula path",
            example.prompt
        );
    }
}

#[test]
fn unsupported_distribution_terms_only_appear_as_rejected_examples() {
    for term in prompt_help::UNSUPPORTED_DISTRIBUTION_TERMS {
        assert!(
            prompt_help::REJECTED_EXAMPLES
                .iter()
                .any(|example| example.prompt.contains(term)),
            "`{term}` needs a rejected example"
        );
        assert!(
            !prompt_help::ACCEPTED_EXAMPLES
                .iter()
                .any(|example| example.prompt.contains(term)),
            "`{term}` must not be advertised as accepted"
        );
    }
}

#[test]
fn help_opens_and_closes_by_pointer_while_preserving_the_prompt_and_model() {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut state = parsed_state();
    state.error = Some("kept error".into());
    state.message = Some("kept message".into());
    let before = state.clone();

    let output = idle(&ctx, &mut state, WIDE);
    let toggle =
        button_rect(&output, prompt_help::TOGGLE_LABEL).expect("the Help / Glossary control");
    let _ = click(&ctx, &mut state, WIDE, toggle.center());
    let output = idle(&ctx, &mut state, WIDE);

    assert!(state.help_open, "the pointer opens the glossary");
    let window = window_rect(&ctx).expect("the open glossary floats in its own window");
    assert!(
        painted(&output, prompt_help::TITLE),
        "the open glossary paints its window title"
    );
    assert!(
        painted(&output, prompt_help::CLOSE_LABEL),
        "the open glossary paints a Close control"
    );
    assert_eq!(
        paint_count(&output, prompt_help::TITLE),
        1,
        "the glossary is a single floating window, not an inline copy"
    );
    let title = text_rect(&output, prompt_help::TITLE).expect("the window title");
    assert!(
        window.contains_rect(title),
        "the title belongs to the floating window: {title:?} in {window:?}"
    );
    assert!(
        !window.contains_rect(toggle),
        "the window floats away from the inline toggle"
    );
    let body = text_rect(&output, "Accepted prompts").expect("the glossary body");
    assert!(
        window.contains_rect(body),
        "the glossary body renders inside the floating window, not inline: {body:?} in {window:?}"
    );
    assert_eq!(state.input, before.input, "opening keeps the typed prompt");
    assert_eq!(state.model, before.model, "opening keeps the parsed model");
    assert_eq!(state.error, before.error, "opening keeps the error");
    assert_eq!(state.message, before.message, "opening keeps the message");

    let close = button_rect(&output, prompt_help::CLOSE_LABEL).expect("the Close control");
    let _ = click(&ctx, &mut state, WIDE, close.center());
    let output = idle(&ctx, &mut state, WIDE);

    assert!(!state.help_open, "Close dismisses the glossary");
    assert!(
        !painted(&output, prompt_help::TITLE),
        "the closed glossary no longer paints"
    );
    assert_eq!(state.input, before.input, "closing keeps the typed prompt");
    assert_eq!(state.model, before.model, "closing keeps the parsed model");
    assert_eq!(state.error, before.error, "closing keeps the error");
    assert_eq!(state.message, before.message, "closing keeps the message");

    let toggle =
        button_rect(&output, prompt_help::TOGGLE_LABEL).expect("the Help / Glossary control");
    let _ = click(&ctx, &mut state, WIDE, toggle.center());
    let output = idle(&ctx, &mut state, WIDE);

    assert!(state.help_open, "the same toggle reopens the glossary");
    assert!(
        painted(&output, prompt_help::TITLE),
        "the reopened glossary paints its window title"
    );
    assert_eq!(
        paint_count(&output, prompt_help::TITLE),
        1,
        "reopening still paints exactly one floating window"
    );
    assert!(
        window_rect(&ctx).is_some(),
        "the reopened glossary floats in its own window"
    );
    assert_eq!(
        state.input, before.input,
        "reopening keeps the typed prompt"
    );
    assert_eq!(
        state.model, before.model,
        "reopening keeps the parsed model"
    );
    assert_eq!(state.error, before.error, "reopening keeps the error");
    assert_eq!(state.message, before.message, "reopening keeps the message");
}

#[test]
fn title_bar_close_dismisses_the_help_and_keeps_the_prompt() {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut state = parsed_state();
    state.error = Some("kept error".into());
    state.message = Some("kept message".into());
    state.help_open = true;
    let before = state.clone();

    let output = idle(&ctx, &mut state, WIDE);
    assert!(
        painted(&output, prompt_help::TITLE),
        "the fixture starts with the glossary open"
    );
    let window = window_rect(&ctx).expect("the open glossary floats in its own window");

    let title_bar_close =
        button_rect(&output, WINDOW_CLOSE_LABEL).expect("the title-bar X close control");
    assert!(
        window.contains_rect(title_bar_close),
        "the title-bar X at {title_bar_close:?} belongs to the floating window {window:?}"
    );
    let inner_close = button_rect(&output, prompt_help::CLOSE_LABEL).expect("the inner Close");
    assert_ne!(
        title_bar_close, inner_close,
        "the title-bar X is a distinct control from the explicit inner Close button"
    );

    let _ = click(&ctx, &mut state, WIDE, title_bar_close.center());
    let output = idle(&ctx, &mut state, WIDE);

    assert!(!state.help_open, "the title-bar X dismisses the glossary");
    assert!(
        !painted(&output, prompt_help::TITLE),
        "the dismissed glossary no longer paints"
    );
    assert_eq!(state.input, before.input, "the X keeps the typed prompt");
    assert_eq!(state.model, before.model, "the X keeps the parsed model");
    assert_eq!(state.error, before.error, "the X keeps the error");
    assert_eq!(state.message, before.message, "the X keeps the message");
}

#[test]
fn escape_dismisses_the_help_and_keeps_the_prompt() {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut state = parsed_state();
    state.help_open = true;
    let before = state.clone();
    let output = idle(&ctx, &mut state, WIDE);
    assert!(
        painted(&output, prompt_help::TITLE),
        "the fixture starts with the glossary open"
    );

    let output = frame(&ctx, &mut state, WIDE, vec![key_event(egui::Key::Escape)]);

    assert!(!state.help_open, "Escape dismisses the glossary");
    assert!(
        !painted(&output, prompt_help::TITLE),
        "the dismissed glossary no longer paints"
    );
    assert_eq!(state.input, before.input);
    assert_eq!(state.model, before.model);
    assert_eq!(state.error, before.error);
    assert_eq!(state.message, before.message);
}

#[test]
fn keyboard_focus_and_space_open_the_help() {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut state = parsed_state();

    let output = idle(&ctx, &mut state, WIDE);
    let (node, _) =
        button_node(&output, prompt_help::TOGGLE_LABEL).expect("the Help / Glossary control");

    let _ = frame(
        &ctx,
        &mut state,
        WIDE,
        vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Focus,
                target_node: node,
                target_tree: egui::accesskit::TreeId::ROOT,
                data: None,
            },
        )],
    );
    assert!(
        ctx.memory(|memory| memory.focused()).is_some(),
        "the Help control accepts keyboard focus"
    );

    let _ = frame(&ctx, &mut state, WIDE, vec![key_event(egui::Key::Space)]);
    assert!(
        state.help_open,
        "Space activates the focused Help control and focuses it visibly via the active widget style"
    );

    let _ = frame(&ctx, &mut state, WIDE, vec![key_event(egui::Key::Escape)]);
    assert!(!state.help_open, "Escape still dismisses the help");
}

#[test]
fn the_glossary_window_fits_compact_and_wide_layouts_and_scrolls() {
    for (width, height) in [(COMPACT, 420.0), (WIDE, 420.0)] {
        let ctx = support::context();
        ctx.enable_accesskit();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let mut state = parsed_state();
        state.help_open = true;
        let size = egui::vec2(width, height);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);

        let output = idle_at(&ctx, &mut state, size);
        let window =
            window_rect(&ctx).unwrap_or_else(|| panic!("width {width} renders a floating window"));
        assert!(
            screen.contains_rect(window),
            "at width {width}, the window {window:?} fits inside the screen {screen:?}"
        );
        for needle in [
            prompt_help::TITLE,
            prompt_help::CLOSE_LABEL,
            "Accepted prompts",
            "Point charge at the origin",
        ] {
            let rect = text_rect(&output, needle)
                .unwrap_or_else(|| panic!("width {width} paints `{needle}`"));
            assert!(
                window.contains_rect(rect),
                "at width {width}, `{needle}` at {rect:?} stays inside {window:?}"
            );
        }
        let glossary = glossary_strings();
        let mut checked = 0;
        for clipped in &output.shapes {
            let egui::Shape::Text(text) = &clipped.shape else {
                continue;
            };
            let value = text.galley.text();
            if !glossary.iter().any(|known| known == value) {
                continue;
            }
            // Ignore text painted by the prompt panel beneath the window.
            if !window.contains_rect(clipped.clip_rect) {
                continue;
            }
            let rect = text.visual_bounding_rect();
            checked += 1;
            assert!(
                rect.min.x >= window.min.x - 0.5 && rect.max.x <= window.max.x + 0.5,
                "at width {width}, `{value}` paints outside the window: {rect:?} in {window:?}"
            );
            assert!(
                rect.max.y >= window.min.y - 0.5 && rect.min.y <= window.max.y + 0.5,
                "at width {width}, `{value}` paints below/above the window: {rect:?} in {window:?}"
            );
        }
        assert!(
            checked >= 4,
            "at width {width}, the window paints glossary text (checked {checked})"
        );

        assert!(
            !visible(&output, "Rejected examples"),
            "at width {width}, the tall glossary starts scrolled to the top"
        );
        let mut output = frame_at(
            &ctx,
            &mut state,
            size,
            vec![
                egui::Event::PointerMoved(window.center()),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -5000.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        for _ in 0..3 {
            output = frame_at(&ctx, &mut state, size, Vec::new());
        }
        assert!(
            visible(&output, "Rejected examples"),
            "at width {width}, scrolling the window reveals the rest of the glossary"
        );
        let rejected =
            text_rect(&output, "Rejected examples").expect("the scrolled bottom content");
        assert!(
            window.contains_rect(rejected),
            "at width {width}, scrolled content stays inside the window"
        );
        assert!(
            state.help_open,
            "scrolling the glossary does not dismiss it"
        );
    }
}

#[test]
fn the_glossary_window_can_be_dragged_and_stays_non_modal() {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut state = parsed_state();
    state.help_open = true;

    let output = idle(&ctx, &mut state, WIDE);
    let before = window_rect(&ctx).expect("the floating glossary window");
    let title = text_rect(&output, prompt_help::TITLE).expect("the window title");

    let delta = egui::vec2(-120.0, 120.0);
    drag(
        &ctx,
        &mut state,
        WIDE,
        title.center(),
        title.center() + delta,
    );
    let output = idle(&ctx, &mut state, WIDE);
    let after = window_rect(&ctx).expect("the dragged floating glossary window");
    assert!(
        (after.min.x - (before.min.x + delta.x)).abs() <= 2.0
            && (after.min.y - (before.min.y + delta.y)).abs() <= 2.0,
        "dragging the title bar moves the window by {delta:?}: {before:?} -> {after:?}"
    );
    assert!(state.help_open, "dragging the window keeps it open");

    let input = text_input_rect(&output, DIPOLE).expect("the real prompt input");
    let click_at = egui::pos2(input.left() + 8.0, input.center().y);
    assert!(
        !after.contains(click_at),
        "the dragged window leaves the prompt input reachable at {click_at:?}"
    );
    let _ = click(&ctx, &mut state, WIDE, click_at);
    assert!(state.help_open, "clicking the prompt keeps the window open");
    let output = frame(&ctx, &mut state, WIDE, vec![egui::Event::Text("z".into())]);

    assert!(
        state.input.contains('z') && state.input != DIPOLE,
        "the real prompt input accepts typing while the glossary floats: {:?}",
        state.input
    );
    assert!(
        state.help_open,
        "the floating glossary is non-modal and stays open while typing"
    );
    assert!(painted(&output, prompt_help::TITLE));
}

fn app_frame(ctx: &egui::Context, app: &mut VfApp, events: Vec<egui::Event>) -> egui::FullOutput {
    let mut native = eframe::Frame::_new_kittest();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 6000.0),
            )),
            events,
            ..Default::default()
        },
        |ui| eframe::App::ui(app, ui, &mut native),
    );
    output.textures_delta.clear();
    output
}

fn app_click(ctx: &egui::Context, app: &mut VfApp, pos: egui::Pos2) -> egui::FullOutput {
    let _ = app_frame(
        ctx,
        app,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    app_frame(
        ctx,
        app,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }],
    )
}

fn stored_state(ctx: &egui::Context) -> PromptModelState {
    ctx.data_mut(|data| {
        data.get_temp::<PromptModelState>(prompt_model_ui::state_id())
            .expect("the prompt section stored its session state")
    })
}

#[test]
fn opening_and_closing_help_in_the_cas_panel_leaves_the_document_unchanged() {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.cas_expanded = true;
    app.layout.controls_width = 460.0;
    app.layout.cas_width = 460.0;

    let mut seeded = parsed_state();
    seeded.error = Some("kept error".into());
    seeded.message = Some("kept message".into());
    ctx.data_mut(|data| data.insert_temp(prompt_model_ui::state_id(), seeded.clone()));

    let mut output = app_frame(&ctx, &mut app, Vec::new());
    for _ in 0..3 {
        output = app_frame(&ctx, &mut app, Vec::new());
    }
    let document = app.capture_document_for_test();
    let history = app.history_len();

    let toggle = button_rect(&output, prompt_help::TOGGLE_LABEL)
        .expect("the CAS panel renders the Help / Glossary control");
    let _ = app_click(&ctx, &mut app, toggle.center());
    let output = app_frame(&ctx, &mut app, Vec::new());
    let state = stored_state(&ctx);
    assert!(
        state.help_open,
        "the in-panel control opens the floating glossary"
    );
    assert!(painted(&output, prompt_help::TITLE));
    assert!(
        window_rect(&ctx).is_some(),
        "the glossary floats in its own window"
    );
    assert_eq!(state.input, seeded.input);
    assert_eq!(state.model, seeded.model);
    assert_eq!(state.error, seeded.error);
    assert_eq!(state.message, seeded.message);
    assert_eq!(app.capture_document_for_test(), document);
    assert_eq!(app.history_len(), history, "opening help is not an edit");

    let close = button_rect(&output, prompt_help::CLOSE_LABEL).expect("the Close control");
    let _ = app_click(&ctx, &mut app, close.center());
    let state = stored_state(&ctx);
    assert!(!state.help_open, "Close dismisses the floating glossary");
    assert_eq!(state.input, seeded.input);
    assert_eq!(state.model, seeded.model);
    assert_eq!(state.error, seeded.error);
    assert_eq!(state.message, seeded.message);
    assert_eq!(app.capture_document_for_test(), document);
    assert_eq!(app.history_len(), history, "closing help is not an edit");
}

#[test]
fn escape_in_the_cas_panel_dismisses_help_and_leaves_the_document_unchanged() {
    let ctx = support::context();
    ctx.enable_accesskit();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut app = VfApp::new();
    app.layout.help_visible = false;
    app.layout.cas_expanded = true;
    app.layout.controls_width = 460.0;
    app.layout.cas_width = 460.0;

    let mut seeded = parsed_state();
    seeded.error = Some("kept error".into());
    seeded.message = Some("kept message".into());
    ctx.data_mut(|data| data.insert_temp(prompt_model_ui::state_id(), seeded.clone()));

    let mut output = app_frame(&ctx, &mut app, Vec::new());
    for _ in 0..3 {
        output = app_frame(&ctx, &mut app, Vec::new());
    }
    let document = app.capture_document_for_test();
    let history = app.history_len();

    let toggle = button_rect(&output, prompt_help::TOGGLE_LABEL)
        .expect("the CAS panel renders the Help / Glossary control");
    let _ = app_click(&ctx, &mut app, toggle.center());
    let output = app_frame(&ctx, &mut app, Vec::new());
    assert!(
        stored_state(&ctx).help_open,
        "the in-panel control opens the floating glossary before Escape arrives"
    );
    assert!(painted(&output, prompt_help::TITLE));
    assert!(
        window_rect(&ctx).is_some(),
        "the glossary floats in its own window"
    );

    let output = app_frame(&ctx, &mut app, vec![key_event(egui::Key::Escape)]);
    let state = stored_state(&ctx);
    assert!(
        !state.help_open,
        "Escape through the real app frame dismisses the floating glossary"
    );
    assert!(
        !painted(&output, prompt_help::TITLE),
        "the dismissed glossary no longer paints"
    );
    assert_eq!(state.input, seeded.input);
    assert_eq!(state.model, seeded.model);
    assert_eq!(state.error, seeded.error);
    assert_eq!(state.message, seeded.message);
    assert_eq!(app.capture_document_for_test(), document);
    assert_eq!(app.history_len(), history, "dismissing help is not an edit");
}
