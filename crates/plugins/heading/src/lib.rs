//! The heading block kind.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockType, Editor, GraphemeOffset,
    HtmlElement, Inline, Plugin, Point,
};
use freya::prelude::*;
use theme::ThemeColor;

/// The kind of a heading.
pub const KIND: BlockType = BlockType::new("heading");

/// The attribute a heading stores its level in.
pub const LEVEL: &str = "level";

/// A heading: text at the size its level picks, in bold.
pub struct Heading {
    convertible_kinds: Vec<BlockType>,
}

impl Heading {
    /// A heading plugin whose text rule converts no block kinds.
    pub fn new() -> Self {
        Self { convertible_kinds: Vec::new() }
    }

    /// The same plugin, allowing its text rule to turn blocks of `kinds` into
    /// headings.
    pub fn with_kinds_convertible_to_heading(
        mut self,
        kinds: impl IntoIterator<Item = BlockType>,
    ) -> Self {
        self.convertible_kinds = kinds.into_iter().collect();
        self
    }
}

impl Plugin for Heading {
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
        if !(2..=7).contains(&caret.index.get()) {
            return false;
        }
        let Some(block) = editor.block_at_caret() else {
            return false;
        };
        let Some(hashes) = marker_hashes(block) else {
            return false;
        };
        if caret.index != GraphemeOffset::new(hashes + 1) {
            return false;
        }

        let block = caret.block_id;
        {
            let mut tx = editor.transaction();
            tx.set_block_kind(block, KIND, BlockAttrs::from_number(LEVEL, hashes as i64));
            tx.remove_range(block, GraphemeOffset::ZERO..GraphemeOffset::new(hashes + 1));
        }
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::ZERO }, false);
        true
    }
}

impl BlockPlugin for Heading {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        let level = element.tag.strip_prefix('h')?.parse().ok()?;
        (1..=6).contains(&level).then(|| {
            BlockData::new(KIND, element.inlines.clone())
                .with_attrs(BlockAttrs::from_number(LEVEL, level))
        })
    }

    fn html(&self, block: &Block, inner: &str) -> String {
        let level = block.attrs().number(LEVEL).unwrap_or(1).clamp(1, 6);
        format!("<h{level}>{inner}</h{level}>")
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let level = parts.block.attrs().number(LEVEL).unwrap_or(1);
        let placeholder = parts.block.is_empty().then(|| {
            paragraph()
                .position(Position::new_absolute().top(margin(level).top()).left(0.))
                .width(Size::fill())
                .font_size(font_size(level))
                .font_weight(FontWeight::BOLD)
                .spans_iter(
                    [Span::new(format!("Heading {level}"))
                        .color(parts.theme.color(ThemeColor::TextSecondary))]
                    .into_iter(),
                )
                .into_element()
        });

        let text = parts
            .text
            .font_size(font_size(level))
            .font_weight(FontWeight::BOLD)
            .margin(margin(level));
        match placeholder {
            Some(placeholder) => Element::from(
                rect().width(Size::fill()).child(placeholder).child(Element::from(text)),
            ),
            None => Element::from(text),
        }
    }
}

/// The number of leading `#` characters when the block starts with 1 to 6 of
/// them followed by a space.
fn marker_hashes(block: &Block) -> Option<usize> {
    let mut hashes = 0;
    for inline in block.inlines() {
        let Inline::Text(inline) = inline else {
            return None;
        };
        for character in inline.text.chars() {
            if character == '#' && hashes < 6 {
                hashes += 1;
                continue;
            }
            if character == ' ' && hashes > 0 {
                return Some(hashes);
            }
            return None;
        }
    }
    None
}

fn margin(level: i64) -> Gaps {
    match level {
        1 => Gaps::new(24., 0., 4., 0.),
        2 => Gaps::new(16., 0., 4., 0.),
        3 => Gaps::new(8., 0., 4., 0.),
        _ => Gaps::new(4., 0., 2., 0.),
    }
}

