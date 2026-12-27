//! Turning a point inside or outside a laid-out paragraph into a grapheme offset.

use freya::elements::paragraph::ParagraphCursorExt;
use freya::prelude::*;

use super::line::{LineBox, clamp_x, line_boxes};
use crate::model::{GraphemeOffset, utf16_to_grapheme};

/// Turn a click inside the paragraph into a grapheme offset.
pub(crate) fn hit_test(holder: &ParagraphHolder, x: f64, y: f64, text: &str) -> GraphemeOffset {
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
pub(crate) fn hit_test_nearest(
    holder: &ParagraphHolder,
    x: f64,
    y: f64,
    text: &str,
) -> GraphemeOffset {
    if text.is_empty() {
        return GraphemeOffset::ZERO;
    }

    let holder = holder.0.borrow();
    let Some(inner) = holder.as_ref() else {
        return GraphemeOffset::ZERO;
    };
    let scale = inner.scale_factor as f32;
    if scale <= 0. {
        return GraphemeOffset::ZERO;
    }

    let lines = line_boxes(&inner.paragraph);
    let Some((line_x, line_y)) = nearest_line_point(&lines, x as f32 * scale, y as f32 * scale)
    else {
        return GraphemeOffset::ZERO;
    };
    let index = inner.paragraph.cursor_index_at_point((f64::from(line_x), f64::from(line_y)));

    utf16_to_grapheme(text, index)
}

/// The point on the closest line to `(x, y)`, in paragraph coordinates.
fn nearest_line_point(lines: &[LineBox], x: f32, y: f32) -> Option<(f32, f32)> {
    let line = lines
        .iter()
        .min_by(|left, right| vertical_distance(left, y).total_cmp(&vertical_distance(right, y)))?;
    Some((clamp_x(x, line), line.top + line.height / 2.))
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
