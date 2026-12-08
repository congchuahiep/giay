//! Turning a point inside a laid-out paragraph into a grapheme offset.

use freya::elements::paragraph::ParagraphCursorExt;
use freya::prelude::*;

use crate::model::{GraphemeOffset, utf16_to_grapheme};

/// Turn a click inside the paragraph into a grapheme offset.
pub(crate) fn hit_test(
    holder: &State<ParagraphHolder>,
    x: f64,
    y: f64,
    text: &str,
) -> GraphemeOffset {
    // An empty block has no line to measure, and its start is the only stop.
    if text.is_empty() {
        return GraphemeOffset::ZERO;
    }

    let holder = holder.read();
    let holder = holder.0.borrow();
    let Some(inner) = holder.as_ref() else {
        return GraphemeOffset::ZERO;
    };

    let index =
        inner.paragraph.cursor_index_at_point((x * inner.scale_factor, y * inner.scale_factor));

    utf16_to_grapheme(text, index)
}
