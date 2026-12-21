//! Caret targets for keys that move the caret across text and visual lines.

use std::{cell::Cell, rc::Rc};

use freya::elements::paragraph::ParagraphCursorExt;
use freya::engine::prelude::SkParagraph;
use freya::prelude::*;

use super::line::{LineBox, clamp_x, landing_line, line_at, line_boxes, paragraph_of, step_line};
use crate::editing::{Editor, Point};
use crate::model::{
    BlockId, GraphemeOffset, grapheme_to_utf16, utf16_to_grapheme, word_end_after,
    word_start_before,
};

/// Looks up the measured paragraph and the width of another block.
///
/// The view owns the layouts, because it is the only layer that measures them;
/// this is the shape it hands to caret movement instead of the registry itself.
pub(crate) type Neighbour<'a> = dyn Fn(BlockId) -> Option<(ParagraphHolder, f32)> + 'a;

/// The column the caret should keep while it moves vertically.
///
/// It lives across consecutive vertical steps and is cleared by any other way of
/// moving the caret. Without it the column would be recomputed from the caret
/// after every step, and the half character between a caret and a glyph centre
/// would add up until the caret walks sideways, which is what browsers and code
/// editors call the goal column.
#[derive(Clone, Default)]
pub(crate) struct GoalColumn(Rc<Cell<Option<f32>>>);

impl GoalColumn {
    pub(crate) fn clear(&self) {
        self.0.set(None);
    }

    pub(crate) fn get(&self) -> Option<f32> {
        self.0.get()
    }

    pub(crate) fn set(&self, column: Option<f32>) {
        self.0.set(column);
    }
}

