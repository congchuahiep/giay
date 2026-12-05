//! The list block kind.

use editor::{Block, BlockPlugin, BlockRule, BlockStyle, BlockType, DocumentEditor};

/// The kind of a list item.
pub const KIND: BlockType = BlockType::new("list");

/// The attribute a list item stores whether it is ordered in.
pub const ORDERED: &str = "ordered";

/// A list item: text with a marker, numbered when it is ordered.
pub struct List;

impl BlockPlugin for List {
    fn kind(&self) -> BlockType {
        KIND
    }

    fn rule(&self) -> BlockRule {
        BlockRule {
            is_continuation: true,
        }
    }

    fn style(&self, editor: &DocumentEditor, block: &Block) -> BlockStyle {
        let marker = if is_ordered(block) {
            format!("{}.", number(editor, block))
        } else {
            "•".to_string()
        };

        BlockStyle {
            font_size: 16.0,
            is_heading: false,
            marker: Some(marker),
        }
    }
}

/// The number `block` shows, counted back over the ordered items above it.
fn number(editor: &DocumentEditor, block: &Block) -> usize {
    let doc = editor.doc();
    let Some(index) = doc.index_of(block.id()) else {
        return 1;
    };

    doc.blocks()[..=index]
        .iter()
        .rev()
        .take_while(|block| is_ordered(block))
        .count()
}

/// Whether `block` is an ordered item of this kind.
fn is_ordered(block: &Block) -> bool {
    block.kind() == KIND && block.attrs().flag(ORDERED).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockAttrs, Document, Schema};

    fn editor(blocks: &[(BlockType, BlockAttrs, &str)]) -> DocumentEditor {
        DocumentEditor::new(
            Document::from_blocks(
                blocks
                    .iter()
                    .map(|(kind, attrs, text)| (*kind, attrs.clone(), text.to_string())),
            ),
            Schema::new(KIND),
        )
    }

    fn ordered(ordered: bool) -> BlockAttrs {
        BlockAttrs::default().with_flag(ORDERED, ordered)
    }

    #[test]
    fn a_bulleted_item_gets_a_bullet() {
        let editor = editor(&[(KIND, ordered(false), "one")]);
        let block = editor.doc().blocks()[0].clone();

        assert_eq!(List.style(&editor, &block).marker.as_deref(), Some("•"));
    }

    #[test]
    fn an_ordered_item_is_numbered_inside_its_own_run() {
        let editor = editor(&[
            (KIND, ordered(true), "one"),
            (KIND, ordered(true), "two"),
            (BlockType::new("text"), BlockAttrs::default(), "break"),
            (KIND, ordered(true), "one again"),
        ]);

        let marker = |index: usize| {
            let block = editor.doc().blocks()[index].clone();
            List.style(&editor, &block).marker
        };

        assert_eq!(marker(0).as_deref(), Some("1."));
        assert_eq!(marker(1).as_deref(), Some("2."));
        assert_eq!(marker(3).as_deref(), Some("1."));
    }
}
