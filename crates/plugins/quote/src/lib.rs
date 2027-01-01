//! The quote block kind: a line of text behind a vertical bar.

use editor::{
    BODY_LINE_HEIGHT, Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType,
    ChildrenRule, Editor, GraphemeOffset, HtmlElement, Plugin, Point,
};
use freya::prelude::*;
use theme::ThemeColor;

/// The kind of a quote.
pub const KIND: BlockType = BlockType::new("quote");

/// The width of the bar, in pixels.
const BAR_WIDTH: f32 = 3.0;

/// The space from the left edge of a quote to its text, in pixels.
const TEXT_INDENT: f32 = 14.0;

/// A quote: a line of text behind a vertical bar.
pub struct Quote {
    convertible_kinds: Vec<BlockType>,
}

impl Quote {
    /// A quote plugin whose text rule converts no block kinds.
    pub fn new() -> Self {
        Self { convertible_kinds: Vec::new() }
    }

    /// The same plugin, allowing blocks of `kinds` to turn into quotes.
    pub fn with_kinds_convertible_to_quote(
        mut self,
        kinds: impl IntoIterator<Item = BlockType>,
    ) -> Self {
        self.convertible_kinds = kinds.into_iter().collect();
        self
    }
}

impl Plugin for Quote {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }

    fn on_text(&self, editor: &mut Editor, typed: &str) -> bool {
        if typed != " " {
            return false;
        }
        let Some(kind) = editor.block_kind_at_caret() else {
            return false;
        };
        if !self.convertible_kinds.contains(&kind) {
            return false;
        }
        let caret = editor.caret();
        if caret.index != GraphemeOffset::new(2) {
            return false;
        }
        let Some(block) = editor.block_at_caret() else {
            return false;
        };
        if !block.text().starts_with("> ") {
            return false;
        }

        let block_id = caret.block_id;
        {
            let mut tx = editor.transaction();
            tx.set_block_kind(block_id, KIND, BlockAttrs::default());
            tx.remove_range(block_id, GraphemeOffset::ZERO..GraphemeOffset::new(2));
        }
        editor.place_caret(Point { block_id, index: GraphemeOffset::ZERO }, false);
        true
    }
}

impl BlockPlugin for Quote {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "blockquote").then(|| BlockData::new(KIND, element.inlines.clone()))
    }

    fn html(&self, _block: &Block, inner: &str) -> String {
        format!("<blockquote>{inner}</blockquote>")
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let bar = parts.theme.color(ThemeColor::TextSecondary);
        let text = Element::from(parts.text.line_height(BODY_LINE_HEIGHT));

        Element::from(QuoteBody { bar, text, children: parts.children })
    }

    fn rule(&self) -> BlockRule {
        BlockRule { children: ChildrenRule::Any, ..BlockRule::default() }
    }
}

/// A quote body: the left bar and the content column it lines up with.
#[derive(PartialEq)]
struct QuoteBody {
    bar: Color,
    text: Element,
    children: Vec<Element>,
}

impl Component for QuoteBody {
    fn render(&self) -> impl IntoElement {
        let content_height = use_state(|| 0_f32);
        let on_content_sized = {
            let mut content_height = content_height;
            EventHandler::new(move |event: Event<SizedEventData>| {
                content_height.set_if_modified(event.area.size.height);
            })
        };

        rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::Flex)
            .child(
                rect()
                    .width(Size::px(BAR_WIDTH))
                    .height(Size::px(content_height()))
                    .background(self.bar)
                    .interactive(false),
            )
            .child(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new(0., 0., 0., TEXT_INDENT - BAR_WIDTH))
                    .spacing(2.)
                    .on_sized(on_content_sized)
                    .child(self.text.clone())
                    .children(self.children.clone()),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{
        BlockId, Document, Editor, EditorView, GraphemeOffset, Inline, InlineText, Marks, Point,
        Registry, Schema,
    };
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::{Theme, ThemeMode};

    const TEXT: BlockType = BlockType::new("text");

    fn element(tag: &str, inlines: Vec<Inline>) -> HtmlElement {
        HtmlElement {
            tag: tag.to_string(),
            attrs: Default::default(),
            inlines,
            children: Vec::new(),
        }
    }

    #[test]
    fn enter_does_not_continue_a_quote() {
        assert!(!Quote::new().rule().is_continuation);
        assert!(!Quote::new().rule().is_void);
    }

    #[test]
    fn a_quote_holds_blocks_inside_it() {
        assert_eq!(Quote::new().rule().children, ChildrenRule::Any);
    }

    #[test]
    fn a_quote_round_trips_through_html() {
        let block = Block::new(BlockId::new(), KIND);
        assert_eq!(Quote::new().html(&block, "a"), "<blockquote>a</blockquote>");

        let runs = vec![Inline::Text(InlineText::new("a", Marks::default()))];
        let data = Quote::new().from_html(&element("blockquote", runs.clone())).unwrap();

        assert_eq!(data.kind, KIND);
        assert_eq!(data.inlines, runs);
    }

    #[test]
    fn a_paragraph_element_is_not_a_quote() {
        assert!(Quote::new().from_html(&element("p", Vec::new())).is_none());
    }

