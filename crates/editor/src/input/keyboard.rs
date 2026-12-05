//! Everything the keyboard does: which key runs which command, and where the
//! caret goes for the keys that move it.
//!
//! Most keys only need the editor. The vertical arrows also need the layout, so
//! the view hands them a [`CaretLayout`]: the measured paragraph the caret is in,
//! and a lookup for the others. Without one, as in a unit test or before a block
//! is laid out, they do nothing.

use std::cell::Cell;
use std::rc::Rc;

use freya::elements::paragraph::ParagraphCursorExt;
use freya::engine::prelude::SkParagraph;
use freya::prelude::*;

use crate::editing::{DocumentEditor, Point};
use crate::model::{
    Block, BlockId, Document, GraphemeOffset, Mark, grapheme_to_utf16, utf16_to_grapheme,
    word_end_after, word_start_before,
};

/// Looks up the measured paragraph and the width of another block.
///
/// The view owns the layouts, because it is the only layer that measures them;
/// this is the shape it hands to the keyboard instead of the registry itself.
pub(crate) type Neighbour<'a> = dyn Fn(BlockId) -> Option<(ParagraphHolder, f32)> + 'a;

/// What a block kind does with a key before the default table sees it.
pub(crate) trait KeyPlugin {
    /// Whether the plugin handled the key. `false` lets the key reach the
    /// default table.
    fn on_key(&self, editor: &mut DocumentEditor, key: &Key, modifiers: Modifiers) -> bool;
}

/// Where the caret is, as far as the layout dependent keys need to know.
pub(crate) struct CaretLayout<'a> {
    pub block: BlockId,
    pub width: f32,
    pub holder: &'a ParagraphHolder,
    pub neighbour: &'a Neighbour<'a>,
    pub goal: &'a GoalColumn,
    pub plugin: Option<&'a dyn KeyPlugin>,
}

/// Run the command a key means, if the editor has one for it.
///
/// The plugin of the block holding the caret sees the key first; a key it
/// handles stops there. Everything else reaches the table below, which is the
/// whole default key map: the row names the key, the arm names the command.
pub(crate) fn handle_key(
    editor: &mut DocumentEditor,
    key: &Key,
    modifiers: Modifiers,
    layout: Option<CaretLayout<'_>>,
) -> bool {
    let plugin = layout.as_ref().and_then(|layout| layout.plugin);
    if plugin.is_some_and(|plugin| plugin.on_key(editor, key, modifiers)) {
        return true;
    }

    let is_shift = modifiers.contains(Modifiers::SHIFT);
    let is_ctrl = modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META);

    match key {
        Key::Named(NamedKey::Enter) if !is_shift => editor.insert_newline(),

        Key::Named(NamedKey::Backspace) => editor.delete_backward(),

        Key::Named(NamedKey::Delete) => editor.delete_forward(),

        Key::Named(
            key @ (NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::Home | NamedKey::End),
        ) => {
            if let Some(point) = horizontal_target(editor, key, is_ctrl) {
                editor.place_caret(point, is_shift);
            }
            if let Some(layout) = &layout {
                layout.goal.clear();
            }
            return true;
        }

        Key::Named(key @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
            let Some(layout) = &layout else {
                return false;
            };
            if let Some((point, column)) = vertical_target(
                editor,
                key,
                layout.block,
                layout.width,
                layout.holder,
                layout.neighbour,
                layout.goal.get(),
            ) {
                layout.goal.set(column);
                editor.place_caret(point, is_shift);
            }
            return true;
        }

        Key::Named(NamedKey::Escape) => editor.place_caret(editor.caret(), false),

        Key::Character(character) if is_ctrl => match character.to_ascii_lowercase().as_str() {
            "a" => editor.select_all(),
            "b" => editor.toggle_mark_at_selection(Mark::Bold),
            "i" => editor.toggle_mark_at_selection(Mark::Italic),
            "e" => editor.toggle_mark_at_selection(Mark::Code),
            _ => return false,
        },

        Key::Character(character) => editor.insert_text(character),

        _ => return false,
    }

    true
}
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
pub(crate) fn horizontal_target(
    editor: &DocumentEditor,
    key: &NamedKey,
    with_word: bool,
) -> Option<Point> {
    let caret = editor.caret();
    let doc = editor.doc();
    let length = doc.block(caret.block_id)?.len_graphemes();

    match key {
        NamedKey::ArrowLeft if with_word => {
            let text = doc.block(caret.block_id)?.plain_text();
            let start = word_start_before(&text, caret.index);
            if start != caret.index {
                Some(Point {
                    block_id: caret.block_id,
                    index: start,
                })
            } else {
                previous_end(doc, caret.block_id)
            }
        }
        NamedKey::ArrowLeft if !caret.index.is_zero() => Some(Point {
            block_id: caret.block_id,
            index: caret.index - 1,
        }),
        NamedKey::ArrowLeft => previous_end(doc, caret.block_id),
        NamedKey::ArrowRight if with_word => {
            let text = doc.block(caret.block_id)?.plain_text();
            let end = word_end_after(&text, caret.index);
            if end != caret.index {
                Some(Point {
                    block_id: caret.block_id,
                    index: end,
                })
            } else {
                next_start(editor, caret.block_id)
            }
        }
        NamedKey::ArrowRight if caret.index < length => Some(Point {
            block_id: caret.block_id,
            index: caret.index + 1,
        }),
        NamedKey::ArrowRight => next_start(editor, caret.block_id),
        NamedKey::Home => Some(Point {
            block_id: caret.block_id,
            index: GraphemeOffset::ZERO,
        }),
        NamedKey::End => Some(Point {
            block_id: caret.block_id,
            index: length,
        }),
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
    editor: &DocumentEditor,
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
    let doc = editor.doc();
    let text = doc.block(block)?.plain_text();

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
        let neighbour = if up {
            doc.previous_id(block)?
        } else {
            doc.next_id(block)?
        };
        let Some((neighbour_holder, neighbour_width)) = lookup(neighbour) else {
            return fallback(editor, block, up);
        };
        if neighbour_width <= 0.0 {
            return fallback(editor, block, up);
        }
        let Some(neighbour_paragraph) = paragraph_of(&neighbour_holder) else {
            return fallback(editor, block, up);
        };
        let neighbour_text = doc.block(neighbour)?.plain_text();
        let neighbour_lines = line_boxes(&neighbour_paragraph);
        let line_index = if up {
            neighbour_lines.len().checked_sub(1)?
        } else {
            0
        };
        let line = neighbour_lines.get(line_index)?;
        let index = index_at(
            &neighbour_paragraph,
            &neighbour_text,
            line,
            local_column(column, neighbour_width),
        );

        return Some((
            Point {
                block_id: neighbour,
                index,
            },
            Some(column),
        ));
    };

    let line = lines.get(line_index)?;
    let index = index_at(&paragraph, &text, line, local_column(column, width));

    Some((
        Point {
            block_id: block,
            index,
        },
        Some(column),
    ))
}

