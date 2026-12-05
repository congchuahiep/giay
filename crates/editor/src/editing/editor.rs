//! The document, the caret, the selection and the keys, edited as one unit.
//!
//! Freya's `use_editable` drives one `paragraph()`: its caret, its selection and
//! the keys it handles all belong to a single block. A block editor needs the
//! opposite, one caret and one selection over the whole document, so that state
//! lives here instead, next to the document model.

use std::ops::Range;

use crate::model::{
    Block, BlockAttrs, BlockId, BlockType, Document, GraphemeOffset, Mark, Marks, Schema,
};

use super::{Point, Selection};

/// The document, the caret and the selection, edited as one unit.
#[derive(Clone, PartialEq)]
pub struct DocumentEditor {
    doc: Document,
    schema: Schema,
    selection: Selection,
    preedit: Option<(Point, String)>,
    dragging: bool,
    focus_request: Option<(BlockId, u64)>,
    seq: u64,
}

impl DocumentEditor {
    /// The editor for `doc`, with the block rules `schema` gives.
    pub fn new(doc: Document, schema: Schema) -> Self {
        let first = doc
            .blocks()
            .first()
            .map(Block::id)
            .expect("This document is corrupted, it needs at least one block!");

        Self {
            doc,
            schema,
            selection: Selection::caret(Point {
                block_id: first,
                index: GraphemeOffset::ZERO,
            }),
            preedit: None,
            dragging: false,
            focus_request: None,
            seq: 0,
        }
    }
}

impl DocumentEditor {
    /// Return the block the caret sits in, if there is one.
    pub fn block_at_caret(&self) -> Option<&Block> {
        self.doc.block(self.caret().block_id)
    }

    /// Returns the kind of the current caret block, if there is one.
    pub fn block_kind_at_caret(&self) -> Option<BlockType> {
        self.block_at_caret().map(Block::kind)
    }