    #[test]
    fn a_quote_draws_a_bar_child_and_aligns_its_nested_block() {
        let registry = Registry::new(vec![Box::new(Quote::new())]);
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "before"),
                BlockData::from_text(KIND, "quoted"),
                BlockData::from_text(TEXT, "child"),
            ]),
            registry.schema(TEXT),
        );
        let child = editor.document().blocks()[2].id();
        editor.place_caret(Point { block_id: child, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = editor.transaction();
            tx.indent_at_selection();
        }
        let (mut runner, _) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (400., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(Theme::new(ThemeMode::Light, &[])));
                runner.provide_root_context(|| State::create(editor.clone()));
            },
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }

        let paragraph_area = |text: &str| {
            runner
                .find(|node, element| {
                    Paragraph::try_downcast(element)
                        .filter(|paragraph| {
                            paragraph
                                .spans
                                .iter()
                                .map(|span| span.text.as_ref())
                                .collect::<String>()
                                == text
                        })
                        .map(|_| node.layout().area)
                })
                .expect(text)
        };
        let quoted = paragraph_area("quoted");
        let child = paragraph_area("child");
        assert!(
            (child.origin.x - quoted.origin.x).abs() < 1.,
            "child starts at {}, quote text at {}",
            child.origin.x,
            quoted.origin.x
        );

        let (bar, bar_color) = runner
            .find(|node, element| {
                Rect::try_downcast(element)
                    .filter(|rect| {
                        node.layout().area.size.width == BAR_WIDTH
                            && rect.style.background.as_color().is_some()
                    })
                    .map(|rect| (node.layout().area, rect.style.background.as_color().unwrap()))
            })
            .expect("quote bar");
        assert!((bar.origin.y - quoted.origin.y).abs() < 1.);
        assert!(
            bar.origin.y + bar.size.height >= child.origin.y + child.size.height - 0.5,
            "bar {bar:?} child {child:?} quoted {quoted:?}"
        );
        assert!(bar.size.height < 100., "bar should cover only the quote, got {bar:?}");
        let bordered = runner.find(|_, element| {
            Rect::try_downcast(element)
                .filter(|rect| rect.style.borders.iter().any(|border| border.fill == bar_color))
                .map(|_| ())
        });
        assert!(bordered.is_none(), "quote still draws a border");
    }

    #[test]
    fn clicking_quote_indent_places_the_caret_in_the_nearest_child() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let registry = Registry::new(vec![Box::new(Quote::new())]);
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(KIND, "quoted"),
                BlockData::from_text(TEXT, "child"),
            ]),
            registry.schema(TEXT),
        );
        let child = editor.document().blocks()[1].id();
        editor.place_caret(Point { block_id: child, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = editor.transaction();
            tx.indent_at_selection();
        }
        let child_id = editor.document().blocks()[0].children()[0].id();

        let state_slot = Rc::new(RefCell::new(None::<State<Editor>>));
        let state_handle = state_slot.clone();
        let (mut runner, _) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (400., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(Theme::new(ThemeMode::Light, &[])));
                runner.provide_root_context(move || {
                    let state = State::create(editor.clone());
                    *state_handle.borrow_mut() = Some(state);
                    state
                });
            },
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let child = runner
            .find(|node, element| {
                Paragraph::try_downcast(element)
                    .filter(|paragraph| {
                        paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                            == "child"
                    })
                    .map(|_| node.layout().area)
            })
            .expect("quote child paragraph");
        let state = (*state_slot.borrow()).expect("editor state");

        runner.click_at((
            (child.origin.x - 8.) as f64,
            (child.origin.y + child.size.height / 2.) as f64,
        ));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret(), Point { block_id: child_id, index: GraphemeOffset::ZERO });
    }

    const PARAGRAPH: BlockType = BlockType::new("paragraph");

    fn rule(kinds: impl IntoIterator<Item = BlockType>) -> Quote {
        Quote::new().with_kinds_convertible_to_quote(kinds)
    }

    fn block_editor(kind: BlockType, text: &str) -> (Editor, BlockId) {
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(kind, text)]),
            Schema::new(PARAGRAPH),
        );
        let block = editor.document().blocks()[0].id();
        let end = editor.block_len(block).unwrap();
        editor.place_caret(Point { block_id: block, index: end }, false);
        (editor, block)
    }

    #[test]
    fn a_quote_marker_turns_an_allowed_block_into_a_quote() {
        let rule = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "> ");

        assert!(rule.on_text(&mut editor, " "));

        let block_data = editor.document().block(block).unwrap();
        assert_eq!(block_data.kind(), KIND);
        assert_eq!(block_data.text_plain(), "");
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn the_quote_rule_keeps_text_after_the_marker_and_moves_the_caret_to_it() {
        let rule = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "> body");
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(2) }, false);

        assert!(rule.on_text(&mut editor, " "));

        let block_data = editor.document().block(block).unwrap();
        assert_eq!(block_data.kind(), KIND);
        assert_eq!(block_data.text_plain(), "body");
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn invalid_quote_markers_and_disallowed_kinds_leave_the_block_unchanged() {
        let rule = rule([PARAGRAPH]);
        for text in ["> > ", " > ", ">>", ">x "] {
            let (mut editor, block) = block_editor(PARAGRAPH, text);
            assert!(!rule.on_text(&mut editor, " "), "text {text:?}");
            assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);
        }

        let (mut editor, block) = block_editor(PARAGRAPH, "> body");
        assert!(!rule.on_text(&mut editor, " "));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);

        let (mut editor, block) = block_editor(BlockType::new("other"), "> ");
        assert!(!rule.on_text(&mut editor, " "));
        assert_eq!(editor.document().block(block).unwrap().kind(), BlockType::new("other"));

        let (mut editor, block) = block_editor(PARAGRAPH, "> ");
        assert!(!rule.on_text(&mut editor, "x"));
        assert!(!Quote::new().on_text(&mut editor, " "));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);
    }
}
