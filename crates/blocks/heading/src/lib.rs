//! The heading block kind.

use editor::{BlockChrome, BlockPlugin, BlockType};
use freya::prelude::*;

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

    fn render(&self, chrome: BlockChrome<'_>) -> Element {
        let level = chrome.block.attrs().number(LEVEL).unwrap_or(1);

        Element::from(
            chrome
                .text
                .font_size(font_size(level))
                .font_weight(FontWeight::BOLD),
        )
    }
}

/// The font size a heading of `level` is drawn at.
fn font_size(level: i64) -> f32 {
    match level {
        1 => 30.0,
        2 => 24.0,
        3 => 19.0,
        _ => 16.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_picks_the_font_size() {
        assert_eq!(font_size(1), 30.0);
        assert_eq!(font_size(2), 24.0);
        assert_eq!(font_size(3), 19.0);
        assert_eq!(font_size(9), 16.0);
    }
}
