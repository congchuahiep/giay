//! Styling a run for the paragraph that draws it.

use freya::prelude::*;

use crate::model::Marks;

/// Style one run of text with the marks it carries.
pub(super) fn run_span(text: &str, marks: Marks, code_color: Color) -> Span<'static> {
    let mut span = Span::new(text.to_string());
    if marks.bold {
        span = span.font_weight(FontWeight::BOLD);
    }
    if marks.italic {
        span = span.font_slant(FontSlant::Italic);
    }
    if marks.code {
        span = span.color(code_color);
    }
    if marks.strikethrough {
        span = span.text_decoration(TextDecoration::LineThrough);
    }
    span
}
