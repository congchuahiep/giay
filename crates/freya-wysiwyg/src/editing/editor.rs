//! The document, the caret, the selection and the keys, edited as one unit.
//!
//! Freya's `use_editable` drives one `paragraph()`: its caret, its selection and
//! the keys it handles all belong to a single block. A block editor needs the
//! opposite, one caret and one selection over the whole document, so that state
//! lives here instead, next to the document model.

use std::ops::Range;

use freya::prelude::*;

use crate::model::{Block, BlockId, BlockKind, Document, GraphemeOffset, Mark, Marks};

use super::{CaretMove, Point, Selection};

/// The document, the caret and the selection, edited as one unit.
#[derive(Clone, PartialEq)]
pub struct DocumentEditor {
    doc: Document,
    selection: Selection,
    preedit: Option<(Point, String)>,
    dragging: bool,
    focus_request: Option<(BlockId, u64)>,
    seq: u64,
}

impl DocumentEditor {
    pub(crate) fn new(doc: Document) -> Self {
        let first = doc
            .blocks()
            .first()
            .map(Block::id)
            .expect("a document needs at least one block");

        Self {
            doc,
            selection: Selection::caret(Point {
                block: first,
                index: GraphemeOffset::ZERO,
            }),
            preedit: None,
            dragging: false,
            focus_request: None,
            seq: 0,
        }
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn caret(&self) -> Point {
        self.selection.focus
    }

    pub fn dragging(&self) -> bool {
        self.dragging
    }

    pub fn focus_request(&self) -> Option<(BlockId, u64)> {
        self.focus_request
    }

    /// Where to draw the caret inside `block`, as a grapheme offset.
    ///
    /// The view calls this while rendering one block, so it needs an answer
    /// about that block only: `Some(offset)` when the caret is collapsed inside
    /// it, `None` otherwise (the caret is in another block, or the selection is
    /// not collapsed and the block should draw highlights instead). Returning
    /// the whole `Point` would just repeat the block the caller already holds.
    pub fn caret_offset_in(&self, block: BlockId) -> Option<GraphemeOffset> {
        match self.selection {
            Selection { .. } if !self.selection.is_collapsed() => None,
            selection if selection.focus.block == block => Some(selection.focus.index),
            _ => None,
        }
    }

    /// The part of the selection that falls inside `block`, as grapheme
    /// offsets.
    ///
    /// A selection can span several blocks, but a block can only paint offsets
    /// of its own text, so the selection has to be intersected with it: a
    /// non-empty range for a block the selection touches, `None` for a block it
    /// does not. This is the per-block projection of the one selection, not a
    /// second selection.
    pub fn selection_range_in(&self, block: BlockId) -> Option<Range<GraphemeOffset>> {
        if self.selection.is_collapsed() {
            return None;
        }

        let (start, end) = self.get_selection_points();
        let index = self.doc.index_of(block)?;
        if index < self.doc.index_of(start.block)? || index > self.doc.index_of(end.block)? {
            return None;
        }

        self.local_range(block, start, end)
    }

    /// The composition an input method is showing, as a grapheme offset, when
    /// it belongs to `block`.
    pub fn preedit_in(&self, block: BlockId) -> Option<(GraphemeOffset, &str)> {
        self.preedit.as_ref().and_then(|(point, text)| {
            (point.block == block).then_some((point.index, text.as_str()))
        })
    }

    /// Marks shared by the whole selection, for the toolbar buttons.
    pub fn marks_at_selection(&self) -> Marks {
        let (start, end) = self.get_selection_points();
        if start == end {
            return Marks::default();
        }

        self.block_ids_between(start.block, end.block)
            .into_iter()
            .filter_map(|id| {
                let block = self.doc.block(id)?;
                let range = self.local_range(id, start, end)?;
                Some(block.common_marks(range))
            })
            .reduce(Marks::intersect)
            .unwrap_or_default()
    }

    pub fn active_kind(&self) -> Option<BlockKind> {
        self.doc.block(self.caret().block).map(Block::kind)
    }

    /// Change the kind of every block the selection touches.
    pub fn set_kind(&mut self, kind: BlockKind) {
        for id in self.block_ids_between(
            self.get_selection_points().0.block,
            self.get_selection_points().1.block,
        ) {
            self.doc.set_kind(id, kind);
        }
    }

    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
    }