/// The end of the block above, or the start of the block below.
fn previous_end(doc: &Document, block: BlockId) -> Option<Point> {
    let block = doc.previous_id(block)?;
    let index = doc
        .block(block)
        .map(Block::len_graphemes)
        .unwrap_or(GraphemeOffset::ZERO);

    Some(Point {
        block_id: block,
        index,
    })
}

fn next_start(editor: &DocumentEditor, block: BlockId) -> Option<Point> {
    let block = editor.doc().next_id(block)?;

    Some(Point {
        block_id: block,
        index: GraphemeOffset::ZERO,
    })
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
/// The paragraph a holder received after layout, if layout has run.
fn paragraph_of(holder: &ParagraphHolder) -> Option<Rc<SkParagraph>> {
    holder
        .0
        .borrow()
        .as_ref()
        .map(|inner| inner.paragraph.clone())
}

/// The line boxes of a laid-out paragraph.
fn line_boxes(paragraph: &SkParagraph) -> Vec<LineBox> {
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

/// The step when layout is not ready yet: the last text of the block above, or
/// the start of the block below, with no column to remember.
fn fallback(editor: &DocumentEditor, block: BlockId, up: bool) -> Option<(Point, Option<f32>)> {
    let doc = editor.doc();
    let neighbour = if up {
        doc.previous_id(block)?
    } else {
        doc.next_id(block)?
    };
    let index = if up {
        doc.block(neighbour)?.len_graphemes()
    } else {
        GraphemeOffset::ZERO
    };

    Some((
        Point {
            block_id: neighbour,
            index,
        },
        None,
    ))
}

/// The line whose vertical range contains `row`.
fn line_at(lines: &[LineBox], row: f32) -> Option<usize> {
    lines
        .iter()
        .position(|line| row >= line.top && row < line.top + line.height)
}

/// `column`, kept inside the line it is used on.
fn clamp_x(column: f32, line: &LineBox) -> f32 {
    column.clamp(line.left, line.left + line.width)
}

/// The next line in the same block, or `None` when the step crosses the block.
fn step_line(current: usize, count: usize, up: bool) -> Option<usize> {
    if up {
        current.checked_sub(1)
    } else {
        (current + 1 < count).then_some(current + 1)
    }
}

/// One visual line of a block, in the paragraph's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LineBox {
    left: f32,
    width: f32,
    top: f32,
    height: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::Point;
    use crate::model::{Block, BlockAttrs, BlockType, Document, GraphemeOffset, Schema};

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    fn editor(blocks: &[(BlockType, &str)]) -> DocumentEditor {
        DocumentEditor::new(
            Document::from_blocks(
                blocks
                    .iter()
                    .map(|(kind, text)| (*kind, BlockAttrs::default(), text.to_string())),
            ),
            Schema::new(TEXT),
        )
    }

    fn ids(editor: &DocumentEditor) -> Vec<BlockId> {
        editor.doc().blocks().iter().map(Block::id).collect()
    }

    fn press(editor: &mut DocumentEditor, key: Key, modifiers: Modifiers) {
        handle_key(editor, &key, modifiers, None);
    }

    /// The key sent to `plugin` as the plugin of `block`.
    fn press_with_plugin(
        editor: &mut DocumentEditor,
        block: BlockId,
        plugin: &dyn KeyPlugin,
        key: Key,
    ) -> bool {
        let holder = ParagraphHolder::default();
        let goal = GoalColumn::default();
        let neighbour = |_: BlockId| None;

        handle_key(
            editor,
            &key,
            Modifiers::empty(),
            Some(CaretLayout {
                block,
                width: 0.0,
                holder: &holder,
                neighbour: &neighbour,
                goal: &goal,
                plugin: Some(plugin),
            }),
        )
    }

    /// A plugin that handles Tab and leaves every other key alone.
    struct SwallowsTab;

    impl KeyPlugin for SwallowsTab {
        fn on_key(&self, _editor: &mut DocumentEditor, key: &Key, _modifiers: Modifiers) -> bool {
            matches!(key, Key::Named(NamedKey::Tab))
        }
    }

    #[test]
    fn a_key_the_plugin_handles_never_reaches_the_default_table() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];

        let handled = press_with_plugin(&mut editor, id, &SwallowsTab, Key::Named(NamedKey::Tab));

        assert!(handled);
        assert_eq!(editor.doc().block(id).unwrap().plain_text(), "hello");
    }

    #[test]
    fn a_key_the_plugin_declines_reaches_the_default_table() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(5),
            },
            false,
        );

        let handled = press_with_plugin(
            &mut editor,
            id,
            &SwallowsTab,
            Key::Named(NamedKey::Backspace),
        );

        assert!(handled);
        assert_eq!(editor.doc().block(id).unwrap().plain_text(), "hell");
    }

    #[test]
    fn control_right_moves_to_the_end_of_the_next_word() {
        let mut editor = editor(&[(TEXT, "xin chào bạn")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::ZERO,
            },
            false,
        );

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowRight),
            Modifiers::CONTROL,
        );
        assert_eq!(editor.caret().index, GraphemeOffset::new(3));

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowRight),
            Modifiers::CONTROL,
        );
        assert_eq!(editor.caret().index, GraphemeOffset::new(8));
    }

    #[test]
    fn control_left_walks_back_over_words_and_spaces() {
        let mut editor = editor(&[(TEXT, "xin chào bạn")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(12),
            },
            false,
        );

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowLeft),
            Modifiers::CONTROL,
        );
        assert_eq!(editor.caret().index, GraphemeOffset::new(9));

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowLeft),
            Modifiers::CONTROL,
        );
        assert_eq!(editor.caret().index, GraphemeOffset::new(4));
    }

    #[test]
    fn control_left_at_the_start_of_a_block_lands_at_the_end_of_the_previous_one() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block_id: ids[1],
                index: GraphemeOffset::ZERO,
            },
            false,
        );

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowLeft),
            Modifiers::CONTROL,
        );

        assert_eq!(
            editor.caret(),
            Point {
                block_id: ids[0],
                index: GraphemeOffset::new(3),
            }
        );
    }

    #[test]
    fn the_caret_steps_over_a_whole_grapheme() {
        let mut editor = editor(&[(TEXT, "👨‍👩‍👧‍👦b")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::ZERO,
            },
            false,
        );

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowRight),
            Modifiers::empty(),
        );
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowRight),
            Modifiers::empty(),
        );
        press(
            &mut editor,
            Key::Named(NamedKey::ArrowRight),
            Modifiers::empty(),
        );
        assert_eq!(editor.caret().index, GraphemeOffset::new(2));
    }

    #[test]
    fn moving_the_caret_into_another_block_asks_for_focus_there() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block_id: ids[0],
                index: GraphemeOffset::new(3),
            },
            false,
        );
        assert_eq!(editor.focus_request(), None);

        press(
            &mut editor,
            Key::Named(NamedKey::ArrowRight),
            Modifiers::empty(),
        );

        assert_eq!(editor.focus_request().map(|(block, _)| block), Some(ids[1]));
    }

    fn lines() -> Vec<LineBox> {
        vec![
            LineBox {
                left: 0.0,
                width: 100.0,
                top: 0.0,
                height: 20.0,
            },
            LineBox {
                left: 0.0,
                width: 100.0,
                top: 20.0,
                height: 20.0,
            },
            LineBox {
                left: 0.0,
                width: 60.0,
                top: 40.0,
                height: 20.0,
            },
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
