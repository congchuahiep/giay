//! List markers typed at the start of an allowed block.

use editor::{Block, BlockAttrs, BlockType, Editor, GraphemeOffset, Plugin, Point};

use crate::{BULLET, CHECKED, NUMBERED, TASK};

/// The marker text of each list kind, with the attributes it gives a new item.
#[derive(Clone, Copy)]
enum Marker {
    Bullet,
    Numbered,
    Task,
}

impl Marker {
    fn attrs(self) -> BlockAttrs {
        match self {
            Self::Task => BlockAttrs::from_flag(CHECKED, false),
            Self::Bullet | Self::Numbered => BlockAttrs::default(),
        }
    }

    fn kind(self) -> BlockType {
        match self {
            Self::Bullet => BULLET,
            Self::Numbered => NUMBERED,
            Self::Task => TASK,
        }
    }

    fn parse(block: &Block) -> Option<(Self, usize)> {
        let text = block.text();
        if text.starts_with("- ") || text.starts_with("* ") {
            return Some((Self::Bullet, 2));
        }
        if text.starts_with("[ ] ") {
            return Some((Self::Task, 4));
        }

        let digits = text.bytes().take_while(|byte| byte.is_ascii_digit()).count();
        if digits > 0 && text[digits..].starts_with(". ") {
            return Some((Self::Numbered, digits + 2));
        }
        None
    }
}

/// Turns a leading list marker into the matching list kind in allowed blocks.
pub struct ListMarkers {
    convertible_kinds: Vec<BlockType>,
}

impl ListMarkers {
    /// A list marker rule that converts no block kinds.
    pub fn new() -> Self {
        Self { convertible_kinds: Vec::new() }
    }

    /// The same rule, allowing blocks of `kinds` to turn into list items.
    pub fn with_kinds_convertible_to_list(
        mut self,
        kinds: impl IntoIterator<Item = BlockType>,
    ) -> Self {
        self.convertible_kinds = kinds.into_iter().collect();
        self
    }
}

impl Plugin for ListMarkers {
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
        let Some(block) = editor.block_at_caret() else {
            return false;
        };
        let Some((marker, length)) = Marker::parse(block) else {
            return false;
        };
        if caret.index != GraphemeOffset::new(length) {
            return false;
        }

        let block_id = caret.block_id;
        {
            let mut tx = editor.transaction();
            tx.set_block_kind(block_id, marker.kind(), marker.attrs());
            tx.remove_range(block_id, GraphemeOffset::ZERO..GraphemeOffset::new(length));
        }
        editor.place_caret(Point { block_id, index: GraphemeOffset::ZERO }, false);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockData, BlockId, Document, Schema};

    const PARAGRAPH: BlockType = BlockType::new("paragraph");

    fn rule(kinds: impl IntoIterator<Item = BlockType>) -> ListMarkers {
        ListMarkers::new().with_kinds_convertible_to_list(kinds)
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
    fn markers_convert_allowed_blocks_into_list_items() {
        let rule = rule([PARAGRAPH]);
        for (marker, kind) in [("- ", BULLET), ("* ", BULLET), ("1. ", NUMBERED)] {
            let (mut editor, block) = block_editor(PARAGRAPH, marker);

            assert!(rule.on_text(&mut editor, " "));

            let block_data = editor.document().block(block).unwrap();
            assert_eq!(block_data.kind(), kind, "marker {marker:?}");
            assert_eq!(block_data.text_plain(), "");
            assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::ZERO });
        }

        let (mut editor, block) = block_editor(PARAGRAPH, "[ ] ");
        assert!(rule.on_text(&mut editor, " "));
        let block_data = editor.document().block(block).unwrap();
        assert_eq!(block_data.kind(), TASK);
        assert_eq!(block_data.attrs().flag(CHECKED), Some(false));
        assert_eq!(block_data.text_plain(), "");
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn the_rule_keeps_text_after_the_marker_and_moves_the_caret_to_it() {
        let rule = rule([PARAGRAPH]);
        let (mut editor, block) = block_editor(PARAGRAPH, "- body");
        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(2) }, false);

        assert!(rule.on_text(&mut editor, " "));

        let block_data = editor.document().block(block).unwrap();
        assert_eq!(block_data.kind(), BULLET);
        assert_eq!(block_data.text_plain(), "body");
        assert_eq!(editor.caret(), Point { block_id: block, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn invalid_markers_and_disallowed_kinds_leave_the_block_unchanged() {
        let rule = rule([PARAGRAPH]);
        for text in ["+ ", "-x ", " - ", "1) ", "[] ", "[x] "] {
            let (mut editor, block) = block_editor(PARAGRAPH, text);
            assert!(!rule.on_text(&mut editor, " "), "text {text:?}");
            assert_eq!(editor.document().block(block).unwrap().text_plain(), text);
        }

        let (mut editor, block) = block_editor(PARAGRAPH, "- body");
        assert!(!rule.on_text(&mut editor, " "));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);

        let (mut editor, block) = block_editor(BlockType::new("other"), "- ");
        assert!(!rule.on_text(&mut editor, " "));
        assert_eq!(editor.document().block(block).unwrap().kind(), BlockType::new("other"));

        let (mut editor, block) = block_editor(PARAGRAPH, "- ");
        assert!(!rule.on_text(&mut editor, "x"));
        assert!(!ListMarkers::new().on_text(&mut editor, " "));
        assert_eq!(editor.document().block(block).unwrap().kind(), PARAGRAPH);
    }
}
