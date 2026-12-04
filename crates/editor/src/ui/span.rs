//! Turning a model run into a styled paragraph span.

use freya::prelude::*;

use crate::model::Run;

/// Style one run of text with the marks it carries.
pub(super) fn run_span(run: &Run, code_color: Color) -> Span<'static> {
    let mut span = Span::new(run.text.clone());
    if run.marks.bold {
        span = span.font_weight(FontWeight::BOLD);
    }
    if run.marks.italic {
        span = span.font_slant(FontSlant::Italic);
    }
    if run.marks.code {
        span = span.color(code_color);
    }
    if run.marks.strikethrough {
        span = span.text_decoration(TextDecoration::LineThrough);
    }
    span
}
