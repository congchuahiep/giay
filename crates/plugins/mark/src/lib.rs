//! Markdown shortcut markers for inline marks.

pub mod hotkeys;
mod marks;

pub use marks::{BOLD, CODE, ITALIC, STRIKETHROUGH, TextMarks};

use editor::{Editor, GraphemeOffset, MarkType, Plugin, Point, len_graphemes, slice_graphemes};

/// A behavior-only plugin that turns typed markdown markers into inline marks.
pub struct Markdown;

impl Plugin for Markdown {
    fn on_text(&self, editor: &mut Editor, typed: &str) -> bool {
        if editor.is_verbatim_at_caret() {
            return false;
        }

        let caret = editor.caret();
        let Some(text) = editor.block_text(caret.block_id) else {
            return false;
        };
        let prefix = slice_graphemes(&text, GraphemeOffset::ZERO..caret.index);
        let Some(matched) = marker_match(typed, prefix) else {
            return false;
        };

        let marker_len = len_graphemes(matched.marker);
        let open_start = GraphemeOffset::new(len_graphemes(&prefix[..matched.open_byte]));
        let inner_start = open_start + marker_len;
        let close_start = caret.index - marker_len;
        let inner_len = len_graphemes(matched.inner);
        let inner_after = open_start + inner_len;

        {
            let mut tx = editor.transaction();
            tx.remove_range(caret.block_id, close_start..caret.index);
            tx.remove_range(caret.block_id, open_start..inner_start);
            tx.toggle_mark(caret.block_id, open_start..inner_after, matched.mark);
        }
        editor.place_caret(Point { block_id: caret.block_id, index: inner_after }, false);
        true
    }
}

/// One matched marker pair in the text before the caret.
struct MarkerMatch<'a> {
    marker: &'static str,
    mark: MarkType,
    open_byte: usize,
    inner: &'a str,
}

