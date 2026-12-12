//! The paragraph block kind: the text block the editor falls back to.

use editor::{BlockPlugin, BlockType, Plugin};

/// The kind of a paragraph.
pub const KIND: BlockType = BlockType::new("paragraph");

/// A paragraph: text with no marker and no attributes of its own.
pub struct Paragraph;

impl Plugin for Paragraph {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Paragraph {
    fn kind(&self) -> BlockType {
        KIND
    }
}
