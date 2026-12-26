//! The caption child block of an image.

use editor::{
    Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType, Editor,
    GraphemeOffset, HtmlElement, Key, Modifiers, NamedKey, Plugin, Point,
};
use freya::prelude::*;

use crate::image::KIND;

/// The kind of the caption child block of an image.
pub const IMAGE_CAPTION: BlockType = BlockType::new("image-caption");

/// The caption block drawn under an image.
pub struct ImageCaption;

impl Plugin for ImageCaption {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for ImageCaption {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "figcaption")
            .then(|| BlockData::new(IMAGE_CAPTION, element.inlines.clone()))
    }

    fn html(&self, _block: &Block, inner: &str) -> String {
        format!("<figcaption>{inner}</figcaption>")
    }

    fn kind(&self) -> BlockType {
        IMAGE_CAPTION
    }

    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        match key {
            Key::Named(NamedKey::Backspace) => promote_caption(editor),
            Key::Named(NamedKey::Enter) if modifiers.is_empty() => split_caption(editor),
            _ => false,
        }
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let muted = parts.theme.color(ColorRole::TextSecondary);
        let primary = parts.theme.color(ColorRole::TextPrimary);
        let empty = parts.block.is_empty();

        Element::from(
            rect()
                .width(Size::fill())
                .min_height(Size::px(18.))
                .maybe_child(empty.then(|| {
                    label()
                        .position(Position::new_absolute().left(0.).top(0.))
                        .font_size(12.)
                        .color(muted)
                        .text("Add caption")
                }))
                .child(parts.text.font_size(12.).color(muted).cursor_color(primary)),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule::default()
    }
}

/// Whether the caret block is a caption child of an image.
fn is_image_child(editor: &Editor) -> bool {
    let caption = editor.caret().block_id;
    let Some(parent) = editor.document().parent_of(caption) else {
        return false;
    };

    editor.document().block(parent).map(Block::kind) == Some(KIND)
}

/// Promotes the caption block to the default paragraph in the image's place.
fn promote_caption(editor: &mut Editor) -> bool {
    let caret = editor.caret();
    let (start, end) = editor.get_selection_points();
    if start != end || !caret.index.is_zero() || !is_image_child(editor) {
        return false;
    }
    let Some(parent) = editor.document().parent_of(caret.block_id) else {
        return false;
    };
    let default_kind = editor.default_kind();

    {
        let mut tx = editor.transaction();
        tx.set_block_kind(parent, default_kind, BlockAttrs::default());
        tx.outdent_at_selection();
        tx.delete_block(parent);
        tx.set_block_kind(caret.block_id, default_kind, BlockAttrs::default());
    }
    editor.place_caret(Point { block_id: caret.block_id, index: GraphemeOffset::ZERO }, false);
    editor.refocus_at_selection();
    true
}

/// Splits the caption at the caret into a paragraph after the image.
fn split_caption(editor: &mut Editor) -> bool {
    if !is_image_child(editor) {
        return false;
    }
    let (start, end) = editor.get_selection_points();
    if start != end {
        let mut tx = editor.transaction();
        tx.delete_selection();
    }
    let caret = editor.caret();
    let default_kind = editor.default_kind();
    let created = {
        let mut tx = editor.transaction();
        tx.split_block(caret.block_id, caret.index, default_kind, BlockAttrs::default())
    };
    let Some(created) = created else {
        return false;
    };

    editor.place_caret(Point { block_id: created, index: GraphemeOffset::ZERO }, false);
    {
        let mut tx = editor.transaction();
        tx.outdent_at_selection();
    }
    editor.refocus_at_selection();
    true
}