/// The font size a heading of `level` is drawn at.
fn font_size(level: i64) -> f32 {
    match level {
        1 => 36.0,
        2 => 28.0,
        3 => 20.0,
        _ => 16.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{
        BlockData, BlockId, Document, EditorView, GraphemeOffset, Point, Registry, Schema,
    };
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::{Theme, ThemeMode};

    const PARAGRAPH: BlockType = BlockType::new("paragraph");
    const LIST: BlockType = BlockType::new("list");

    fn launch(editor: Editor) -> TestingRunner {
        let registry = Registry::new(vec![Box::new(Heading::new())]);
        TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(Theme::new(ThemeMode::Light, &[])));
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        )
        .0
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

    #[test]
    fn an_empty_heading_shows_its_placeholder() {
        let editor = Editor::new(
            Document::from_blocks([
                BlockData::new(KIND, Vec::new()).with_attrs(BlockAttrs::from_number(LEVEL, 2))
            ]),
            Schema::new(KIND),
        );
        let mut runner = launch(editor);
        sync(&mut runner);

        assert!(paragraph_area(&runner, "Heading 2").is_some());
    }

    #[test]
    fn a_heading_with_text_does_not_show_its_placeholder() {
        let editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(KIND, "hello").with_attrs(BlockAttrs::from_number(LEVEL, 1))
            ]),
            Schema::new(KIND),
        );
        let mut runner = launch(editor);
        sync(&mut runner);

        assert!(paragraph_area(&runner, "Heading 1").is_none());
        assert!(paragraph_area(&runner, "hello").is_some());
    }

    fn rule(kinds: impl IntoIterator<Item = BlockType>) -> Heading {
        Heading::new().with_kinds_convertible_to_heading(kinds)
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
    fn the_level_picks_the_font_size() {
        assert_eq!(font_size(1), 36.0);
        assert_eq!(font_size(2), 28.0);
        assert_eq!(font_size(3), 20.0);
        assert_eq!(font_size(9), 16.0);
    }

    #[test]
    fn hash_markers_convert_allowed_blocks_into_headings() {
        let heading = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "# ");

        assert!(heading.on_text(&mut editor, " "));

        let block = editor.document().block(block).unwrap();
        assert_eq!(block.kind(), KIND);
        assert_eq!(block.attrs().number(LEVEL), Some(1));
        assert_eq!(block.text_plain(), "");
        assert_eq!(editor.caret(), Point { block_id: block.id(), index: GraphemeOffset::ZERO });

        let heading = rule([LIST]);
        let (mut editor, block) = block_editor(LIST, "### ");

        assert!(heading.on_text(&mut editor, " "));

        let block = editor.document().block(block).unwrap();
        assert_eq!(block.kind(), KIND);
        assert_eq!(block.attrs().number(LEVEL), Some(3));
        assert_eq!(block.text_plain(), "");
    }

    #[test]
    fn the_rule_keeps_text_after_the_marker_and_moves_the_caret_to_it() {
        let heading = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "# body");
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(2) }, false);

        assert!(heading.on_text(&mut editor, " "));

        let block = editor.document().block(block).unwrap();
        assert_eq!(block.kind(), KIND);
        assert_eq!(block.text_plain(), "body");
        assert_eq!(editor.caret(), Point { block_id: block.id(), index: GraphemeOffset::ZERO });
    }

    #[test]
    fn the_rule_only_fires_when_the_marker_ends_at_the_caret() {
        let heading = rule([PARAGRAPH]);
        let (mut editor, _) = block_editor(PARAGRAPH, "# body");

        assert!(!heading.on_text(&mut editor, " "));
        assert_eq!(editor.document().blocks()[0].kind(), PARAGRAPH);
    }

    #[test]
    fn disallowed_kinds_and_invalid_markers_leave_the_block_unchanged() {
        let heading = rule([PARAGRAPH]);
        let (mut editor, _) = block_editor(BlockType::new("other"), "# ");
        assert!(!heading.on_text(&mut editor, " "));
        assert_eq!(editor.document().blocks()[0].kind(), BlockType::new("other"));

        for text in ["####### ", " # ", "#x"] {
            let (mut editor, _) = block_editor(PARAGRAPH, text);
            assert!(!heading.on_text(&mut editor, " "), "text {text:?}");
            assert_eq!(editor.document().blocks()[0].kind(), PARAGRAPH);
        }

        let (mut editor, _) = block_editor(PARAGRAPH, "# ");
        assert!(!heading.on_text(&mut editor, "x"));

        let (mut editor, _) = block_editor(PARAGRAPH, "# ");
        assert!(!Heading::new().on_text(&mut editor, " "));
    }
}
