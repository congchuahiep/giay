//! The table of contents block kind.

use block_heading::{KIND as HEADING, LEVEL};
use editor::{
    Block, BlockData, BlockId, BlockParts, BlockPlugin, BlockRule, BlockType, Document, Editor,
    GraphemeOffset, HtmlElement, Inline, Plugin, Point, Registry, block_selection_fill, focus_ring,
};
use freya::prelude::*;
use theme::{Theme, ThemeColor, use_theme};

/// The kind of a table of contents.
pub const KIND: BlockType = BlockType::new("toc");

/// The attribute a `nav` element carries to mark a table of contents.
const DATA_PLUGIN_TOC: &str = "data-plugin-toc";

/// Horizontal indent added for each heading level below the first, in pixels.
const INDENT_STEP: f32 = 16.;

/// Font size of one table of contents entry, in pixels.
const ENTRY_FONT_SIZE: f32 = 14.;

/// A table of contents: every heading in document order.
pub struct Toc;

impl Plugin for Toc {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Toc {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "nav" && element.attrs.contains_key(DATA_PLUGIN_TOC))
            .then(|| BlockData::new(KIND, Vec::new()))
    }

    fn html(&self, _block: &Block, _inner: &str) -> String {
        format!("<nav {DATA_PLUGIN_TOC}=\"\"></nav>")
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let BlockParts {
            state,
            text,
            theme,
            plugins,
            content_size,
            is_block_selected,
            is_caret_focused,
            ..
        } = parts;

        Element::from(
            rect()
                .width(Size::fill())
                .vertical()
                .child(text.height(Size::px(0.)).color(Color::TRANSPARENT))
                .child(TocView::new(state, plugins.clone()))
                .maybe_child(
                    is_block_selected.then(|| block_selection_fill(theme, content_size)).flatten(),
                )
                .maybe_child(is_caret_focused.then(|| focus_ring(theme, content_size))),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_void: true, ..BlockRule::default() }
    }
}

/// One heading as a table of contents entry.
#[derive(Clone, Debug, PartialEq)]
struct HeadingEntry {
    /// The heading block this entry points at.
    id: BlockId,
    /// How many enclosing heading levels precede this heading in document order.
    indent: usize,
    /// The heading's inline runs and their marks.
    inlines: Vec<Inline>,
}

impl HeadingEntry {
    /// The left indent for this heading, in pixels.
    fn indent(&self) -> f32 {
        self.indent as f32 * INDENT_STEP
    }
}

/// The list of headings drawn inside one table of contents block.
#[derive(PartialEq)]
struct TocView {
    editor: State<Editor>,
    plugins: Registry,
}

impl TocView {
    fn new(editor: State<Editor>, plugins: Registry) -> Self {
        Self { editor, plugins }
    }
}

impl Component for TocView {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let entries = {
            let state = self.editor.read();
            headings(state.document())
        };
        let text_color = theme.color(ThemeColor::Text);
        let muted_color = theme.color(ThemeColor::TextSecondary);

        rect()
            .width(Size::fill())
            .vertical()
            .spacing(2.)
            .padding(Gaps::new(4., 0., 4., 0.))
            .children(entries.iter().map(|entry| {
                let editor = self.editor;
                let target = entry.id;

                rect()
                    .key(target.get().to_string())
                    .width(Size::fill())
                    .padding(Gaps::new(3., 6., 3., 6. + entry.indent()))
                    .corner_radius(4.)
                    .cursor(CursorIcon::Pointer)
                    .on_mouse_down(move |event: Event<MouseEventData>| {
                        event.stop_propagation();
                        let mut editor = editor;
                        let mut state = editor.write();
                        state.place_caret(
                            Point { block_id: target, index: GraphemeOffset::ZERO },
                            false,
                        );
                        state.scroll_to_block(target);
                    })
                    .child(
                        paragraph()
                            .width(Size::fill())
                            .font_size(ENTRY_FONT_SIZE)
                            .color(text_color)
                            .spans_iter(
                                entry_spans(&entry.inlines, text_color, &theme, &self.plugins)
                                    .into_iter(),
                            ),
                    )
            }))
            .maybe_child(
                entries
                    .is_empty()
                    .then(|| label().font_size(13.).color(muted_color).text("Chưa có heading")),
            )
    }
}

