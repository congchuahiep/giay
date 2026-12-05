//! The paragraph block kind: the text block the editor falls back to.

use editor::{BlockPlugin, BlockType};

/// The kind of a paragraph.
pub const KIND: BlockType = BlockType::new("paragraph");

/// A paragraph: text with no marker and no attributes of its own.
pub struct Paragraph;

impl BlockPlugin for Paragraph {
    fn kind(&self) -> BlockType {
        KIND
    }
}
