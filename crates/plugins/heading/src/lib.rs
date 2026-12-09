//! The heading block kind.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockType, HtmlElement, Plugin,
};
use freya::prelude::*;

/// The kind of a heading.
pub const KIND: BlockType = BlockType::new("heading");

/// The attribute a heading stores its level in.
pub const LEVEL: &str = "level";

/// A heading: text at the size its level picks, in bold.
pub struct Heading;

impl Plugin for Heading {
    fn block(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Heading {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        let level = element.tag.strip_prefix('h')?.parse().ok()?;
        (1..=6).contains(&level).then(|| BlockData {
            kind: KIND,
            attrs: BlockAttrs::from_number(LEVEL, level),
            inlines: element.inlines.clone(),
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

        Element::from(
            parts
                .text
                .font_size(font_size(level))
                .font_weight(FontWeight::BOLD)
                .margin(margin(level)),
        )
    }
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

    #[test]
    fn the_level_picks_the_font_size() {
        assert_eq!(font_size(1), 36.0);
        assert_eq!(font_size(2), 28.0);
        assert_eq!(font_size(3), 20.0);
        assert_eq!(font_size(9), 16.0);
    }
}