    pub fn set_preedit(&mut self, text: String) {
        self.preedit = if text.is_empty() {
            None
        } else {
            Some((self.selection.focus, text))
        };
    }

    /// Ask for keyboard focus back on the caret block, after a toolbar press.
    pub fn refocus(&mut self) {
        let block = self.selection.focus.block;
        self.request_focus(block);
    }

    /// Put the caret at `point`, the only way a selection is created or moved.
    ///
    /// `point.index` may come from a click, a key handler or the view, so it is
    /// clamped to the length of its block here. That is what keeps the
    /// `Point::index <= block length` invariant true for the rest of the editor,
    /// which slices text by those offsets and would panic without it.
    ///
    /// `extend` keeps the other end of the selection (Shift+arrow), otherwise
    /// the selection collapses onto `point`. The composition is dropped because
    /// it describes what the input method is writing at the previous caret.
    pub fn place_caret(&mut self, point: Point, extend: bool) {
        let point = self.clamped(point);
        if extend {
            self.selection.focus = point;
        } else {
            self.selection = Selection::caret(point);
        }
        self.preedit = None;
    }

    /// Move the caret one step, optionally extending the selection.
    pub fn move_caret(&mut self, step: CaretMove, extend: bool) {
        if let Some(target) = self.target_for(step) {
            self.place_caret(target, extend);
        }
    }

    pub fn select_all(&mut self) {
        let Some(first) = self.doc.blocks().first() else {
            return;
        };
        let Some(last) = self.doc.blocks().last() else {
            return;
        };

        self.selection = Selection {
            anchor: Point {
                block: first.id(),
                index: GraphemeOffset::ZERO,
            },
            focus: Point {
                block: last.id(),
                index: last.len_graphemes(),
            },
        };
    }

    /// Insert text at the caret, replacing the selection.
    pub fn insert_text(&mut self, text: &str) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block_mut(caret.block) else {
            return;
        };
        let index = block.insert_text(caret.index, text);

