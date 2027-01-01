use std::{
    future::Future,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

use editor::{
    AtomType, BlockAttrs, BlockData, BlockType, Document, GraphemeOffset, Inline, InlineAtom,
    Point, Schema,
};
use freya::{elements::paragraph::Paragraph, elements::rect::Rect, winit::window::WindowId};
use freya_testing::prelude::*;

use super::*;
use theme::ThemeMode;

const TEXT: BlockType = BlockType::new("text");

fn test_theme(_: PreferredTheme) -> Theme {
    Theme::new(ThemeMode::Light, &[])
}

fn launch(editor: Editor) -> (TestingRunner, State<Editor>) {
    launch_with_probe(editor, PerformanceProbe::default())
}

fn launch_with_probe(editor: Editor, probe: PerformanceProbe) -> (TestingRunner, State<Editor>) {
    launch_with_probe_size(editor, probe, (480., 800.))
}

fn launch_with_probe_size(
    editor: Editor,
    probe: PerformanceProbe,
    size: (f32, f32),
) -> (TestingRunner, State<Editor>) {
    TestingRunner::new(
        move || {
            let editor = use_consume::<State<Editor>>();
            DevtoolWindow::new(editor, probe.clone(), test_theme)
        },
        size.into(),
        move |runner| runner.provide_root_context(|| State::create(editor.clone())),
        1.,
    )
}

fn labels(runner: &TestingRunner) -> Vec<String> {
    runner.find_many(|_, element| Label::try_downcast(element).map(|label| label.text.to_string()))
}

type VisibleLine = (Area, String, Option<usize>, Vec<(usize, usize)>);

fn visible_lines(runner: &TestingRunner) -> Vec<VisibleLine> {
    runner.find_many(|node, element| {
        Paragraph::try_downcast(element).map(|paragraph| {
            (
                node.layout().area,
                paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>(),
                paragraph.cursor_index,
                paragraph.highlights,
            )
        })
    })
}

fn json_text(runner: &TestingRunner) -> String {
    visible_lines(runner).into_iter().map(|(_, text, _, _)| text).collect::<Vec<_>>().join("\n")
}

fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
    runner.find(|node, element| {
        Label::try_downcast(element).filter(|label| label.text == text).map(|_| node.layout().area)
    })
}

fn click_label(runner: &mut TestingRunner, text: &str) {
    let area = label_area(runner, text).unwrap_or_else(|| panic!("label {text:?}"));
    let x = (area.origin.x + area.size.width / 2.) as f64;
    let y = (area.origin.y + area.size.height / 2.) as f64;
    runner.click_at((x, y));
    sync(runner);
}

fn click_json(runner: &mut TestingRunner) {
    let area = visible_lines(runner).first().expect("json line").0;
    let x = (area.origin.x + 12.) as f64;
    let y = (area.origin.y + area.size.height / 2.) as f64;
    runner.click_at((x, y));
    sync(runner);
}

fn wait_for_update(runner: &mut TestingRunner) {
    runner.poll(Duration::from_millis(10), Duration::from_millis(120));
    sync(runner);
}

fn press_with_modifiers(runner: &mut TestingRunner, key: Key, modifiers: Modifiers) {
    runner.send_event(PlatformEvent::Keyboard {
        name: KeyboardEventName::KeyDown,
        key,
        code: Code::Unidentified,
        modifiers,
    });
    sync(runner);
}

fn press_ctrl(runner: &mut TestingRunner, key: &str) {
    press_with_modifiers(runner, Key::Character(key.into()), Modifiers::CONTROL);
}

fn clipboard_text() -> String {
    let waker = Waker::noop();
    let mut context = Context::from_waker(waker);
    let mut future = Box::pin(Clipboard::get_text());
    match future.as_mut().poll(&mut context) {
        Poll::Ready(Ok(text)) => text,
        Poll::Ready(Err(error)) => panic!("clipboard read failed: {error}"),
        Poll::Pending => panic!("clipboard read did not resolve"),
    }
}

