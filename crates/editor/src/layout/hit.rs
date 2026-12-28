//! Turning a point inside or outside a laid-out paragraph into a grapheme offset.

use freya::elements::paragraph::{ParagraphCursorExt, ParagraphHolder, ParagraphHolderInner};
use freya::prelude::*;

use super::line::{LineBox, clamp_x, line_boxes};
use crate::model::{GraphemeOffset, utf16_to_grapheme};

/// Turn a click inside the paragraph into a grapheme offset.
pub(crate) fn caret_offset_in_paragraph(
    holder: &ParagraphHolder,
    x: f64,
    y: f64,
    text: &str,
) -> GraphemeOffset {
    // An empty block has no line to measure, and its start is the only stop.
    if text.is_empty() {
        return GraphemeOffset::ZERO;
    }

    let holder = holder.0.borrow();
    let Some(inner) = holder.as_ref() else {
        return GraphemeOffset::ZERO;
    };

    let index =
        inner.paragraph.cursor_index_at_point((x * inner.scale_factor, y * inner.scale_factor));

    utf16_to_grapheme(text, index)
}

/// Turn a click inside the paragraph or in its surrounding padding into the
/// closest grapheme offset.
///
/// A click above or below the text picks the closest visual line; a click left
/// or right of that line clamps to its start or end. An empty paragraph yields
/// offset zero.
pub(crate) fn nearest_caret_offset_in_paragraph(
    holder: &ParagraphHolder,
    paragraph_area: Area,
    text: &str,
    x: f32,
    y: f32,
) -> Option<(GraphemeOffset, f32)> {
    if paragraph_area.size.height <= 0. {
        return None;
    }

    let holder = holder.0.borrow();
    let inner = holder.as_ref()?;
    let scale = inner.scale_factor as f32;
    if scale <= 0. {
        return None;
    }

    let lines = lines_with_fallback(&inner.paragraph, paragraph_area, scale);
    if lines.is_empty() {
        return None;
    }

    let local_x = (x - paragraph_area.origin.x) * scale - inner.padding.left();
    let local_y = (y - paragraph_area.origin.y) * scale - inner.padding.top();
    let line = nearest_line(&lines, local_y)?;
    let line_x = clamp_x(local_x, line);
    let line_y = line.top + line.height / 2.;
    let offset = if text.is_empty() {
        GraphemeOffset::ZERO
    } else {
        let index = inner.paragraph.cursor_index_at_point((f64::from(line_x), f64::from(line_y)));
        utf16_to_grapheme(text, index)
    };

    Some((offset, vertical_distance(line, local_y) / scale))
}

/// The window-space rects of the visual lines in `holder` inside
/// `paragraph_area`.
pub(crate) fn paragraph_line_areas(holder: &ParagraphHolder, paragraph_area: Area) -> Vec<Area> {
    if paragraph_area.size.height <= 0. {
        return Vec::new();
    }

    let holder = holder.0.borrow();
    let Some(inner) = holder.as_ref() else {
        return Vec::new();
    };
    let scale = inner.scale_factor as f32;
    if scale <= 0. {
        return Vec::new();
    }

    lines_with_fallback(&inner.paragraph, paragraph_area, scale)
        .iter()
        .map(|line| window_line_area(line, inner, paragraph_area, scale))
        .collect()
}

/// The visual lines of `paragraph`, with a fallback line for an empty paragraph
/// that still has a measured height.
fn lines_with_fallback(
    paragraph: &freya::engine::prelude::SkParagraph,
    paragraph_area: Area,
    scale: f32,
) -> Vec<LineBox> {
    let lines = line_boxes(paragraph);
    if !lines.is_empty() {
        return lines;
    }

    let height = paragraph_area.size.height * scale;
    if height <= 0. {
        return Vec::new();
    }

    vec![LineBox { left: 0., width: 0., top: 0., height }]
}

/// `line` converted from paragraph coordinates into window coordinates.
fn window_line_area(
    line: &LineBox,
    inner: &ParagraphHolderInner,
    paragraph_area: Area,
    scale: f32,
) -> Area {
    let x = paragraph_area.origin.x + (inner.padding.left() + line.left) / scale;
    let y = paragraph_area.origin.y + (inner.padding.top() + line.top) / scale;
    let width = (line.width / scale).max(0.);
    let height = (line.height / scale).max(0.);
    Area::new((x, y).into(), (width, height).into())
}

/// The point on the closest line to `(x, y)`, in paragraph coordinates.
#[cfg(test)]
fn nearest_line_point(lines: &[LineBox], x: f32, y: f32) -> Option<(f32, f32)> {
    let line = nearest_line(lines, y)?;
    Some((clamp_x(x, line), line.top + line.height / 2.))
}

/// The line closest to `y`, in paragraph coordinates.
fn nearest_line(lines: &[LineBox], y: f32) -> Option<&LineBox> {
    lines
        .iter()
        .min_by(|left, right| vertical_distance(left, y).total_cmp(&vertical_distance(right, y)))
}

/// The vertical gap from `y` to `line`, or zero when `y` is on the line.
fn vertical_distance(line: &LineBox, y: f32) -> f32 {
    if y < line.top {
        line.top - y
    } else if y > line.top + line.height {
        y - line.top - line.height
    } else {
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines() -> Vec<LineBox> {
        vec![
            LineBox { left: 0., width: 100., top: 0., height: 20. },
            LineBox { left: 0., width: 60., top: 20., height: 20. },
        ]
    }

    #[test]
    fn a_point_above_the_lines_clamps_to_the_first_line() {
        assert_eq!(nearest_line_point(&lines(), 30., -8.), Some((30., 10.)));
    }

    #[test]
    fn a_point_below_the_lines_clamps_to_the_last_line() {
        assert_eq!(nearest_line_point(&lines(), 80., 60.), Some((60., 30.)));
    }

    #[test]
    fn a_point_beside_a_line_clamps_horizontally() {
        assert_eq!(nearest_line_point(&lines(), -4., 25.), Some((0., 30.)));
        assert_eq!(nearest_line_point(&lines(), 90., 25.), Some((60., 30.)));
    }

    #[test]
    fn an_empty_line_list_has_no_nearest_point() {
        assert_eq!(nearest_line_point(&[], 0., 0.), None);
    }
}
