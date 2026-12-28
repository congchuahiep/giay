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

/// Looks up the measured paragraph and its window area for another block.
///
/// The view owns the layouts, because it is the only layer that measures them;
/// this is the shape it hands to caret movement instead of the registry
/// itself. The area is `None` when the block has no mounted paragraph, such as
/// a void block whose plugin does not render its text element.
pub(crate) type Neighbour<'a> = dyn Fn(BlockId) -> Option<(ParagraphHolder, Option<Area>)> + 'a;

/// The horizontal window position the caret should keep while it moves vertically.
///
/// It lives across consecutive vertical steps and is cleared by any other way of
/// moving the caret. Without it the column would be recomputed from the caret
/// after every step, and the half character between a caret and a glyph centre
/// would add up until the caret walks sideways, which is what browsers and code
/// editors call the goal column.
///
/// The value is an x coordinate in the window, not a paragraph-local coordinate.
/// Blocks can have different text origins, for example an Image Caption aligned
/// left, center, or right, but the caret should still keep the same screen column.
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
///
/// With `extend`, a step crossing into another block lands on a grapheme in that
/// block rather than on the empty boundary between the two blocks. Void blocks
/// remain stops, and empty or hidden text blocks are skipped.
pub(crate) fn horizontal_target(
    editor: &Editor,
    key: &NamedKey,
    with_word: bool,
    lookup: Option<&Neighbour<'_>>,
    extend: bool,
) -> Option<Point> {
    let caret = editor.caret();
    let length = editor.block_len(caret.block_id)?;
    let (selection_start, selection_end) = editor.get_selection_points();
    let anchor = if selection_start == caret { selection_end } else { selection_start };

    let point = match key {
        NamedKey::ArrowLeft if with_word => {
            let text = editor.block_text(caret.block_id)?;
            let start = word_start_before(&text, caret.index);
            if start != caret.index {
                Some(Point { block_id: caret.block_id, index: start })
            } else {
                previous_end(editor, caret.block_id, lookup)
            }
        }
        NamedKey::ArrowLeft if !caret.index.is_zero() => {
            Some(Point { block_id: caret.block_id, index: caret.index - 1 })
        }
        NamedKey::ArrowLeft => previous_end(editor, caret.block_id, lookup),
        NamedKey::ArrowRight if with_word => {
            let text = editor.block_text(caret.block_id)?;
            let end = word_end_after(&text, caret.index);
            if end != caret.index {
                Some(Point { block_id: caret.block_id, index: end })
            } else {
                next_start(editor, caret.block_id, lookup)
            }
        }
        NamedKey::ArrowRight if caret.index < length => {
            Some(Point { block_id: caret.block_id, index: caret.index + 1 })
        }
        NamedKey::ArrowRight => next_start(editor, caret.block_id, lookup),
        NamedKey::Home => Some(Point { block_id: caret.block_id, index: GraphemeOffset::ZERO }),
        NamedKey::End => Some(Point { block_id: caret.block_id, index: length }),
        _ => None,
    }?;

    if !extend || point.block_id == caret.block_id {
        return Some(point);
    }
    if point == anchor && selection_paints_something(editor) {
        return Some(point);
    }

    match key {
        NamedKey::ArrowLeft => selection_left_target(editor, point.block_id, with_word, lookup),
        NamedKey::ArrowRight => selection_right_target(editor, point.block_id, with_word, lookup),
        _ => Some(point),
    }
}

/// Whether the selection currently paints text or a selected void block.
fn selection_paints_something(editor: &Editor) -> bool {
    let (start, end) = editor.get_selection_points();
    editor.block_ids_between(start.block_id, end.block_id).into_iter().any(|block| {
        (editor.is_void(block) && editor.is_block_selected(block))
            || editor.selection_range_in(block).is_some()
    })
}

