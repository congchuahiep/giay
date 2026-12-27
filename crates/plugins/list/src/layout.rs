//! The layout every list kind shares: the marker column, then the text.

use editor::{BODY_LINE_HEIGHT, BlockParts};
use freya::prelude::*;

/// The width one indent level takes. The marker is drawn inside it.
pub(super) const INDENT_WIDTH: f32 = 28.0;

/// One list item: the marker column, then the text.
pub(super) fn item(parts: BlockParts<'_>, marker: Element) -> Element {
    Element::from(
        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Start)
            .child(
                rect()
                    .width(Size::px(INDENT_WIDTH))
                    .height(Size::px(24.))
                    .main_align(Alignment::End)
                    .cross_align(Alignment::Center)
                    .child(marker),
            )
            .child(parts.text.line_height(BODY_LINE_HEIGHT)),
    )
}