    /// Returns the current caret position.
    pub fn caret(&self) -> Point {
        self.selection.focus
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
            selection if selection.focus.block_id == block => Some(selection.focus.index),
            _ => None,
        }
    }

    /// Returns the document being edited.
    pub fn doc(&self) -> &Document {
        &self.doc
    }

    /// Returns whether the editor is currently dragging.
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// Returns the current focus request, if there is one.
    pub fn focus_request(&self) -> Option<(BlockId, u64)> {
        self.focus_request
    }

    /// Split the caret block, or leave the heading or list the caret is in when
    /// the block is empty.
    pub fn insert_newline(&mut self) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block_id) else {
            return;
        };
        let kind = block.kind();
        let is_empty = block.is_empty();
        let inherited = block.attrs().clone();

        if is_empty && kind != self.schema.default_kind() {
            self.doc.set_kind(
                caret.block_id,
                self.schema.default_kind(),
                BlockAttrs::default(),
            );
            return;
        }

        let continuation = self.schema.continuation(kind);
        let attrs = if continuation == kind {
            inherited
        } else {
            BlockAttrs::default()
        };

        if let Some(created) = self
            .doc
            .split(caret.block_id, caret.index, continuation, attrs)
        {
            self.selection = Selection::caret(Point {
                block_id: created,
                index: GraphemeOffset::ZERO,
            });
            self.request_focus(created);
        }
    }

    /// Insert text at the caret, replacing the selection.
    pub fn insert_text(&mut self, text: &str) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block_mut(caret.block_id) else {
            return;
        };
        let index = block.insert_text(caret.index, text);

        self.selection = Selection::caret(Point {
            block_id: caret.block_id,
            index,
        });
        self.preedit = None;
    }

    /// Returns the marks that cover the entire selection, for the toolbar to
    /// show which formats are active.
    ///
    /// A mark counts only when every block the selection touches has it over the
    /// whole selected range in that block.
    pub fn marks_at_selection(&self) -> Marks {
        let (start, end) = self.get_selection_points();
        if start == end {
            return Marks::default();
        }

        self.block_ids_between(start.block_id, end.block_id)
            .into_iter()
            .filter_map(|id| {
                let block = self.doc.block(id)?;
                let range = self.local_range(id, start, end)?;
                Some(block.common_marks(range))
            })
            .reduce(Marks::intersect)
            .unwrap_or_default()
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
        let previous = self.selection.focus.block_id;
        let point = self.clamped(point);
        if extend {
            self.selection.focus = point;
        } else {
            self.selection = Selection::caret(point);
        }
        if point.block_id != previous {
            self.focus_caret();
        }
        self.preedit = None;
    }

    /// The composition an input method is showing, as a grapheme offset, when
    /// it belongs to `block`.
    pub fn preedit_in(&self, block: BlockId) -> Option<(GraphemeOffset, &str)> {
        self.preedit.as_ref().and_then(|(point, text)| {
            (point.block_id == block).then_some((point.index, text.as_str()))
        })
    }

    /// Ask for keyboard focus back on the caret block, after a toolbar press.
    pub fn refocus(&mut self) {
        let block = self.selection.focus.block_id;
        self.request_focus(block);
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
        if index < self.doc.index_of(start.block_id)? || index > self.doc.index_of(end.block_id)? {
            return None;
        }

        self.local_range(block, start, end)
    }

    /// Change the kind and the attributes of every block the selection touches.
    pub fn set_block_kind_at_selection(&mut self, kind: BlockType, attrs: BlockAttrs) {
        for id in self.block_ids_between(
            self.get_selection_points().0.block_id,
            self.get_selection_points().1.block_id,
        ) {
            self.doc.set_kind(id, kind, attrs.clone());
        }
    }

    /// Sets whether the editor is currently dragging.
    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
    }

    /// Sets the preedit text for the editor.
    pub fn set_preedit(&mut self, text: String) {
        self.preedit = if text.is_empty() {
            None
        } else {
            Some((self.selection.focus, text))
        };
    }

    /// Toggle a mark over the selection.
    pub fn toggle_mark_at_selection(&mut self, mark: Mark) {
        let (start, end) = self.get_selection_points();
        if start == end {
            return;
        }

        for id in self.block_ids_between(start.block_id, end.block_id) {
            let Some(range) = self.local_range(id, start, end) else {
                continue;
            };
            if let Some(block) = self.doc.block_mut(id) {
                block.toggle_mark(range, mark);
            }
        }
    }
}

impl DocumentEditor {
    /// Delete the selection, or the grapheme before the caret, or merge the caret block into the
    /// one above it or change the block kind to Paragraph if the caret is at the start of a
    /// special block.
    pub(crate) fn delete_backward(&mut self) {
        if self.delete_selection() {
            return;
        }

        let caret = self.selection.focus;
        if !caret.index.is_zero() {
            if let Some(block) = self.doc.block_mut(caret.block_id) {
                block.remove_range(caret.index - 1..caret.index);
            }
            self.selection = Selection::caret(Point {
                block_id: caret.block_id,
                index: caret.index - 1,
            });
            return;
        }

        if self.block_kind_at_caret() != Some(self.schema.default_kind()) {
            self.set_block_kind_at_selection(self.schema.default_kind(), BlockAttrs::default());
            return;
        }

        if let Some((previous, index)) = self.doc.merge_with_previous(caret.block_id) {
            self.selection = Selection::caret(Point {
                block_id: previous,
                index,
            });
            self.request_focus(previous);
        }
    }

