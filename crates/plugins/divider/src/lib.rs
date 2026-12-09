//! The divider block kind: a horizontal line with no editable text.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, HtmlElement,
    Plugin,
};
use freya::prelude::*;

/// The kind of a divider.
pub const KIND: BlockType = BlockType::new("divider");

/// A divider: a line with no editable text.
pub struct Divider;

impl Plugin for Divider {
    fn block(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Divider {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "hr").then(|| BlockData {
            kind: KIND,
            attrs: BlockAttrs::default(),
            inlines: Vec::new(),
        })
    }

    fn html(&self, _block: &Block, _inner: &str) -> String {
        "<hr>".to_string()
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let line = parts.theme.color(ColorRole::Border);

        Element::from(
            rect()
                .width(Size::fill())
                .height(Size::px(28.))
                .child(
                    rect()
                        .position(Position::new_absolute().top(13.))
                        .width(Size::fill())
                        .height(Size::px(2.))
                        .background(line),
                )
                .child(parts.text.color(Color::TRANSPARENT)),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_void: true, ..BlockRule::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::BlockId;

    #[test]
    fn a_divider_is_a_void_block() {
        assert!(Divider.rule().is_void);
    }

    #[test]
    fn a_divider_round_trips_through_html() {
        assert_eq!(Divider.html(&Block::new(BlockId::new(0), KIND), ""), "<hr>");

        let element =
            HtmlElement { tag: "hr".to_string(), attrs: Default::default(), inlines: Vec::new() };
        let block = Divider.from_html(&element).unwrap();

        assert_eq!(block.kind, KIND);
        assert!(block.inlines.is_empty());
    }
}