/// The first visible point to the left of a block boundary that a selection can
/// show: the previous word or grapheme of a text block, or a void block. Empty
/// or hidden text blocks are skipped.
fn selection_left_target(
    editor: &Editor,
    mut block: BlockId,
    with_word: bool,
    lookup: Option<&Neighbour<'_>>,
) -> Option<Point> {
    loop {
        if editor.is_void(block) {
            return Some(Point { block_id: block, index: GraphemeOffset::ZERO });
        }
        let length = editor.block_len(block)?;
        if !length.is_zero() {
            let index = if with_word {
                let text = editor.block_text(block)?;
                word_start_before(&text, length)
            } else {
                length - 1
            };
            return Some(Point { block_id: block, index });
        }
        block = visible_neighbour(editor, block, true, lookup)?;
    }
}

/// The first visible point to the right of a block boundary that a selection can
/// show: the next word or grapheme of a text block, or a void block. Empty or
/// hidden text blocks are skipped.
fn selection_right_target(
    editor: &Editor,
    mut block: BlockId,
    with_word: bool,
    lookup: Option<&Neighbour<'_>>,
) -> Option<Point> {
    loop {
        if editor.is_void(block) {
            return Some(Point { block_id: block, index: GraphemeOffset::ZERO });
        }
        let length = editor.block_len(block)?;
        if !length.is_zero() {
            let index = if with_word {
                let text = editor.block_text(block)?;
                word_end_after(&text, GraphemeOffset::ZERO)
            } else {
                GraphemeOffset::new(1)
            };
            return Some(Point { block_id: block, index });
        }
        block = visible_neighbour(editor, block, false, lookup)?;
    }
}

/// Where the caret lands on a visual line, and the window column to remember
/// for the next vertical step.
///
/// The caret keeps the column it had when the first vertical step started, not
/// the column of the character it landed on: those differ by up to a glyph, and
/// recomputing from the landed caret makes the caret walk sideways on every
/// round trip.
///
/// The column is converted through the measured origin of each paragraph, so a
/// block whose text starts at a different x position, such as an aligned Image
/// Caption or a list item with a marker, keeps the same window column.
pub(crate) fn vertical_target(
    editor: &Editor,
    key: &NamedKey,
    block: BlockId,
    paragraph_area: Option<Area>,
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
    let Some(paragraph_area) = paragraph_area else {
        return fallback(editor, block, up, Some(lookup));
    };
    if paragraph_area.size.width <= 0.0 {
        return fallback(editor, block, up, Some(lookup));
    }
    let Some((origin, scale)) = text_origin(holder, paragraph_area) else {
        return fallback(editor, block, up, Some(lookup));
    };
    let Some(paragraph) = paragraph_of(holder) else {
        return fallback(editor, block, up, Some(lookup));
    };
    let Some(caret_rect) =
        paragraph.measured_cursor_rect(&text, grapheme_to_utf16(&text, caret.index))
    else {
        return fallback(editor, block, up, Some(lookup));
    };
    // The caret stands at the left edge of the glyph it is drawn on, so that is
    // the column to keep, not the middle of the glyph.
    let column = goal.unwrap_or(origin + caret_rect.left / scale);
    let row = (caret_rect.top + caret_rect.bottom) / 2.0;

    let lines = line_boxes(&paragraph);
    let current = line_at(&lines, row).unwrap_or(0);

    let Some(line_index) = step_line(current, lines.len(), up) else {
        let neighbour = visible_neighbour(editor, block, up, Some(lookup))?;
        let Some((neighbour_holder, neighbour_area)) = lookup(neighbour) else {
            return fallback(editor, block, up, Some(lookup));
        };
        let Some(neighbour_area) = neighbour_area else {
            return fallback(editor, block, up, Some(lookup));
        };
        if neighbour_area.size.width <= 0.0 {
            return fallback(editor, block, up, Some(lookup));
        }
        let Some((neighbour_origin, neighbour_scale)) =
            text_origin(&neighbour_holder, neighbour_area)
        else {
            return fallback(editor, block, up, Some(lookup));
        };
        let Some(neighbour_paragraph) = paragraph_of(&neighbour_holder) else {
            return fallback(editor, block, up, Some(lookup));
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
            local_column(column, neighbour_origin, neighbour_scale),
        );

        return Some((Point { block_id: neighbour, index }, Some(column)));
    };

    let line = lines.get(line_index)?;
    let index = index_at(&paragraph, &text, line, local_column(column, origin, scale));

    Some((Point { block_id: block, index }, Some(column)))
}