/// The headings in `document`, in the order blocks are drawn, including
/// headings inside containers.
fn headings(document: &Document) -> Vec<HeadingEntry> {
    fn walk(blocks: &[Block], levels: &mut Vec<i64>, entries: &mut Vec<HeadingEntry>) {
        for block in blocks {
            if block.kind() == HEADING {
                let level = block.attrs().number(LEVEL).unwrap_or(1).clamp(1, 6);
                while levels.last().is_some_and(|open| *open >= level) {
                    levels.pop();
                }
                let indent = levels.len();
                levels.push(level);
                entries.push(HeadingEntry {
                    id: block.id(),
                    indent,
                    inlines: block.inlines().to_vec(),
                });
            }
            walk(block.children(), levels, entries);
        }
    }

    let mut levels = Vec::new();
    let mut entries = Vec::new();
    walk(document.blocks(), &mut levels, &mut entries);
    entries
}

/// The spans that draw one heading entry, keeping its inline marks.
fn entry_spans(
    inlines: &[Inline],
    text_color: Color,
    theme: &Theme,
    plugins: &Registry,
) -> Vec<Span<'static>> {
    inlines
        .iter()
        .map(|inline| match inline {
            Inline::Text(text) => {
                let span = Span::new(text.text.to_string())
                    .text_decoration(TextDecoration::Underline)
                    .color(text_color);
                plugins.style_span(span, &text.marks, theme)
            }
            Inline::Atom(atom) => {
                Span::new(atom.text().to_string()).text_decoration(TextDecoration::Underline)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use block_heading::Heading;
    use editor::{BlockRule, EditorView, GraphemeOffset, MarkType, Marks, Point, Registry, Schema};
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::ThemeMode;

    fn test_theme() -> Theme {
        Theme::new(
            ThemeMode::Light,
            &[
                (ThemeColor::BgHighlight, Color::from_rgb(40, 80, 120)),
                (ThemeColor::Focus, Color::from_rgb(35, 131, 226)),
                (ThemeColor::Text, Color::from_rgb(30, 30, 30)),
            ],
        )
    }

    /// A kind the editor falls back to.
    const TEXT: BlockType = BlockType::new("text");

    /// A container kind for testing nested headings.
    const CONTAINER: BlockType = BlockType::new("container");

    const BOLD: MarkType = MarkType::new("bold");
    const STRIKETHROUGH: MarkType = MarkType::new("strikethrough");

    fn heading(level: i64, text: &str) -> BlockData {
        BlockData::from_text(HEADING, text)
            .with_attrs(editor::BlockAttrs::from_number(LEVEL, level))
    }

    struct TextBlock;

    impl Plugin for TextBlock {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for TextBlock {
        fn kind(&self) -> BlockType {
            TEXT
        }
    }

    #[test]
    fn headings_keep_document_order_levels_and_marks() {
        let mut marked = heading(2, "First");
        marked.inlines =
            vec![Inline::Text(editor::InlineText::new("First", Marks::default().with(BOLD, true)))];
        let document = Document::from_blocks([
            BlockData::from_text(TEXT, "body"),
            marked,
            heading(1, "Second"),
            heading(2, "Third"),
        ]);

        let entries = headings(&document);

        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].indent(), 0.);
        assert_eq!(entries[1].indent(), 0.);
        assert_eq!(entries[2].indent(), INDENT_STEP);
        assert_eq!(entries[0].inlines.len(), 1);
        let Inline::Text(first) = &entries[0].inlines[0] else { panic!() };
        assert!(first.marks.has(BOLD));
        assert_eq!(first.text, "First");
    }

    #[test]
    fn a_nested_heading_is_listed_in_document_order() {
        let mut schema = Schema::new(TEXT);
        schema.insert(HEADING, Heading::new().rule());
        schema.insert(
            CONTAINER,
            BlockRule { children: editor::ChildrenRule::Any, ..BlockRule::default() },
        );
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::new(CONTAINER, Vec::new()), heading(2, "Nested")]),
            schema,
        );
        let nested = editor.document().blocks()[1].id();
        editor.place_caret(Point { block_id: nested, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = editor.transaction();
            tx.indent_at_selection();
        }

        let entries = headings(editor.document());

        assert_eq!(entries.len(), 1);
        assert_eq!(
            entries[0].inlines,
            vec![Inline::Text(editor::InlineText::new("Nested", Marks::default()))]
        );
        assert!(
            editor.document().blocks()[0].children().iter().any(|block| block.kind() == HEADING)
        );
    }

    #[test]
    fn a_toc_writes_and_reads_the_nav_element() {
        let block = Block::new(BlockId::new(), KIND);
        let html = Toc.html(&block, "");
        assert_eq!(html, "<nav data-plugin-toc=\"\"></nav>");

        let mut attrs = std::collections::BTreeMap::new();
        attrs.insert(DATA_PLUGIN_TOC.to_string(), String::new());
        let element = HtmlElement {
            tag: "nav".to_string(),
            attrs,
            inlines: Vec::new(),
            children: Vec::new(),
        };
        assert_eq!(Toc.from_html(&element), Some(BlockData::new(KIND, Vec::new())));
        assert!(
            Toc.from_html(&HtmlElement {
                tag: "nav".to_string(),
                attrs: Default::default(),
                inlines: Vec::new(),
                children: Vec::new()
            })
            .is_none()
        );
    }

    #[test]
    fn a_toc_round_trips_through_the_registry() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Toc)]);
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::new(KIND, Vec::new()),
                BlockData::from_text(TEXT, "body"),
            ]),
            registry.schema(TEXT),
        );
        editor.select_all();
        let (_plain, html) = registry.copy(&editor).unwrap();
        assert!(html.contains("<nav data-plugin-toc=\"\"></nav>"));

        let mut pasted = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "text")]),
            registry.schema(TEXT),
        );
        {
            let mut tx = pasted.transaction();
            registry.paste(&mut tx, "<nav data-plugin-toc=\"\"></nav>");
        }
        assert!(pasted.document().blocks().iter().any(|block| block.kind() == KIND));
    }

    #[test]
    fn toc_entries_are_always_underlined() {
        let theme = Theme::new(ThemeMode::Light, &[]);
        let registry = Registry::new(Vec::new());
        let spans = entry_spans(
            &[Inline::Text(editor::InlineText::new(
                "Title",
                Marks::default().with(STRIKETHROUGH, true),
            ))],
            Color::WHITE,
            &theme,
            &registry,
        );

        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text_style_data.text_decoration, Some(TextDecoration::Underline));
    }

    fn paragraph_areas(runner: &TestingRunner, text: &str) -> Vec<Area> {
        runner.find_many(|node, element| {
            Paragraph::try_downcast(element)
                .filter(|paragraph| {
                    paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                        == text
                })
                .map(|_| node.layout().area)
        })
    }

    fn paragraph_count(runner: &TestingRunner, text: &str) -> usize {
        paragraph_areas(runner, text).len()
    }

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn click_area(runner: &mut TestingRunner, area: Area) {
        let x = (area.origin.x + area.size.width / 2.) as f64;
        let y = (area.origin.y + area.size.height / 2.) as f64;
        runner.click_at((x, y));
        sync(runner);
    }

    fn press_down(runner: &mut TestingRunner) {
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(runner);
    }

    fn paragraph_colors(runner: &TestingRunner, text: &str) -> Vec<Option<Color>> {
        runner.find_many(|_, element| {
            Paragraph::try_downcast(element)
                .filter(|paragraph| {
                    paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                        == text
                })
                .map(|paragraph| {
                    paragraph
                        .spans
                        .first()
                        .and_then(|span| span.text_style_data.color.as_ref())
                        .and_then(Fill::as_color)
                })
        })
    }

    fn selection_fill_area(runner: &TestingRunner, color: Color) -> Option<Area> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| rect.style.background.as_color() == Some(color))
                .map(|_| node.layout().area)
        })
    }

    fn focus_ring_area(runner: &TestingRunner, color: Color) -> Option<Area> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| {
                    rect.style
                        .borders
                        .iter()
                        .any(|border| border.fill == color && border.width.top == 2.)
                })
                .map(|_| node.layout().area)
        })
    }

    #[test]
    fn the_toc_renders_headings_and_updates_when_the_document_changes() {
        let registry =
            Registry::new(vec![Box::new(TextBlock), Box::new(Heading::new()), Box::new(Toc)]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::new(KIND, Vec::new()), heading(2, "Title")]),
            registry.schema(TEXT),
        );
        let (mut runner, mut state) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (400., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(test_theme()));
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        );
        sync(&mut runner);
        let areas = paragraph_areas(&runner, "Title");
        assert_eq!(areas.len(), 2);
        assert!(areas[0].origin.y < 12., "toc entry starts at {}", areas[0].origin.y);

        let heading_id = state.read().document().blocks()[1].id();
        let len = state.read().block_len(heading_id).unwrap();
        {
            let mut editor = state.write();
            editor.place_caret(Point { block_id: heading_id, index: len }, false);
            let mut tx = editor.transaction();
            tx.insert_text_at_selection("!");
        }
        sync(&mut runner);

        assert_eq!(paragraph_count(&runner, "Title!"), 2);
    }

    #[test]
    fn arrow_keys_still_move_the_caret_through_a_toc_block() {
        let registry =
            Registry::new(vec![Box::new(TextBlock), Box::new(Heading::new()), Box::new(Toc)]);
        let editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "before"),
                BlockData::new(KIND, Vec::new()),
                heading(1, "Title"),
                BlockData::from_text(TEXT, "after"),
            ]),
            registry.schema(TEXT),
        );
        let toc_id = editor.document().blocks()[1].id();
        let theme_handle = Rc::new(RefCell::new(None::<State<Theme>>));
        let theme_state = theme_handle.clone();
        let (mut runner, mut state) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (400., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| {
                    let state = State::create(test_theme());
                    *theme_state.borrow_mut() = Some(state);
                    state
                });
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        );
        sync(&mut runner);
        let theme_state = *theme_handle.borrow().as_ref().unwrap();
        let theme = theme_state.read();
        let primary = theme.color(ThemeColor::Focus);
        let highlight = theme.color(ThemeColor::BgHighlight);
        let text_color = theme.color(ThemeColor::Text);
        drop(theme);
        let before = paragraph_areas(&runner, "before")[0];
        click_area(&mut runner, before);
        assert_eq!(state.read().caret().block_id, state.read().document().blocks()[0].id());

        press_down(&mut runner);
        assert_eq!(state.read().caret().block_id, toc_id);
        assert!(paragraph_colors(&runner, "Title").contains(&Some(text_color)));
        assert!(selection_fill_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_some());

        press_down(&mut runner);
        assert_ne!(state.read().caret().block_id, toc_id);
        assert!(paragraph_colors(&runner, "Title").contains(&Some(text_color)));
        assert!(selection_fill_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_none());

        let heading_id = state.read().document().blocks()[2].id();
        {
            let mut editor = state.write();
            editor.place_caret(Point { block_id: toc_id, index: GraphemeOffset::ZERO }, false);
            editor.place_caret(Point { block_id: heading_id, index: GraphemeOffset::ZERO }, true);
        }
        sync(&mut runner);
        assert!(selection_fill_area(&runner, highlight).is_some());
        assert!(focus_ring_area(&runner, primary).is_none());
    }

    #[test]
    fn clicking_a_toc_entry_scrolls_to_the_heading_and_places_the_caret() {
        let registry =
            Registry::new(vec![Box::new(TextBlock), Box::new(Heading::new()), Box::new(Toc)]);
        let mut blocks = vec![BlockData::new(KIND, Vec::new())];
        for index in 0..20 {
            blocks.push(BlockData::from_text(TEXT, &format!("line {index}")));
        }
        blocks.push(heading(1, "Target"));
        for index in 0..20 {
            blocks.push(BlockData::from_text(TEXT, &format!("after {index}")));
        }
        let editor = Editor::new(Document::from_blocks(blocks), registry.schema(TEXT));
        let target_id = editor
            .document()
            .blocks()
            .iter()
            .find(|block| block.kind() == block_heading::KIND)
            .unwrap()
            .id();
        let (mut runner, state) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (400., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(test_theme()));
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        );
        sync(&mut runner);

        let before = paragraph_areas(&runner, "Target");
        assert_eq!(before.len(), 2);
        assert!(before[1].origin.y > 300., "heading started at {}", before[1].origin.y);

        click_area(&mut runner, before[0]);

        let after = paragraph_areas(&runner, "Target");
        assert_eq!(after.len(), 2);
        assert!(after[1].origin.y > 0., "heading ended at {}", after[1].origin.y);
        assert!(after[1].origin.y < 100., "heading ended at {}", after[1].origin.y);
        assert_eq!(
            state.read().caret(),
            Point { block_id: target_id, index: GraphemeOffset::ZERO }
        );
        let (start, end) = state.read().get_selection_points();
        assert_eq!(start, end);
    }
}
