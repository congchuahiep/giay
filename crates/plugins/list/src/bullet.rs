//! The bullet list item: text with a dot.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, HtmlElement,
    Plugin,
};
use freya::prelude::*;

use crate::html::{data_checked, in_ordered_list};
use crate::layout::item;

/// The kind of a bullet item.
pub const BULLET: BlockType = BlockType::new("bullet");

/// A bullet item: text with a dot.
pub struct Bullet;

impl Plugin for Bullet {
    fn block(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Bullet {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "li" && data_checked(element).is_none() && !in_ordered_list(element)).then(
            || BlockData {
                kind: BULLET,
                attrs: BlockAttrs::default(),
                inlines: element.inlines.clone(),
            },
        )
    }

    fn html(&self, _block: &Block, inner: &str) -> String {
        format!("<ul><li>{inner}</li></ul>")
    }

    fn kind(&self) -> BlockType {
        BULLET
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let marker = dot(parts.theme);

        item(parts, marker)
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_continuation: true, ..BlockRule::default() }
    }
}

/// The dot a bullet item draws in its marker column.
fn dot(theme: &Theme) -> Element {
    Element::from(label().color(theme.color(ColorRole::TextSecondary)).font_size(16.).text("•"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::DATA_CHECKED;
    use editor::BlockId;

    fn element(tag: &str, attrs: &[(&str, &str)]) -> HtmlElement {
        HtmlElement {
            tag: tag.to_string(),
            attrs: attrs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect(),
            inlines: Vec::new(),
        }
    }

    #[test]
    fn a_list_item_outside_an_ordered_list_is_a_bullet() {
        let bullet = element("li", &[("ordered", "false")]);
        let numbered = element("li", &[("ordered", "true")]);
        let task = element("li", &[("ordered", "false"), (DATA_CHECKED, "true")]);

        assert_eq!(Bullet.from_html(&bullet).map(|data| data.kind), Some(BULLET));
        assert!(Bullet.from_html(&numbered).is_none());
        assert!(Bullet.from_html(&task).is_none());
    }

    #[test]
    fn a_bullet_item_is_written_as_an_unordered_list() {
        let block = Block::new(BlockId::new(0), BULLET);

        assert_eq!(Bullet.html(&block, "a"), "<ul><li>a</li></ul>");
    }
}
