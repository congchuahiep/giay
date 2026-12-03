//! Turning a point inside a laid-out paragraph into a character offset.

use freya::elements::paragraph::ParagraphCursorExt;
use freya::prelude::*;

use crate::model::utf16_to_char;

/// Turn a click inside the paragraph into a character offset.
pub(super) fn hit_test(holder: &State<ParagraphHolder>, x: f64, y: f64, text: &str) -> usize {
    let holder = holder.read();
    let holder = holder.0.borrow();
    let Some(inner) = holder.as_ref() else {
        return 0;
    };

    let index = inner
        .paragraph
        .cursor_index_at_point((x * inner.scale_factor, y * inner.scale_factor));

    utf16_to_char(text, index)
}
