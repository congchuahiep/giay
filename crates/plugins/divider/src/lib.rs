//! The divider block kind: a horizontal line with no editable text.

use editor::{
    Block, BlockAttrs, BlockData, BlockId, BlockParts, BlockPlugin, BlockRule, BlockType, Editor,
    GraphemeOffset, HtmlElement, Plugin, Point, block_selection_fill, focus_ring,
};
use freya::prelude::*;
use theme::ThemeColor;

/// The kind of a divider.
pub const KIND: BlockType = BlockType::new("divider");

/// A divider: a line with no editable text.
pub struct Divider {
    convertible_kinds: Vec<BlockType>,
}

impl Divider {
    /// A divider plugin whose text rule converts no block kinds.
    pub fn new() -> Self {
        Self { convertible_kinds: Vec::new() }
    }

    /// The same plugin, allowing blocks of `kinds` to turn into dividers.
    pub fn with_kinds_convertible_to_divider(
        mut self,
        kinds: impl IntoIterator<Item = BlockType>,
    ) -> Self {
        self.convertible_kinds = kinds.into_iter().collect();
        self
    }
}

impl Plugin for Divider {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }

    fn on_text(&self, editor: &mut Editor, typed: &str) -> bool {
        if typed != "-" {
            return false;
        }
        let Some(kind) = editor.block_kind_at_caret() else {
            return false;
        };
        if !self.convertible_kinds.contains(&kind) {
            return false;
        }
        let caret = editor.caret();
        if caret.index != GraphemeOffset::new(3) {
            return false;
        }
        let Some(block) = editor.block_at_caret() else {
            return false;
        };
        if block.text() != "---" {
            return false;
        }

        let block_id = caret.block_id;
        let paragraph = Block::new(BlockId::new(), editor.default_kind());
        let paragraph_id = paragraph.id();
        {
            let mut tx = editor.transaction();
            tx.set_block_kind(block_id, KIND, BlockAttrs::default());
            tx.remove_range(block_id, GraphemeOffset::ZERO..GraphemeOffset::new(3));
            tx.insert_blocks_after(block_id, [paragraph]);
        }
        editor.place_caret(Point { block_id: paragraph_id, index: GraphemeOffset::ZERO }, false);
        true
    }
}

