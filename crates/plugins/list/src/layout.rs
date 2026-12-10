//! The layout every list kind shares: the marker column, then the text.

use editor::BlockParts;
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
            .padding(Gaps::new(2., 0., 2., 0.))
            .child(rect().width(Size::px(INDENT_WIDTH)).main_align(Alignment::End).child(marker))
            .child(parts.text),
    )
}
