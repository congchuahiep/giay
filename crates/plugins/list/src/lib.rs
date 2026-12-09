//! The list block kind.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, Editor,
    HtmlElement, Plugin,
};
use freya::prelude::*;

/// The kind of a list item.
pub const KIND: BlockType = BlockType::new("list");

/// The attribute a list item stores whether it is ordered in.
pub const ORDERED: &str = "ordered";

/// The width one indent level takes. The marker is drawn inside it.
const INDENT_WIDTH: f32 = 28.0;

/// A list item: text with a marker, numbered when it is ordered.
pub struct List;

impl Plugin for List {
    fn block(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for List {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "li").then(|| BlockData {
            kind: KIND,
            attrs: BlockAttrs::from_flag(
                ORDERED,
                element.attrs.get("ordered").is_some_and(|ordered| ordered == "true"),
            ),
            inlines: element.inlines.clone(),
        })
    }

    fn html(&self, block: &Block, inner: &str) -> String {
        let tag = if block.attrs().flag(ORDERED).unwrap_or(false) { "ol" } else { "ul" };
        format!("<{tag}><li>{inner}</li></{tag}>")
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let marker = marker(&parts.state.read(), parts.block);

        Element::from(
            rect()
                .horizontal()
                .width(Size::fill())
                .content(Content::Flex)
                .cross_align(Alignment::Start)
                .padding(Gaps::new(2., 0., 2., 0.))
                .child(
                    rect().width(Size::px(INDENT_WIDTH)).main_align(Alignment::End).child(
                        label()
                            .color(parts.theme.color(ColorRole::TextSecondary))
                            .font_size(16.)
                            .text(marker),
                    ),
                )
                .child(parts.text),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule { is_continuation: true, ..BlockRule::default() }
    }
}

/// The text drawn in the marker column: a bullet, or the item's number.
fn marker(editor: &Editor, block: &Block) -> String {
    if is_ordered(block) { format!("{}.", number(editor, block)) } else { "•".to_string() }
}

/// The number `block` shows, counted back over the ordered items above it.
fn number(editor: &Editor, block: &Block) -> usize {
    let doc = editor.document();
    let Some(index) = doc.block_index(block.id()) else {
        return 1;
    };

    doc.blocks()[..=index].iter().rev().take_while(|block| is_ordered(block)).count()
}

/// Whether `block` is an ordered item of this kind.
fn is_ordered(block: &Block) -> bool {
    block.kind() == KIND && block.attrs().flag(ORDERED).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockAttrs, Document, Schema};

    fn editor(blocks: &[(BlockType, BlockAttrs, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(
                blocks.iter().map(|(kind, attrs, text)| (*kind, attrs.clone(), text.to_string())),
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
        let block = editor.document().blocks()[0].clone();

        assert_eq!(marker(&editor, &block), "•");
    }

    #[test]
    fn an_ordered_item_is_numbered_inside_its_own_run() {
        let editor = editor(&[
            (KIND, ordered(true), "one"),
            (KIND, ordered(true), "two"),
            (BlockType::new("text"), BlockAttrs::default(), "break"),
            (KIND, ordered(true), "one again"),
        ]);

        let marker = |index: usize| marker(&editor, &editor.document().blocks()[index]);

        assert_eq!(marker(0), "1.");
        assert_eq!(marker(1), "2.");
        assert_eq!(marker(3), "1.");
    }
}