    /// Delete the selection, or the grapheme after the caret, or merge the next
    /// block into this one.
    pub(crate) fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block_id) else {
            return;
        };
        let length = block.len_graphemes();

        if caret.index < length {
            if let Some(block) = self.doc.block_mut(caret.block_id) {
                block.remove_range(caret.index..caret.index + 1);
            }
            return;
        }

        if let Some(next) = self.doc.next_id(caret.block_id) {
            self.doc
                .delete_range((caret.block_id, length), (next, GraphemeOffset::ZERO));
        }
    }

    /// Select the whole document.
    pub(crate) fn select_all(&mut self) {
        let Some(first) = self.doc.blocks().first() else {
            return;
        };
        let Some(last) = self.doc.blocks().last() else {
            return;
        };

        self.selection = Selection {
            anchor: Point {
                block_id: first.id(),
                index: GraphemeOffset::ZERO,
            },
            focus: Point {
                block_id: last.id(),
                index: last.len_graphemes(),
            },
        };
        self.focus_caret();
    }
}

impl DocumentEditor {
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

    /// Clamp `point.index` to the length of the block it names.
    ///
    /// A point can arrive longer than its block: the caret sits at the end of a
    /// long line and the user presses Up into a shorter one, or the block shrank
    /// because text was deleted. Without clamping, the next slice of the block
    /// by that offset would be out of bounds.
    fn clamped(&self, point: Point) -> Point {
        let index = self
            .doc
            .block(point.block_id)
            .map(|block| point.index.min(block.len_graphemes()))
            .unwrap_or(GraphemeOffset::ZERO);

        Point {
            block_id: point.block_id,
            index,
        }
    }

    /// Remove the selected text, if any.
    fn delete_selection(&mut self) -> bool {
        if self.selection.is_collapsed() {
            return false;
        }

        let (start, end) = self.get_selection_points();
        let Some((block, index)) = self
            .doc
            .delete_range((start.block_id, start.index), (end.block_id, end.index))
        else {
            return false;
        };

        let previous = self.selection.focus.block_id;
        self.selection = Selection::caret(Point {
            block_id: block,
            index,
        });
        if block != previous {
            self.focus_caret();
        }
        true
    }

    /// Ask for keyboard focus on the block holding the caret.
    ///
    /// The view draws a caret only inside the focused block, so focus has to
    /// follow the caret whenever a command moves it to another block.
    fn focus_caret(&mut self) {
        let block = self.selection.focus.block_id;
        self.request_focus(block);
    }

    /// The selection as `start` and `end` [`Point`]s in document order.
    ///
    /// Drag up or left and `focus` comes before `anchor`; every range operation
    /// wants the ordered pair, so it is computed here once instead of at each
    /// call site.
    fn get_selection_points(&self) -> (Point, Point) {
        let (start, end) = self.doc.sorted(
            (self.selection.anchor.block_id, self.selection.anchor.index),
            (self.selection.focus.block_id, self.selection.focus.index),
        );

        (
            Point {
                block_id: start.0,
                index: start.1,
            },
            Point {
                block_id: end.0,
                index: end.1,
            },
        )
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
        let from = if block == start.block_id {
            start.index
        } else {
            GraphemeOffset::ZERO
        };
        let to = if block == end.block_id {
            end.index
        } else {
            length
        };
        (from < to).then_some(from..to)
    }

    fn request_focus(&mut self, block: BlockId) {
        self.seq += 1;
        self.focus_request = Some((block, self.seq));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Block, BlockRule, BlockType, Document, Schema};

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A schema with no rules, so Enter always starts the default kind.
    fn schema() -> Schema {
        Schema::new(TEXT)
    }

    fn editor(blocks: &[(BlockType, &str)]) -> DocumentEditor {
        DocumentEditor::new(
            Document::from_blocks(
                blocks
                    .iter()
                    .map(|(kind, text)| (*kind, BlockAttrs::default(), text.to_string())),
            ),
            schema(),
        )
    }

    fn ids(editor: &DocumentEditor) -> Vec<BlockId> {
        editor.doc().blocks().iter().map(Block::id).collect()
    }

    fn text_of(editor: &DocumentEditor, id: BlockId) -> String {
        editor.doc().block(id).unwrap().plain_text()
    }