/// The end of the block above, or the start of the block below.
fn previous_end(editor: &Editor, block: BlockId, lookup: Option<&Neighbour<'_>>) -> Option<Point> {
    let block = visible_neighbour(editor, block, true, lookup)?;
    let index = editor.block_len(block).unwrap_or(GraphemeOffset::ZERO);

    Some(Point { block_id: block, index })
}

fn next_start(editor: &Editor, block: BlockId, lookup: Option<&Neighbour<'_>>) -> Option<Point> {
    let block = visible_neighbour(editor, block, false, lookup)?;

    Some(Point { block_id: block, index: GraphemeOffset::ZERO })
}

/// The window x of the paragraph's text origin and its scale factor.
fn text_origin(holder: &ParagraphHolder, area: Area) -> Option<(f32, f32)> {
    let holder = holder.0.borrow();
    let inner = holder.as_ref()?;
    let scale = inner.scale_factor as f32;
    if scale <= 0. {
        return None;
    }

    Some((area.origin.x + inner.padding.left() / scale, scale))
}

/// The x inside a paragraph, from a window column.
fn local_column(column: f32, origin: f32, scale: f32) -> f32 {
    (column - origin) * scale
}

/// The offset `column` points at on `line`, as a grapheme offset.
fn index_at(paragraph: &SkParagraph, text: &str, line: &LineBox, column: f32) -> GraphemeOffset {
    let x = clamp_x(column, line);
    let y = line.top + line.height / 2.0;
    let utf16 = paragraph.cursor_index_at_point((f64::from(x), f64::from(y)));

    utf16_to_grapheme(text, utf16)
}

/// The step when layout is not ready yet: the last text of the block above,
/// or the start of the block below, with no column to remember.
fn fallback(
    editor: &Editor,
    block: BlockId,
    up: bool,
    lookup: Option<&Neighbour<'_>>,
) -> Option<(Point, Option<f32>)> {
    let neighbour = visible_neighbour(editor, block, up, lookup)?;
    let index = if up { editor.block_len(neighbour)? } else { GraphemeOffset::ZERO };

    Some((Point { block_id: neighbour, index }, None))
}

/// The next block in `up`/`down` order that has a mounted layout.
///
/// Blocks that are not rendered, such as a hidden image caption, have no entry
/// in `lookup` and are skipped.
fn visible_neighbour(
    editor: &Editor,
    block: BlockId,
    up: bool,
    lookup: Option<&Neighbour<'_>>,
) -> Option<BlockId> {
    let Some(lookup) = lookup else {
        return if up { editor.previous_block(block) } else { editor.next_block(block) };
    };

    let mut neighbour = if up { editor.previous_block(block) } else { editor.next_block(block) }?;
    while lookup(neighbour).is_none() {
        neighbour =
            if up { editor.previous_block(neighbour) } else { editor.next_block(neighbour) }?;
    }
    Some(neighbour)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_column_is_converted_through_the_measured_origin() {
        // A caret at window x = 100 in a paragraph starting at x = 0 is at
        // local x = 100. A list item whose text starts at x = 28 puts the same
        // window column at local x = 72.
        assert_eq!(local_column(100.0, 0.0, 1.0), 100.0);
        assert_eq!(local_column(100.0, 28.0, 1.0), 72.0);
        assert_eq!(local_column(100.0, 200.0, 1.5), -150.0);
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
