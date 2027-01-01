//! Styling a run for the paragraph that draws it.

use freya::prelude::*;
use theme::Theme;

use crate::model::Marks;
use crate::plugin::Registry;

/// Style one run of text with the marks it carries.
pub(super) fn run_span(
    text: &str,
    marks: &Marks,
    theme: &Theme,
    plugins: &Registry,
) -> Span<'static> {
    plugins.style_span(Span::new(text.to_string()), marks, theme)
}