    #[test]
    fn typing_lands_at_the_caret_and_moves_it() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(2),
            },
            false,
        );

        editor.insert_text("XY");

        assert_eq!(text_of(&editor, id), "heXYllo");
        assert_eq!(
            editor.caret(),
            Point {
                block_id: id,
                index: GraphemeOffset::new(4)
            }
        );
    }

    #[test]
    fn shift_extends_the_selection_into_the_next_block() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block_id: ids[0],
                index: GraphemeOffset::new(1),
            },
            false,
        );

        editor.place_caret(
            Point {
                block_id: ids[1],
                index: GraphemeOffset::new(1),
            },
            true,
        );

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
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block_id: ids[1],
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
                block_id: ids[0],
                index: GraphemeOffset::new(3)
            }
        );
    }

    #[test]
    fn deleting_a_selection_across_blocks_removes_it() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two"), (TEXT, "three")]);
        let ids = ids(&editor);
        editor.place_caret(
            Point {
                block_id: ids[0],
                index: GraphemeOffset::new(1),
            },
            false,
        );
        editor.place_caret(
            Point {
                block_id: ids[2],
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
        let mut editor = editor(&[(BlockType::new("heading"), "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(2),
            },
            false,
        );

        editor.insert_newline();

        let ids = ids(&editor);
        assert_eq!(ids.len(), 2);
        assert_eq!(text_of(&editor, ids[0]), "he");
        assert_eq!(text_of(&editor, ids[1]), "llo");
        assert_eq!(editor.doc().block(ids[1]).unwrap().kind(), TEXT);
        assert_eq!(
            editor.caret(),
            Point {
                block_id: ids[1],
                index: GraphemeOffset::ZERO
            }
        );
        assert!(editor.focus_request().is_some());
    }

    #[test]
    fn enter_in_a_continuing_kind_keeps_the_kind_and_its_attributes() {
        let list = BlockType::new("list");
        let mut schema = schema();
        schema.insert(
            list,
            BlockRule {
                is_continuation: true,
            },
        );
        let mut editor = DocumentEditor::new(
            Document::from_blocks([(
                list,
                BlockAttrs::default().with_flag("ordered", true),
                "one".to_string(),
            )]),
            schema,
        );
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(3),
            },
            false,
        );

        editor.insert_newline();

        let created = ids(&editor)[1];
        let block = editor.doc().block(created).unwrap();
        assert_eq!(block.kind(), list);
        assert_eq!(block.attrs().flag("ordered"), Some(true));
    }

    #[test]
    fn enter_on_an_empty_list_item_leaves_the_list() {
        let mut editor = editor(&[(BlockType::new("list"), "")]);
        let id = ids(&editor)[0];

        editor.insert_newline();

        assert_eq!(editor.doc().blocks().len(), 1);
        assert_eq!(editor.doc().block(id).unwrap().kind(), TEXT);
    }

    #[test]
    fn a_mark_only_covers_the_selection() {
        let mut editor = editor(&[(TEXT, "abcdef")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(2),
            },
            false,
        );
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(4),
            },
            true,
        );

        editor.toggle_mark_at_selection(Mark::Bold);

        let runs = editor.doc().block(id).unwrap().runs();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].text, "ab");
        assert!(runs[1].marks.bold);
        assert_eq!(runs[1].text, "cd");
        assert_eq!(runs[2].text, "ef");
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut editor = editor(&[(TEXT, "hello world")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(6),
            },
            false,
        );
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(11),
            },
            true,
        );

        editor.insert_text("there");

        assert_eq!(text_of(&editor, id), "hello there");
    }

    #[test]
    fn backspace_removes_a_whole_grapheme() {
        let mut editor = editor(&[(TEXT, "a👨‍👩‍👧‍👦")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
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
        let mut editor = editor(&[(TEXT, "e")]);
        let id = ids(&editor)[0];
        editor.place_caret(
            Point {
                block_id: id,
                index: GraphemeOffset::new(1),
            },
            false,
        );

        editor.insert_text("\u{0302}");

        assert_eq!(text_of(&editor, id), "e\u{0302}");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }
}
