//! The numbered list item: text with its number in the run above it.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, Editor,
    HtmlElement, Plugin,
};
use freya::prelude::*;

use crate::html::{data_checked, in_ordered_list};
use crate::layout::item;

/// The kind of a numbered item.
pub const NUMBERED: BlockType = BlockType::new("numbered");

/// A numbered item: text with its number in the run above it.
pub struct Numbered;

impl Plugin for Numbered {
    fn block(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Numbered {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "li" && data_checked(element).is_none() && in_ordered_list(element)).then(
            || BlockData {
                kind: NUMBERED,
                attrs: BlockAttrs::default(),
                inlines: element.inlines.clone(),
            },
        )
    }

    fn html(&self, _block: &Block, inner: &str) -> String {
        format!("<ol><li>{inner}</li></ol>")
    }

    fn kind(&self) -> BlockType {
        NUMBERED
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let number = number(&parts.state.read(), parts.block);
        let marker = Element::from(
            label()
                .color(parts.theme.color(ColorRole::TextSecondary))
                .font_size(16.)
                .text(format!("{number}.")),
        );

        item(parts, marker)
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_continuation: true, ..BlockRule::default() }
    }
}

/// The number `block` shows, counted back over the numbered items above it.
fn number(editor: &Editor, block: &Block) -> usize {
    let doc = editor.document();
    let Some(index) = doc.block_index(block.id()) else {
        return 1;
    };

    doc.blocks()[..=index].iter().rev().take_while(|block| block.kind() == NUMBERED).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BULLET;
    use crate::html::DATA_CHECKED;
    use editor::{BlockId, Document, Schema};

    /// The kind the editor falls back to.
    const TEXT: BlockType = BlockType::new("text");

    fn editor(blocks: &[(BlockType, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(
                blocks.iter().map(|(kind, text)| (*kind, BlockAttrs::default(), text.to_string())),
            ),
            Schema::new(TEXT),
        )
    }

    fn element(tag: &str, attrs: &[(&str, &str)]) -> HtmlElement {
        HtmlElement {
            tag: tag.to_string(),
            attrs: attrs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect(),
            inlines: Vec::new(),
        }
    }

    #[test]
    fn a_list_item_inside_an_ordered_list_is_numbered() {
        let numbered = element("li", &[("ordered", "true")]);
        let bullet = element("li", &[("ordered", "false")]);
        let task = element("li", &[("ordered", "true"), (DATA_CHECKED, "true")]);

        assert_eq!(Numbered.from_html(&numbered).map(|data| data.kind), Some(NUMBERED));
        assert!(Numbered.from_html(&bullet).is_none());
        assert!(Numbered.from_html(&task).is_none());
    }

    #[test]
    fn a_numbered_item_is_written_as_an_ordered_list() {
        let block = Block::new(BlockId::new(0), NUMBERED);

        assert_eq!(Numbered.html(&block, "a"), "<ol><li>a</li></ol>");
    }

    #[test]
    fn a_numbered_item_is_numbered_inside_its_own_run() {
        let editor = editor(&[
            (NUMBERED, "one"),
            (NUMBERED, "two"),
            (BULLET, "break"),
            (NUMBERED, "one again"),
        ]);

        let number_at = |index: usize| number(&editor, &editor.document().blocks()[index]);

        assert_eq!(number_at(0), 1);
        assert_eq!(number_at(1), 2);
        assert_eq!(number_at(3), 1);
    }
}