/// Match the marker pair that ends at the caret inside `prefix`.
fn marker_match<'a>(typed: &str, prefix: &'a str) -> Option<MarkerMatch<'a>> {
    let (marker, mark) = match typed {
        "*" if prefix.ends_with("**") => ("**", BOLD),
        "*" if prefix.ends_with('*') => ("*", ITALIC),
        "`" if prefix.ends_with('`') => ("`", CODE),
        "~" if prefix.ends_with("~~") => ("~~", STRIKETHROUGH),
        _ => return None,
    };

    let before_close = prefix.strip_suffix(marker)?;
    let marker_char = marker.chars().next()?;
    if before_close.ends_with(marker_char) {
        return None;
    }

    let open = before_close.rfind(marker)?;
    let after_open = open + marker.len();
    if before_close[..open].ends_with(marker_char)
        || before_close[after_open..].starts_with(marker_char)
    {
        return None;
    }

    let inner = &before_close[after_open..];
    let first = inner.chars().next()?;
    let last = inner.chars().next_back()?;
    if first.is_whitespace() || last.is_whitespace() {
        return None;
    }

    Some(MarkerMatch { marker, mark, open_byte: open, inner })
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{
        BlockData, BlockId, BlockRule, BlockType, Document, Inline, InlineText, Marks, Schema,
    };

    const TEXT: BlockType = BlockType::new("text");
    const VERBATIM: BlockType = BlockType::new("verbatim");

    fn schema() -> Schema {
        let mut schema = Schema::new(TEXT);
        schema.insert(VERBATIM, BlockRule { is_verbatim: true, ..BlockRule::default() });
        schema
    }

    fn block_editor(data: BlockData, caret: GraphemeOffset) -> (Editor, BlockId) {
        let mut editor = Editor::new(Document::from_blocks([data]), schema());
        let block = editor.document().blocks()[0].id();
        editor.place_caret(Point { block_id: block, index: caret }, false);
        (editor, block)
    }

    fn text_editor(kind: BlockType, text: &str, caret: usize) -> (Editor, BlockId) {
        block_editor(BlockData::from_text(kind, text), GraphemeOffset::new(caret))
    }

    fn marks_of(editor: &Editor, block: BlockId, range: std::ops::Range<usize>) -> Marks {
        editor
            .document()
            .block(block)
            .unwrap()
            .common_marks(GraphemeOffset::new(range.start)..GraphemeOffset::new(range.end))
    }

    fn only_marks(mark: MarkType) -> Marks {
        Marks::default().with(mark, true)
    }

    #[test]
    fn marker_pairs_become_marks_without_their_markers() {
        for (text, typed, mark, inner) in [
            ("**bold**", "*", BOLD, "bold"),
            ("*italic*", "*", ITALIC, "italic"),
            ("`code`", "`", CODE, "code"),
            ("~~strike~~", "~", STRIKETHROUGH, "strike"),
        ] {
            let (mut editor, block) = text_editor(TEXT, text, len_graphemes(text));

            assert!(Markdown.on_text(&mut editor, typed), "text {text:?}");

            let block_data = editor.document().block(block).unwrap();
            assert_eq!(block_data.text_plain(), inner, "text {text:?}");
            assert_eq!(marks_of(&editor, block, 0..inner.len()), only_marks(mark));
            assert_eq!(
                editor.caret(),
                Point { block_id: block, index: GraphemeOffset::new(inner.len()) }
            );
        }
    }

    #[test]
    fn markers_use_grapheme_offsets_with_unicode_text() {
        let text = "một **đậm**";
        let (mut editor, block) = text_editor(TEXT, text, len_graphemes(text));

        assert!(Markdown.on_text(&mut editor, "*"));

        assert_eq!(editor.document().block(block).unwrap().text_plain(), "một đậm");
        assert_eq!(marks_of(&editor, block, 0..4), Marks::default());
        assert_eq!(marks_of(&editor, block, 4..7), only_marks(BOLD));
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::new(7) });
    }

    #[test]
    fn inner_text_can_contain_spaces_between_its_edges() {
        let (mut editor, block) = text_editor(TEXT, "**bold text**", 13);

        assert!(Markdown.on_text(&mut editor, "*"));

        assert_eq!(editor.document().block(block).unwrap().text_plain(), "bold text");
        assert_eq!(marks_of(&editor, block, 0..9), only_marks(BOLD));
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::new(9) });
    }

    #[test]
    fn surrounding_text_is_kept_and_the_caret_stays_after_the_marked_text() {
        let (mut editor, block) = text_editor(TEXT, "say **bold** done", 12);

        assert!(Markdown.on_text(&mut editor, "*"));

        let block_data = editor.document().block(block).unwrap();
        assert_eq!(block_data.text_plain(), "say bold done");
        assert_eq!(marks_of(&editor, block, 0..4), Marks::default());
        assert_eq!(marks_of(&editor, block, 4..8), only_marks(BOLD));
        assert_eq!(marks_of(&editor, block, 8..13), Marks::default());
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::new(8) });
    }

    #[test]
    fn other_marks_are_kept_and_toggling_removes_an_existing_mark() {
        let italic = Marks::default().with(ITALIC, true);
        let (mut editor, block) = block_editor(
            BlockData::new(TEXT, vec![Inline::Text(InlineText::new("**bold**", italic.clone()))]),
            GraphemeOffset::new(8),
        );

        assert!(Markdown.on_text(&mut editor, "*"));

        assert_eq!(editor.document().block(block).unwrap().text_plain(), "bold");
        assert_eq!(marks_of(&editor, block, 0..4), italic.with(BOLD, true));

        let bold = only_marks(BOLD);
        let (mut editor, block) = block_editor(
            BlockData::new(TEXT, vec![Inline::Text(InlineText::new("**bold**", bold))]),
            GraphemeOffset::new(8),
        );

        assert!(Markdown.on_text(&mut editor, "*"));

        assert_eq!(editor.document().block(block).unwrap().text_plain(), "bold");
        assert_eq!(marks_of(&editor, block, 0..4), Marks::default());
    }

    #[test]
    fn whitespace_adjacent_markers_do_not_trigger() {
        for (text, caret, typed) in [
            ("* xin chào *", 12, "*"),
            ("** text **", 10, "*"),
            ("` code `", 8, "`"),
            ("~~ strike ~~", 12, "~"),
            ("2 * 3 * 4", 7, "*"),
        ] {
            let (mut editor, block) = text_editor(TEXT, text, caret);

            assert!(!Markdown.on_text(&mut editor, typed), "text {text:?}");
            assert_eq!(editor.document().block(block).unwrap().text_plain(), text);
            assert_eq!(marks_of(&editor, block, 0..caret), Marks::default());
        }
    }

    #[test]
    fn invalid_or_unfinished_markers_leave_the_block_unchanged() {
        for (text, caret, typed) in [
            ("****", 4, "*"),
            ("***", 3, "*"),
            ("**text*", 7, "*"),
            ("plain*", 6, "*"),
            ("~strike~", 8, "~"),
            ("~~~strike~~", 11, "~"),
            ("~~strike~~~", 11, "~"),
            ("``code``", 8, "`"),
            ("```text```", 10, "`"),
            ("**bold**x", 9, "x"),
        ] {
            let (mut editor, block) = text_editor(TEXT, text, caret);

            assert!(!Markdown.on_text(&mut editor, typed), "text {text:?}");
            assert_eq!(editor.document().block(block).unwrap().text_plain(), text);
            assert_eq!(marks_of(&editor, block, 0..caret), Marks::default());
        }
    }

    #[test]
    fn early_closing_star_does_not_start_italic_but_the_next_star_makes_bold() {
        let (mut editor, block) = text_editor(TEXT, "**bold*", 7);

        assert!(!Markdown.on_text(&mut editor, "*"));
        assert_eq!(editor.document().block(block).unwrap().text_plain(), "**bold*");
        assert_eq!(marks_of(&editor, block, 0..7), Marks::default());

        let (mut editor, block) = text_editor(TEXT, "**bold**", 8);

        assert!(Markdown.on_text(&mut editor, "*"));
        assert_eq!(editor.document().block(block).unwrap().text_plain(), "bold");
        assert_eq!(marks_of(&editor, block, 0..4), only_marks(BOLD));
    }

    #[test]
    fn verbatim_blocks_are_left_unchanged() {
        let (mut editor, block) = text_editor(VERBATIM, "**bold**", 8);

        assert!(!Markdown.on_text(&mut editor, "*"));
        assert_eq!(editor.document().block(block).unwrap().text_plain(), "**bold**");
        assert_eq!(marks_of(&editor, block, 0..8), Marks::default());
    }
}