        self.selection = Selection::caret(Point {
            block: caret.block,
            index,
        });
        self.preedit = None;
    }

    /// Split the caret block, or leave the heading or list the caret is in when
    /// the block is empty.
    pub fn insert_newline(&mut self) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block) else {
            return;
        };

        if block.is_empty() && block.kind() != BlockKind::Paragraph {
            self.doc.set_kind(caret.block, BlockKind::Paragraph);
            return;
        }

        if let Some(created) = self.doc.split(caret.block, caret.index) {
            self.selection = Selection::caret(Point {
                block: created,
                index: GraphemeOffset::ZERO,
            });
            self.request_focus(created);
        }
    }

    /// Delete the selection, or the grapheme before the caret, or merge the
    /// caret block into the one above it.
    pub fn delete_backward(&mut self) {
        if self.delete_selection() {
            return;
        }

        let caret = self.selection.focus;
        if !caret.index.is_zero() {
            if let Some(block) = self.doc.block_mut(caret.block) {
                block.remove_range(caret.index - 1..caret.index);
            }
            self.selection = Selection::caret(Point {
                block: caret.block,
                index: caret.index - 1,
            });
            return;
        }

        if let Some((previous, index)) = self.doc.merge_with_previous(caret.block) {
            self.selection = Selection::caret(Point {
                block: previous,
                index,
            });
            self.request_focus(previous);
        }
    }

    /// Delete the selection, or the grapheme after the caret, or merge the next
    /// block into this one.
    pub fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block) else {
            return;
        };
        let length = block.len_graphemes();

        if caret.index < length {
            if let Some(block) = self.doc.block_mut(caret.block) {
                block.remove_range(caret.index..caret.index + 1);
            }
            return;
        }

        if let Some(next) = self.doc.next_id(caret.block) {
            self.doc
                .delete_range((caret.block, length), (next, GraphemeOffset::ZERO));
        }
    }

    /// Toggle a mark over the selection.
    pub fn toggle_mark(&mut self, mark: Mark) {
        let (start, end) = self.get_selection_points();
        if start == end {
            return;
        }

        for id in self.block_ids_between(start.block, end.block) {
            let Some(range) = self.local_range(id, start, end) else {
                continue;
            };
            if let Some(block) = self.doc.block_mut(id) {
                block.toggle_mark(range, mark);
            }
        }
    }

    /// Handle one key press. Returns whether the editor used it.
    pub fn handle_key(&mut self, key: &Key, modifiers: Modifiers) -> bool {
        let shift = modifiers.contains(Modifiers::SHIFT);
        let command = modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META);

        match key {
            Key::Named(NamedKey::Enter) if !shift => self.insert_newline(),
            Key::Named(NamedKey::Backspace) => self.delete_backward(),
            Key::Named(NamedKey::Delete) => self.delete_forward(),
            Key::Named(NamedKey::ArrowLeft) => self.move_caret(CaretMove::Left, shift),
            Key::Named(NamedKey::ArrowRight) => self.move_caret(CaretMove::Right, shift),
            Key::Named(NamedKey::ArrowUp) => self.move_caret(CaretMove::Up, shift),
            Key::Named(NamedKey::ArrowDown) => self.move_caret(CaretMove::Down, shift),
            Key::Named(NamedKey::Home) => self.move_caret(CaretMove::Home, shift),
            Key::Named(NamedKey::End) => self.move_caret(CaretMove::End, shift),
            Key::Named(NamedKey::Escape) => self.selection = Selection::caret(self.selection.focus),
            Key::Character(character) if command => {
                return self.handle_command(character);
            }
            Key::Character(character) => self.insert_text(character),
            _ => return false,
        }

        true
    }

    fn handle_command(&mut self, character: &str) -> bool {
        match character.to_ascii_lowercase().as_str() {
            "a" => self.select_all(),
            "b" => self.toggle_mark(Mark::Bold),
            "i" => self.toggle_mark(Mark::Italic),
            "e" => self.toggle_mark(Mark::Code),
            _ => return false,
        }

        true
    }

    /// Remove the selected text, if any.
    fn delete_selection(&mut self) -> bool {
        if self.selection.is_collapsed() {
            return false;
        }

        let (start, end) = self.get_selection_points();
        let Some((block, index)) = self
            .doc
            .delete_range((start.block, start.index), (end.block, end.index))
        else {
            return false;
        };

        self.selection = Selection::caret(Point { block, index });
        true
    }

    /// The selection as `start` and `end` [`Point`]s in document order.
    ///
    /// Drag up or left and `focus` comes before `anchor`; every range operation
    /// wants the ordered pair, so it is computed here once instead of at each
    /// call site.
    fn get_selection_points(&self) -> (Point, Point) {
        let (start, end) = self.doc.sorted(
            (self.selection.anchor.block, self.selection.anchor.index),
            (self.selection.focus.block, self.selection.focus.index),
        );

        (
            Point {
                block: start.0,
                index: start.1,
            },
            Point {
                block: end.0,
                index: end.1,
            },
        )
    }

    /// Return all the block id in `start` and `end` blocks range
    fn block_ids_between(&self, start: BlockId, end: BlockId) -> Vec<BlockId> {
        let (Some(start_index), Some(end_index)) =
            (self.doc.index_of(start), self.doc.index_of(end))
        else {
            return Vec::new();
        };

        self.doc.blocks()[start_index..=end_index]
            .iter()
            .map(Block::id)
            .collect()
    }

    /// Intersect an ordered selection with one block, described in that block's
    /// own grapheme offsets.
    fn local_range(
        &self,
        block: BlockId,
        start: Point,
        end: Point,
    ) -> Option<Range<GraphemeOffset>> {
        let length = self.doc.block(block)?.len_graphemes();
        let from = if block == start.block {
            start.index
        } else {
            GraphemeOffset::ZERO
        };
        let to = if block == end.block {
            end.index
        } else {
            length
        };
        (from < to).then_some(from..to)
    }

    /// Return the next [`Point`] base on [`CaretMove`] and current selection state
    fn target_for(&self, caret_move: CaretMove) -> Option<Point> {
        let caret = self.selection.focus;
        let length = self.doc.block(caret.block)?.len_graphemes();
        let index_in = |block: BlockId| {
            self.doc
                .block(block)
                .map(|block| caret.index.min(block.len_graphemes()))
                .unwrap_or(GraphemeOffset::ZERO)
        };

        match caret_move {
            CaretMove::Left if !caret.index.is_zero() => Some(Point {
                block: caret.block,
                index: caret.index - 1,
            }),
            CaretMove::Left => self.doc.previous_id(caret.block).map(|block| Point {
                block,
                index: self
                    .doc
                    .block(block)
                    .map(Block::len_graphemes)
                    .unwrap_or(GraphemeOffset::ZERO),
            }),
            CaretMove::Right if caret.index < length => Some(Point {
                block: caret.block,
                index: caret.index + 1,
            }),
            CaretMove::Right => self.doc.next_id(caret.block).map(|block| Point {
                block,
                index: GraphemeOffset::ZERO,
            }),
            CaretMove::Up => self.doc.previous_id(caret.block).map(|block| Point {
                block,
                index: index_in(block),
            }),
            CaretMove::Down => self.doc.next_id(caret.block).map(|block| Point {
                block,
                index: index_in(block),
            }),
            CaretMove::Home => Some(Point {
                block: caret.block,
                index: GraphemeOffset::ZERO,
            }),
            CaretMove::End => Some(Point {
                block: caret.block,
                index: length,
            }),
        }
    }

    /// Clamp `point.index` to the length of the block it names.
    ///
    /// A point can arrive longer than its block: the caret sits at the end of a
    /// long line and the user presses Up into a shorter one, or the block shrank
    /// because text was deleted. Without clamping, the next slice of the block
    /// by that offset would be out of bounds.
    fn clamped(&self, point: Point) -> Point {
        let index = self
            .doc
            .block(point.block)
            .map(|block| point.index.min(block.len_graphemes()))
            .unwrap_or(GraphemeOffset::ZERO);

        Point {
            block: point.block,
            index,
        }
    }

    fn request_focus(&mut self, block: BlockId) {
        self.seq += 1;
        self.focus_request = Some((block, self.seq));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::{CaretMove, Point};
    use crate::model::{Block, BlockKind, Document};

    fn editor(blocks: &[(BlockKind, &str)]) -> DocumentEditor {
        DocumentEditor::new(Document::from_blocks(
            blocks.iter().map(|(kind, text)| (*kind, text.to_string())),
        ))
    }

    fn ids(editor: &DocumentEditor) -> Vec<BlockId> {
        editor.doc().blocks().iter().map(Block::id).collect()
    }

    fn text_of(editor: &DocumentEditor, id: BlockId) -> String {
        editor.doc().block(id).unwrap().plain_text()
    }

    #[test]
    fn typing_lands_at_the_caret_and_moves_it() {
        let mut editor = editor(&[(BlockKind::Paragraph, "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(2),
            },
            false,
        );

        editor.insert_text("XY");

        assert_eq!(text_of(&editor, id), "heXYllo");
        assert_eq!(
            editor.caret(),
            Point {
                block: id,
                index: GraphemeOffset::new(4)
            }
        );
    }

    #[test]
    fn shift_down_extends_the_selection_into_the_next_block() {
        let mut editor = editor(&[(BlockKind::Paragraph, "one"), (BlockKind::Paragraph, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block: ids[0],
                index: GraphemeOffset::new(1),
            },
            false,
        );

        editor.move_caret(CaretMove::Down, true);

        assert_eq!(
            editor.selection_range_in(ids[0]),
            Some(GraphemeOffset::new(1)..GraphemeOffset::new(3))
        );
        assert_eq!(
            editor.selection_range_in(ids[1]),
            Some(GraphemeOffset::ZERO..GraphemeOffset::new(1))
        );
    }

    #[test]
    fn backspace_at_the_start_merges_into_the_block_above() {
        let mut editor = editor(&[(BlockKind::Paragraph, "one"), (BlockKind::Paragraph, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block: ids[1],
                index: GraphemeOffset::ZERO,
            },
            false,
        );

        editor.delete_backward();

        assert_eq!(editor.doc().blocks().len(), 1);
        assert_eq!(text_of(&editor, ids[0]), "onetwo");
        assert_eq!(
            editor.caret(),
            Point {
                block: ids[0],
                index: GraphemeOffset::new(3)
            }
        );
    }

    #[test]
    fn deleting_a_selection_across_blocks_removes_it() {
        let mut editor = editor(&[
            (BlockKind::Paragraph, "one"),
            (BlockKind::Paragraph, "two"),
            (BlockKind::Paragraph, "three"),
        ]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block: ids[0],
                index: GraphemeOffset::new(1),
            },
            false,
        );
        editor.place_caret(
            Point {
                block: ids[2],
                index: GraphemeOffset::new(2),
            },
            true,
        );

        editor.delete_backward();

        assert_eq!(editor.doc().blocks().len(), 1);
        assert_eq!(text_of(&editor, ids[0]), "oree");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn enter_splits_the_block_and_asks_for_focus() {
        let mut editor = editor(&[(BlockKind::Heading(2), "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(2),
            },
            false,
        );

        editor.insert_newline();

        let ids = ids(&editor);
        assert_eq!(ids.len(), 2);
        assert_eq!(text_of(&editor, ids[0]), "he");
        assert_eq!(text_of(&editor, ids[1]), "llo");
        assert_eq!(
            editor.doc().block(ids[1]).unwrap().kind(),
            BlockKind::Paragraph
        );
        assert_eq!(
            editor.caret(),
            Point {
                block: ids[1],
                index: GraphemeOffset::ZERO
            }
        );
        assert!(editor.focus_request().is_some());
    }

    #[test]
    fn enter_on_an_empty_list_item_leaves_the_list() {
        let mut editor = editor(&[(BlockKind::Bulleted, "")]);
        let id = ids(&editor)[0];

        editor.insert_newline();

        assert_eq!(editor.doc().blocks().len(), 1);
        assert_eq!(editor.doc().block(id).unwrap().kind(), BlockKind::Paragraph);
    }

    #[test]
    fn a_mark_only_covers_the_selection() {
        let mut editor = editor(&[(BlockKind::Paragraph, "abcdef")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(2),
            },
            false,
        );
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(4),
            },
            true,
        );

        editor.toggle_mark(Mark::Bold);

        let runs = editor.doc().block(id).unwrap().runs();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].text, "ab");
        assert!(runs[1].marks.bold);
        assert_eq!(runs[1].text, "cd");
        assert_eq!(runs[2].text, "ef");
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut editor = editor(&[(BlockKind::Paragraph, "hello world")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(6),
            },
            false,
        );
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(11),
            },
            true,
        );

        editor.insert_text("there");

        assert_eq!(text_of(&editor, id), "hello there");
    }

    #[test]
    fn the_caret_steps_over_whole_graphemes() {
        let mut editor = editor(&[(BlockKind::Paragraph, "👨‍👩‍👧‍👦b")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::ZERO,
            },
            false,
        );

        editor.move_caret(CaretMove::Right, false);
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));

        editor.move_caret(CaretMove::Right, false);
        editor.move_caret(CaretMove::Right, false);
        assert_eq!(editor.caret().index, GraphemeOffset::new(2));
    }

    #[test]
    fn backspace_removes_a_whole_grapheme() {
        let mut editor = editor(&[(BlockKind::Paragraph, "a👨‍👩‍👧‍👦")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(2),
            },
            false,
        );

        editor.delete_backward();

        assert_eq!(text_of(&editor, id), "a");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn typing_a_combining_mark_leaves_the_caret_inside_its_grapheme() {
        let mut editor = editor(&[(BlockKind::Paragraph, "e")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block: id,
                index: GraphemeOffset::new(1),
            },
            false,
        );

        editor.insert_text("\u{0302}");

        assert_eq!(text_of(&editor, id), "e\u{0302}");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }
}