impl BlockPlugin for Divider {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "hr").then(|| BlockData::new(KIND, Vec::new()))
    }

    fn html(&self, _block: &Block, _inner: &str) -> String {
        "<hr>".to_string()
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let line = parts.theme.color(ThemeColor::Border);

        Element::from(
            rect()
                .width(Size::fill())
                .height(Size::px(16.))
                .child(
                    rect()
                        .position(Position::new_absolute().top(7.))
                        .width(Size::fill())
                        .height(Size::px(2.))
                        .background(line),
                )
                .child(parts.text.color(Color::TRANSPARENT))
                .maybe_child(
                    parts
                        .is_block_selected
                        .then(|| block_selection_fill(parts.theme, parts.content_size))
                        .flatten(),
                )
                .maybe_child(
                    parts.is_caret_focused.then(|| focus_ring(parts.theme, parts.content_size)),
                ),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_void: true, ..BlockRule::default() }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use editor::{
        BlockData, BlockId, BlockPlugin, BlockType, Document, Editor, EditorView, GraphemeOffset,
        Key, NamedKey, Plugin, Point, Registry, Schema,
    };
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::{Theme, ThemeColor, ThemeMode};

    /// The kind the editor falls back to.
    const TEXT: BlockType = BlockType::new("text");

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

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn paragraph_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Paragraph::try_downcast(element)
                .filter(|paragraph| {
                    paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                        == text
                })
                .map(|_| node.layout().area)
        })
    }

    fn line_color(runner: &TestingRunner) -> Option<Color> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|_| node.layout().area.size.height == 2.)
                .and_then(|rect| rect.style.background.as_color())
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
    fn a_divider_is_a_void_block() {
        assert!(Divider::new().rule().is_void);
    }

    fn test_theme() -> Theme {
        Theme::new(
            ThemeMode::Light,
            &[
                (ThemeColor::BgHighlight, Color::from_rgb(40, 80, 120)),
                (ThemeColor::Border, Color::from_rgb(120, 120, 120)),
                (ThemeColor::Focus, Color::from_rgb(35, 131, 226)),
            ],
        )
    }

    #[test]
    fn a_focused_divider_is_selected_as_a_block_and_keeps_its_caret_hidden() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Divider::new())]);
        let editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "before"),
                BlockData::new(KIND, Vec::new()),
                BlockData::from_text(TEXT, "after"),
            ]),
            registry.schema(TEXT),
        );
        let divider_id = editor.document().blocks()[1].id();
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
        let border = theme.color(ThemeColor::Border);
        drop(theme);
        assert_eq!(line_color(&runner), Some(border));
        assert!(selection_fill_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_none());

        let divider_box = runner
            .find(|node, element| {
                Rect::try_downcast(element)
                    .filter(|_| node.layout().area.size.height == 16.)
                    .map(|_| node.layout().area)
            })
            .expect("divider box");
        runner.click_at((
            (divider_box.origin.x + divider_box.size.width / 2.) as f64,
            (divider_box.origin.y + divider_box.size.height / 2.) as f64,
        ));
        sync(&mut runner);
        assert_eq!(state.read().caret().block_id, divider_id);
        assert!(selection_fill_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_some());

        let before = paragraph_area(&runner, "before").expect("before paragraph");
        runner.click_at((
            (before.origin.x + before.size.width / 2.) as f64,
            (before.origin.y + before.size.height / 2.) as f64,
        ));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);

        assert_eq!(state.read().caret().block_id, divider_id);
        assert_eq!(line_color(&runner), Some(border));
        assert!(selection_fill_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_some());
        let cursor = runner.find(|_, element| {
            Paragraph::try_downcast(element)
                .filter(|paragraph| paragraph.spans.is_empty())
                .map(|paragraph| paragraph.cursor_style_data.color)
        });
        assert_eq!(cursor, Some(Color::TRANSPARENT));

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        assert_ne!(state.read().caret().block_id, divider_id);
        assert_eq!(line_color(&runner), Some(border));
        assert!(selection_fill_area(&runner, highlight).is_none());
        assert!(focus_ring_area(&runner, primary).is_none());

        let after_id = state.read().document().blocks()[2].id();
        {
            let mut editor = state.write();
            editor.place_caret(Point { block_id: divider_id, index: GraphemeOffset::ZERO }, false);
            editor.place_caret(Point { block_id: after_id, index: GraphemeOffset::ZERO }, true);
        }
        sync(&mut runner);
        assert!(selection_fill_area(&runner, highlight).is_some());
        assert!(focus_ring_area(&runner, primary).is_none());
    }

    #[test]
    fn a_divider_round_trips_through_html() {
        assert_eq!(Divider::new().html(&Block::new(BlockId::new(), KIND), ""), "<hr>");

        let element = HtmlElement {
            tag: "hr".to_string(),
            attrs: Default::default(),
            inlines: Vec::new(),
            children: Vec::new(),
        };
        let block = Divider::new().from_html(&element).unwrap();

        assert_eq!(block.kind, KIND);
        assert!(block.inlines.is_empty());
    }

    const PARAGRAPH: BlockType = BlockType::new("paragraph");

    fn rule(kinds: impl IntoIterator<Item = BlockType>) -> Divider {
        Divider::new().with_kinds_convertible_to_divider(kinds)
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
    fn three_dashes_turn_an_allowed_block_into_a_divider_and_a_paragraph_below() {
        let rule = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "---");

        assert!(rule.on_text(&mut editor, "-"));

        let blocks = editor.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].id(), block);
        assert_eq!(blocks[0].kind(), KIND);
        assert!(blocks[0].inlines().is_empty());
        assert_eq!(blocks[1].kind(), PARAGRAPH);
        assert_eq!(editor.caret(), Point { block_id: blocks[1].id(), index: GraphemeOffset::ZERO });
    }

    #[test]
    fn only_exact_three_dashes_convert_to_a_divider() {
        let rule = rule([PARAGRAPH]);
        for text in ["--", "----", "--- body", " ---", "---x"] {
            let (mut editor, block) = block_editor(PARAGRAPH, text);
            assert!(!rule.on_text(&mut editor, "-"), "text {text:?}");
            let blocks = editor.document().blocks();
            assert_eq!(blocks.len(), 1);
            assert_eq!(blocks[0].kind(), PARAGRAPH);
            assert_eq!(editor.document().block(block).unwrap().text_plain(), text);
        }

        let (mut editor, block) = block_editor(PARAGRAPH, "---");
        assert!(!rule.on_text(&mut editor, "x"));
        assert_eq!(editor.document().blocks().len(), 1);
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);
    }

    #[test]
    fn a_disabled_or_invalid_divider_rule_leaves_the_block_unchanged() {
        let rule = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(BlockType::new("other"), "---");
        assert!(!rule.on_text(&mut editor, "-"));
        assert_eq!(editor.document().block(block).unwrap().kind(), BlockType::new("other"));

        let (mut editor, block) = block_editor(PARAGRAPH, "---");
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(2) }, false);
        assert!(!rule.on_text(&mut editor, "-"));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);

        let (mut editor, block) = block_editor(PARAGRAPH, "---");
        assert!(!Divider::new().on_text(&mut editor, "-"));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);
    }
}