impl PartialEq for GoalColumn {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

/// Where a horizontal step lands: one grapheme, one word, or the block edge.
pub(crate) fn horizontal_target(editor: &Editor, key: &NamedKey, with_word: bool) -> Option<Point> {
    let caret = editor.caret();
    let length = editor.block_len(caret.block_id)?;

    match key {
        NamedKey::ArrowLeft if with_word => {
            let text = editor.block_text(caret.block_id)?;
            let start = word_start_before(&text, caret.index);
            if start != caret.index {
                Some(Point { block_id: caret.block_id, index: start })
            } else {
                previous_end(editor, caret.block_id)
            }
        }
        NamedKey::ArrowLeft if !caret.index.is_zero() => {
            Some(Point { block_id: caret.block_id, index: caret.index - 1 })
        }
        NamedKey::ArrowLeft => previous_end(editor, caret.block_id),
        NamedKey::ArrowRight if with_word => {
            let text = editor.block_text(caret.block_id)?;
            let end = word_end_after(&text, caret.index);
            if end != caret.index {
                Some(Point { block_id: caret.block_id, index: end })
            } else {
                next_start(editor, caret.block_id)
            }
        }
        NamedKey::ArrowRight if caret.index < length => {
            Some(Point { block_id: caret.block_id, index: caret.index + 1 })
        }
        NamedKey::ArrowRight => next_start(editor, caret.block_id),
        NamedKey::Home => Some(Point { block_id: caret.block_id, index: GraphemeOffset::ZERO }),
        NamedKey::End => Some(Point { block_id: caret.block_id, index: length }),
        _ => None,
    }
}

/// Where the caret lands on a visual line, and the column to remember for the
/// next vertical step.
///
/// The column is stored as `x - paragraph width`, so it identifies a screen
/// column even after the block's text origin moves. A list item is laid out with
/// less width because its marker takes space, so the difference between two
/// blocks' widths is exactly the difference between their text origins; nothing
/// here needs to know how wide a marker is.
///
/// The caret keeps the column it had when the first vertical step started, not the
/// column of the character it landed on: those differ by up to a glyph, and
/// recomputing from the landed caret makes the caret walk sideways on every round
/// trip.
pub(crate) fn vertical_target(
    editor: &Editor,
    key: &NamedKey,
    block: BlockId,
    width: f32,
    holder: &ParagraphHolder,
    lookup: &Neighbour<'_>,
    goal: Option<f32>,
) -> Option<(Point, Option<f32>)> {
    let up = match key {
        NamedKey::ArrowUp => true,
        NamedKey::ArrowDown => false,
        _ => return None,
    };

    let caret = editor.caret();
    let text = editor.block_text(block)?;

    if width <= 0.0 {
        return fallback(editor, block, up);
    }
    let Some(paragraph) = paragraph_of(holder) else {
        return fallback(editor, block, up);
    };
    let Some(caret_rect) =
        paragraph.measured_cursor_rect(&text, grapheme_to_utf16(&text, caret.index))
    else {
        return fallback(editor, block, up);
    };
    // The caret stands at the left edge of the glyph it is drawn on, so that is
    // the column to keep, not the middle of the glyph.
    let column = goal.unwrap_or(caret_rect.left - width);
    let row = (caret_rect.top + caret_rect.bottom) / 2.0;

    let lines = line_boxes(&paragraph);
    let current = line_at(&lines, row).unwrap_or(0);

    let Some(line_index) = step_line(current, lines.len(), up) else {
        let neighbour =
            if up { editor.previous_block(block)? } else { editor.next_block(block)? };
        let Some((neighbour_holder, neighbour_width)) = lookup(neighbour) else {
            return fallback(editor, block, up);
        };
        if neighbour_width <= 0.0 {
            return fallback(editor, block, up);
        }
        let Some(neighbour_paragraph) = paragraph_of(&neighbour_holder) else {
            return fallback(editor, block, up);
        };
        let neighbour_text = editor.block_text(neighbour)?;
        let neighbour_lines = line_boxes(&neighbour_paragraph);

        // An empty block has no line to land on; its start is the only stop.
        let Some(line_index) = landing_line(&neighbour_lines, up) else {
            return Some((
                Point { block_id: neighbour, index: GraphemeOffset::ZERO },
                Some(column),
            ));
        };
        let line = neighbour_lines.get(line_index)?;
        let index = index_at(
            &neighbour_paragraph,
            &neighbour_text,
            line,
            local_column(column, neighbour_width),
        );

        return Some((Point { block_id: neighbour, index }, Some(column)));
    };

    let line = lines.get(line_index)?;
    let index = index_at(&paragraph, &text, line, local_column(column, width));

    Some((Point { block_id: block, index }, Some(column)))
}

/// The end of the block above, or the start of the block below.
fn previous_end(editor: &Editor, block: BlockId) -> Option<Point> {
    let block = editor.previous_block(block)?;
    let index = editor.block_len(block).unwrap_or(GraphemeOffset::ZERO);

    Some(Point { block_id: block, index })
}

fn next_start(editor: &Editor, block: BlockId) -> Option<Point> {
    let block = editor.next_block(block)?;

    Some(Point { block_id: block, index: GraphemeOffset::ZERO })
}

/// The x inside a paragraph, from a column stored as `x - width`.
fn local_column(column: f32, width: f32) -> f32 {
    column + width
}

/// The offset `column` points at on `line`, as a grapheme offset.
fn index_at(paragraph: &SkParagraph, text: &str, line: &LineBox, column: f32) -> GraphemeOffset {
    let x = clamp_x(column, line);
    let y = line.top + line.height / 2.0;
    let utf16 = paragraph.cursor_index_at_point((f64::from(x), f64::from(y)));

    utf16_to_grapheme(text, utf16)
}

/// The step when layout is not ready yet: the last text of the block above, or
/// the start of the block below, with no column to remember.
fn fallback(editor: &Editor, block: BlockId, up: bool) -> Option<(Point, Option<f32>)> {
    let neighbour = if up { editor.previous_block(block)? } else { editor.next_block(block)? };
    let index = if up { editor.block_len(neighbour)? } else { GraphemeOffset::ZERO };

    Some((Point { block_id: neighbour, index }, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_column_is_converted_through_the_measured_width() {
        // A caret at x = 100 in a paragraph laid out 500 wide is stored as -400.
        // A list item laid out 472 wide, because its marker takes 28, puts the
        // same column back at 72, which is the same place on screen.
        let column = 100.0 - 500.0;

        assert_eq!(local_column(column, 500.0), 100.0);
        assert_eq!(local_column(column, 472.0), 72.0);
    }

    #[test]
    fn the_goal_column_is_kept_until_it_is_cleared() {
        let goal = GoalColumn::default();

        assert_eq!(goal.get(), None);
        goal.set(Some(12.0));
        assert_eq!(goal.get(), Some(12.0));
        goal.clear();
        assert_eq!(goal.get(), None);
    }
}
