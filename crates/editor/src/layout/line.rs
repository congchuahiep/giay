//! Reading the SkParagraph and visual line geometry.

use std::rc::Rc;

use freya::elements::paragraph::ParagraphCursorExt;
use freya::engine::prelude::SkParagraph;
use freya::prelude::*;

/// One visual line of a block, in the paragraph's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LineBox {
    pub(crate) left: f32,
    pub(crate) width: f32,
    pub(crate) top: f32,
    pub(crate) height: f32,
}

/// The paragraph a holder received after layout, if layout has run.
pub(super) fn paragraph_of(holder: &ParagraphHolder) -> Option<Rc<SkParagraph>> {
    holder.0.borrow().as_ref().map(|inner| inner.paragraph.clone())
}

/// The line boxes of a laid-out paragraph.
pub(super) fn line_boxes(paragraph: &SkParagraph) -> Vec<LineBox> {
    paragraph
        .get_line_metrics()
        .iter()
        .map(|line| LineBox {
            left: line.left as f32,
            width: line.width as f32,
            top: (line.baseline - line.ascent) as f32,
            height: line.height as f32,
        })
        .collect()
}

/// The line whose vertical range contains `row`.
pub(super) fn line_at(lines: &[LineBox], row: f32) -> Option<usize> {
    lines.iter().position(|line| row >= line.top && row < line.top + line.height)
}

/// `column`, kept inside the line it is used on.
pub(super) fn clamp_x(column: f32, line: &LineBox) -> f32 {
    column.clamp(line.left, line.left + line.width)
}

/// The next line in the same block, or `None` when the step crosses the block.
pub(super) fn step_line(current: usize, count: usize, up: bool) -> Option<usize> {
    if up { current.checked_sub(1) } else { (current + 1 < count).then_some(current + 1) }
}

/// The line index a vertical step lands on in the neighbour: the last line when
/// the step goes up, the first line when it goes down, or `None` when the
/// paragraph has no lines because its block is empty.
pub(super) fn landing_line(lines: &[LineBox], up: bool) -> Option<usize> {
    if up { lines.len().checked_sub(1) } else { (!lines.is_empty()).then_some(0) }
}

/// The visual line holding `cursor_index`, in the paragraph's own coordinates.
pub(crate) fn caret_line(
    paragraph: &SkParagraph,
    text: &str,
    cursor_index: usize,
) -> Option<LineBox> {
    let lines = line_boxes(paragraph);
    if lines.is_empty() {
        let height = paragraph.height().max(0.);
        return (height > 0.).then_some(LineBox { left: 0., width: 0., top: 0., height });
    }

    let row = paragraph
        .measured_cursor_rect(text, cursor_index)
        .map(|rect| (rect.top + rect.bottom) / 2.)
        .unwrap_or(lines[0].top + lines[0].height / 2.);
    let index = line_at(&lines, row)
        .unwrap_or_else(|| if row < lines[0].top { 0 } else { lines.len() - 1 });
    lines.get(index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines() -> Vec<LineBox> {
        vec![
            LineBox { left: 0.0, width: 100.0, top: 0.0, height: 20.0 },
            LineBox { left: 0.0, width: 100.0, top: 20.0, height: 20.0 },
            LineBox { left: 0.0, width: 60.0, top: 40.0, height: 20.0 },
        ]
    }

    #[test]
    fn a_row_picks_the_line_that_contains_it() {
        assert_eq!(line_at(&lines(), 5.0), Some(0));
        assert_eq!(line_at(&lines(), 25.0), Some(1));
        assert_eq!(line_at(&lines(), 99.0), None);
    }

    #[test]
    fn the_column_never_leaves_the_line() {
        let third = lines()[2];

        assert_eq!(clamp_x(-10.0, &third), 0.0);
        assert_eq!(clamp_x(30.0, &third), 30.0);
        assert_eq!(clamp_x(90.0, &third), 60.0);
    }

    #[test]
    fn stepping_off_the_first_or_last_line_crosses_the_block() {
        assert_eq!(step_line(0, 3, true), None);
        assert_eq!(step_line(2, 3, true), Some(1));
        assert_eq!(step_line(0, 3, false), Some(1));
        assert_eq!(step_line(2, 3, false), None);
    }

    #[test]
    fn a_vertical_step_lands_on_the_near_edge_of_the_neighbour() {
        assert_eq!(landing_line(&lines(), true), Some(2));
        assert_eq!(landing_line(&lines(), false), Some(0));
    }

    #[test]
    fn a_vertical_step_has_no_line_to_land_on_in_an_empty_block() {
        assert_eq!(landing_line(&[], true), None);
        assert_eq!(landing_line(&[], false), None);
    }
}