fn sync(runner: &mut TestingRunner) {
    for _ in 0..4 {
        runner.sync_and_update();
    }
}

fn sparkline_bars(runner: &TestingRunner) -> (Area, Vec<Area>) {
    let sparkline = runner
        .find(|node, element| {
            Rect::try_downcast(element)?;
            let area = node.layout().area;
            (area.size.height == 28.).then_some(area)
        })
        .expect("sparkline");
    let bars = runner.find_many(|node, element| {
        Rect::try_downcast(element)?;
        let area = node.layout().area;
        (area.size.height > 0.
            && area.size.height <= 28.
            && area.size.width < sparkline.size.width - 1.
            && area.origin.y >= sparkline.origin.y
            && area.origin.y + area.size.height <= sparkline.origin.y + 28.01)
            .then_some(area)
    });
    (sparkline, bars)
}

#[test]
fn shows_formatted_document_json_and_caret_state() {
    let mut editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let block = editor.document().blocks()[0].id();
    editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(1) }, false);
    editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(4) }, true);
    editor.refocus_at_selection();
    editor.set_preedit("かな".to_string());
    let (mut runner, _) = launch(editor);
    sync(&mut runner);

    let json = json_text(&runner);
    assert!(json.lines().count() > 1, "json was not formatted: {json}");
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["v"], 2);
    assert_eq!(value["blocks"][0]["content"][0]["type"], "text");
    assert_eq!(value["blocks"][0]["content"][0]["text"], "hello");

    let texts = labels(&runner);
    assert!(texts.contains(&format!("start: {} @ 1", block.get())));
    assert!(texts.contains(&format!("end: {} @ 4", block.get())));
    assert!(texts.contains(&format!("{} (seq 1)", block.get())));
    assert!(texts.iter().any(|text| text == r#"offset 4: "かな""#));
}

#[test]
fn updates_when_the_editor_changes() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let block = editor.document().blocks()[0].id();
    let (mut runner, state) = launch(editor);
    sync(&mut runner);
    let value: serde_json::Value = serde_json::from_str(&json_text(&runner)).unwrap();
    assert_eq!(value["blocks"][0]["content"][0]["text"], "hello");

    {
        let mut state = state;
        let mut editor = state.write();
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(5) }, false);
        let mut tx = editor.transaction();
        tx.insert_text_at_selection("!");
    }
    sync(&mut runner);

    wait_for_update(&mut runner);
    let value: serde_json::Value = serde_json::from_str(&json_text(&runner)).unwrap();
    assert_eq!(value["blocks"][0]["content"][0]["text"], "hello!");
}

#[test]
fn shows_json_for_documents_with_an_atom() {
    let attrs = BlockAttrs::from_text("user", "u_alice").with_flag("pinned", true);
    let atom = InlineAtom::new(AtomType::new("mention"), attrs, "@Alice");
    let editor = Editor::new(
        Document::from_blocks([BlockData::new(TEXT, vec![Inline::Atom(atom)])]),
        Schema::new(TEXT),
    );
    let (mut runner, _) = launch(editor);
    sync(&mut runner);

    let json = json_text(&runner);
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let inline = &value["blocks"][0]["content"][0];
    assert_eq!(inline["type"], "atom");
    assert_eq!(inline["kind"], "mention");
    assert_eq!(inline["attrs"]["user"], "u_alice");
    assert_eq!(inline["attrs"]["pinned"], true);
    assert_eq!(inline["text"], "@Alice");
}

#[test]
fn pointer_presses_do_not_edit_the_document() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let before = editor.clone();
    let (mut runner, state) = launch(editor);
    sync(&mut runner);

    runner.click_at((240., 120.));
    sync(&mut runner);

    assert!(*state.read() == before);
}

