//! The quote block kind: a line of text behind a vertical bar.

use editor::{
    Block, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, ChildrenRule, HtmlElement,
    Plugin,
};
use freya::prelude::*;

/// The kind of a quote.
pub const KIND: BlockType = BlockType::new("quote");

/// The width of the bar, in pixels.
const BAR_WIDTH: f32 = 3.0;

/// The space between the bar and the text, in pixels.
const TEXT_INDENT: f32 = 14.0;

/// A quote: a line of text behind a vertical bar.
pub struct Quote;

impl Plugin for Quote {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Quote {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "blockquote").then(|| BlockData::new(KIND, element.inlines.clone()))
    }

    fn html(&self, _block: &Block, inner: &str) -> String {
        format!("<blockquote>{inner}</blockquote>")
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let bar = parts.theme.color(ColorRole::TextSecondary);

        Element::from(
            rect()
                .width(Size::fill())
                .border(Border::left(bar, BAR_WIDTH))
                .padding(Gaps::new(0., 0., 0., TEXT_INDENT))
                .spacing(2.)
                .child(parts.text)
                .children(parts.children),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule { children: ChildrenRule::Any, ..BlockRule::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockId, Inline, InlineText, Marks};

    fn element(tag: &str, inlines: Vec<Inline>) -> HtmlElement {
        HtmlElement {
            tag: tag.to_string(),
            attrs: Default::default(),
            inlines,
            children: Vec::new(),
        }
    }

    #[test]
    fn enter_does_not_continue_a_quote() {
        assert!(!Quote.rule().is_continuation);
        assert!(!Quote.rule().is_void);
    }

    #[test]
    fn a_quote_holds_blocks_inside_it() {
        assert_eq!(Quote.rule().children, ChildrenRule::Any);
    }

    #[test]
    fn a_quote_round_trips_through_html() {
        let block = Block::new(BlockId::new(), KIND);
        assert_eq!(Quote.html(&block, "a"), "<blockquote>a</blockquote>");

        let runs = vec![Inline::Text(InlineText::new("a", Marks::default()))];
        let data = Quote.from_html(&element("blockquote", runs.clone())).unwrap();

        assert_eq!(data.kind, KIND);
        assert_eq!(data.inlines, runs);
    }

    #[test]
    fn a_paragraph_element_is_not_a_quote() {
        assert!(Quote.from_html(&element("p", Vec::new())).is_none());
    }
}
