//! The heading block kind.

use editor::{Block, BlockPlugin, BlockStyle, BlockType, DocumentEditor};

/// The kind of a heading.
pub const KIND: BlockType = BlockType::new("heading");

/// The attribute a heading stores its level in.
pub const LEVEL: &str = "level";

/// A heading: text at the size its level picks, in bold.
pub struct Heading;

impl BlockPlugin for Heading {
    fn kind(&self) -> BlockType {
        KIND
    }

    fn style(&self, _editor: &DocumentEditor, block: &Block) -> BlockStyle {
        let font_size = match block.attrs().number(LEVEL).unwrap_or(1) {
            1 => 30.0,
            2 => 24.0,
            3 => 19.0,
            _ => 16.0,
        };

        BlockStyle {
            font_size,
            is_heading: true,
            marker: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockAttrs, BlockId, Document, Schema};

    fn editor() -> DocumentEditor {
        DocumentEditor::new(Document::new(KIND), Schema::new(KIND))
    }

    fn block(level: i64) -> Block {
        let mut block = Block::new(BlockId::new(0), KIND);
        block.set_attrs(BlockAttrs::default().with_number(LEVEL, level));
        block
    }

    #[test]
    fn the_level_picks_the_font_size() {
        let editor = editor();

        assert_eq!(Heading.style(&editor, &block(1)).font_size, 30.0);
        assert_eq!(Heading.style(&editor, &block(2)).font_size, 24.0);
        assert_eq!(Heading.style(&editor, &block(9)).font_size, 16.0);
    }

    #[test]
    fn a_heading_without_a_level_is_a_first_level_one() {
        let editor = editor();
        let block = Block::new(BlockId::new(0), KIND);

        assert_eq!(Heading.style(&editor, &block).font_size, 30.0);
    }
}