#[test]
fn json_viewer_shows_caret_selects_and_copies() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let before = editor.clone();
    let (mut runner, state) = launch(editor);
    sync(&mut runner);
    let expected = json_text(&runner);

    click_json(&mut runner);
    let lines = visible_lines(&runner);
    assert!(
        lines.iter().any(|(_, _, cursor, _)| cursor.is_some()),
        "caret was not visible after focus"
    );
    assert!(lines.iter().all(|(_, _, _, highlights)| highlights.is_empty()));

    press_ctrl(&mut runner, "a");
    let lines = visible_lines(&runner);
    assert!(lines.iter().any(|(_, _, _, highlights)| !highlights.is_empty()));

    press_ctrl(&mut runner, "c");
    assert_eq!(clipboard_text(), expected);
    assert!(*state.read() == before);
}

#[test]
fn editing_keys_do_not_change_the_document() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let before = editor.clone();
    let (mut runner, state) = launch(editor);
    sync(&mut runner);
    let expected = json_text(&runner);

    click_json(&mut runner);
    runner.press_key(Key::Named(NamedKey::Backspace));
    runner.write_text("x");
    press_ctrl(&mut runner, "a");
    press_ctrl(&mut runner, "x");
    runner.press_key(Key::Named(NamedKey::Delete));
    runner.press_key(Key::Named(NamedKey::Enter));
    sync(&mut runner);

    assert_eq!(json_text(&runner), expected);
    assert!(*state.read() == before);
}

#[test]
fn json_viewer_highlights_syntax_with_tree_sitter() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let (mut runner, _) = launch(editor);
    sync(&mut runner);

    let span_counts = runner.find_many(|_, element| {
        Paragraph::try_downcast(element).map(|paragraph| paragraph.spans.len())
    });

    assert!(span_counts.len() > 1);
    assert!(span_counts.iter().any(|&count| count > 1));
}

#[test]
fn long_json_lines_do_not_wrap() {
    let text = "word ".repeat(100);
    let editor =
        Editor::new(Document::from_blocks([BlockData::from_text(TEXT, &text)]), Schema::new(TEXT));
    let expected = editor::document_json_pretty(&editor);
    let (mut runner, _) = launch(editor);
    sync(&mut runner);

    let lines = visible_lines(&runner);
    assert_eq!(json_text(&runner), expected);
    assert_eq!(lines.len(), expected.lines().count());
    assert!(lines.iter().all(|(_, text, _, _)| !text.contains('\n')));
}

#[test]
fn document_json_scrolls_inside_its_viewer() {
    let blocks = (0..40)
        .map(|index| BlockData::from_text(TEXT, &format!("line {index}")))
        .collect::<Vec<_>>();
    let editor = Editor::new(Document::from_blocks(blocks), Schema::new(TEXT));
    let (mut runner, _) = launch(editor);
    sync(&mut runner);

    let before = json_text(&runner);
    let header = label_area(&runner, "Document JSON").expect("document json header");
    let x = 240.;
    let y = (header.origin.y + header.size.height + 40.) as f64;
    runner.scroll_at((x, y), (0., -120.));
    sync(&mut runner);
    let after = json_text(&runner);

    assert_ne!(before, after);
}

#[test]
fn switches_between_editor_and_performance_tabs_by_click() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let (mut runner, _) = launch(editor);
    sync(&mut runner);

    let texts = labels(&runner);
    assert!(texts.iter().any(|text| text == "Selection"));
    assert!(texts.iter().any(|text| text == "Performance"));
    assert!(!texts.iter().any(|text| text == "Typing INP"));

    click_label(&mut runner, "Performance");
    let texts = labels(&runner);
    assert!(texts.iter().any(|text| text == "Typing INP"));
    assert!(texts.iter().any(|text| text == "P50"));
    assert!(texts.iter().any(|text| text == "P95"));
    assert!(texts.iter().any(|text| text == "P99"));
    assert!(texts.iter().any(|text| text == "Editor frame breakdown"));
    assert!(texts.iter().any(|text| text == "No interactions yet"));
    assert!(!texts.iter().any(|text| text == "Document JSON"));

    click_label(&mut runner, "Editor");
    let texts = labels(&runner);
    assert!(texts.iter().any(|text| text == "Document JSON"));
    assert!(!texts.iter().any(|text| text == "Typing INP"));
}

#[test]
fn recording_runs_while_devtool_window_is_open() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let probe = PerformanceProbe::new();
    assert!(!probe.is_recording());
    let (mut runner, _) = launch_with_probe(editor, probe.clone());
    sync(&mut runner);
    assert!(probe.is_recording());

    click_label(&mut runner, "Performance");
    assert!(probe.is_recording());

    click_label(&mut runner, "Editor");
    assert!(probe.is_recording());

    click_label(&mut runner, "Performance");
    assert!(probe.is_recording());
    drop(runner);
    assert!(!probe.is_recording());
}

#[test]
fn switching_tabs_preserves_performance_samples() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let probe = PerformanceProbe::new();
    let window = WindowId::from_raw(1);
    probe.set_editor_window(window);
    let (mut runner, _) = launch_with_probe(editor, probe.clone());
    sync(&mut runner);
    click_label(&mut runner, "Performance");

    let base = Instant::now() - Duration::from_millis(100);
    probe.update_active_metrics(window, |metrics| {
        metrics.record_interaction(base);
        metrics.frame().before_render(base + Duration::from_millis(2));
        metrics.after_presenting(base + Duration::from_millis(8));
    });
    runner.poll(Duration::from_millis(10), Duration::from_millis(160));
    sync(&mut runner);
    assert!(labels(&runner).iter().any(|text| text == "1 / 100 samples"));

    click_label(&mut runner, "Editor");
    click_label(&mut runner, "Performance");
    assert!(labels(&runner).iter().any(|text| text == "1 / 100 samples"));
}

#[test]
fn performance_tab_fits_the_minimum_window() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let (mut runner, _) = launch_with_probe_size(editor, PerformanceProbe::default(), (320., 460.));
    sync(&mut runner);
    click_label(&mut runner, "Performance");

    let total = label_area(&runner, "Total").expect("total row");
    assert!(total.origin.y + total.size.height <= 460.0, "total row clipped: {total:?}");
}

#[test]
fn performance_tab_shows_and_updates_typing_metrics() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let probe = PerformanceProbe::new();
    let window = WindowId::from_raw(1);
    probe.set_editor_window(window);
    let (mut runner, _) = launch_with_probe(editor, probe.clone());
    sync(&mut runner);
    click_label(&mut runner, "Performance");

    let base = Instant::now() - Duration::from_millis(100);
    probe.update_active_metrics(window, |metrics| {
        metrics.record_interaction(base);
        {
            let frame = metrics.frame();
            frame.begin_events(base + Duration::from_millis(1));
            frame.finish_events(base + Duration::from_millis(3));
            frame.begin_tasks(base + Duration::from_millis(3));
            frame.finish_tasks(base + Duration::from_millis(4));
            frame.begin_tree(base + Duration::from_millis(4));
            frame.finish_tree(base + Duration::from_millis(5));
            frame.begin_layout(base + Duration::from_millis(5));
            frame.finish_layout(base + Duration::from_millis(6));
            frame.before_render(base + Duration::from_millis(6));
            frame.finish_render(base + Duration::from_millis(9));
            frame.before_presenting(base + Duration::from_millis(9));
        }
        metrics.after_presenting(base + Duration::from_millis(13));
    });

    runner.poll(Duration::from_millis(10), Duration::from_millis(160));
    sync(&mut runner);
    let texts = labels(&runner);
    assert!(texts.iter().any(|text| text == "latest 13.0 ms"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "max 13.0 ms"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "1 / 100 samples"), "{texts:?}");
    let percentiles = runner.find_many(|node, element| {
        Label::try_downcast(element)
            .filter(|label| label.text == "13.0 ms")
            .map(|_| node.layout().area)
    });
    assert_eq!(percentiles.len(), 3, "{percentiles:?}");
    let percentile_y = percentiles[0].origin.y;
    assert!(
        percentiles.iter().all(|area| (area.origin.y - percentile_y).abs() < 0.01),
        "percentiles are not on one row: {percentiles:?}"
    );
    assert!(
        percentiles
            .iter()
            .all(|area| { area.origin.x + area.size.width <= 456. && area.size.height <= 28. }),
        "percentiles out of bounds: {percentiles:?}"
    );
    assert!(texts.iter().any(|text| text == "frame latest 12.0 ms"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "frame p95 12.0 ms"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "Total"), "{texts:?}");
    let total_value = label_area(&runner, "12.0 ms").expect("total value");
    assert!(total_value.size.height <= 20., "value wrapped: {total_value:?}");
    assert!(
        total_value.origin.x + total_value.size.width <= 456.,
        "value overflowed the card: {total_value:?}"
    );

    let second = base + Duration::from_millis(20);
    probe.update_active_metrics(window, |metrics| {
        metrics.record_interaction(second);
        metrics.frame().before_render(second + Duration::from_millis(2));
        metrics.frame().finish_render(second + Duration::from_millis(5));
        metrics.frame().before_presenting(second + Duration::from_millis(5));
        metrics.after_presenting(second + Duration::from_millis(10));
    });

    runner.poll(Duration::from_millis(10), Duration::from_millis(160));
    sync(&mut runner);
    let texts = labels(&runner);
    assert!(texts.iter().any(|text| text == "latest 10.0 ms"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "max 13.0 ms"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "2 / 100 samples"), "{texts:?}");

    let (sparkline, bars) = sparkline_bars(&runner);
    assert!(sparkline.size.width >= 380., "sparkline does not fill the card: {sparkline:?}");
    assert_eq!(bars.len(), 2, "sparkline bars: {bars:?}");
    assert!(
        bars.iter().all(|bar| {
            bar.origin.x >= sparkline.origin.x
                && bar.origin.x + bar.size.width <= sparkline.origin.x + sparkline.size.width + 0.01
        }),
        "sparkline={sparkline:?} bars={bars:?}"
    );
}

#[test]
fn performance_sparkline_draws_all_100_samples() {
    let editor = Editor::new(
        Document::from_blocks([BlockData::from_text(TEXT, "hello")]),
        Schema::new(TEXT),
    );
    let probe = PerformanceProbe::new();
    let window = WindowId::from_raw(1);
    probe.set_editor_window(window);
    let (mut runner, _) = launch_with_probe(editor, probe.clone());
    sync(&mut runner);
    click_label(&mut runner, "Performance");

    let base = Instant::now() - Duration::from_millis(5_000);
    for index in 0..100_u64 {
        let at = base + Duration::from_millis(index);
        probe.update_active_metrics(window, |metrics| {
            metrics.record_interaction(at);
            metrics.frame().before_render(at + Duration::from_millis(1));
            metrics.frame().before_presenting(at + Duration::from_millis(2));
            metrics.after_presenting(at + Duration::from_millis(4));
        });
    }

    runner.poll(Duration::from_millis(10), Duration::from_millis(160));
    sync(&mut runner);
    let texts = labels(&runner);
    assert!(texts.iter().any(|text| text == "100 / 100 samples"), "{texts:?}");
    let (sparkline, bars) = sparkline_bars(&runner);
    assert_eq!(bars.len(), 100, "sparkline bars: {}", bars.len());
    assert!(sparkline.size.width >= 380., "sparkline does not fill the card: {sparkline:?}");
    assert!(
        bars.iter().all(|bar| {
            bar.origin.x >= sparkline.origin.x
                && bar.origin.x + bar.size.width <= sparkline.origin.x + sparkline.size.width + 0.01
        }),
        "sparkline={sparkline:?} bars={bars:?}"
    );
}
