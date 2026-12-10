//! The document, the caret, the selection and the keys, edited as one unit.
//!
//! Freya's `use_editable` drives one `paragraph()`: its caret, its selection and
//! the keys it handles all belong to a single block. A block editor needs the
//! opposite, one caret and one selection over the whole document, so that state
//! lives here instead, next to the document model.

use std::ops::Range;

use crate::model::{
    Block, BlockAttrs, BlockData, BlockId, BlockType, Document, GraphemeOffset, Inline, InlineAtom,
    InlineText, Mark, Marks, Schema, len_graphemes,
};

use super::{Point, Selection};

/// The document, the caret and the selection, edited as one unit.
#[derive(Clone, PartialEq)]
pub struct Editor {
    pub(super) doc: Document,
    pub(super) schema: Schema,
    selection: Selection,
    preedit: Option<(Point, String)>,
    dragging: bool,
    focus_request: Option<(BlockId, u64)>,
    seq: u64,
}

impl Editor {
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
            selection: Selection::caret(Point { block_id: first, index: GraphemeOffset::ZERO }),
            preedit: None,
            dragging: false,
            focus_request: None,
            seq: 0,
        }
    }
}

impl Editor {
    /// Return the block the caret sits in, if there is one.
    pub fn block_at_caret(&self) -> Option<&Block> {
        self.doc.block(self.caret().block_id)
    }

    /// Return all the block id in `start` and `end` blocks range
    pub fn block_ids_between(&self, start: BlockId, end: BlockId) -> Vec<BlockId> {
        let (Some(start_index), Some(end_index)) =
            (self.doc.block_index(start), self.doc.block_index(end))
        else {
            return Vec::new();
        };

        self.doc.blocks()[start_index..=end_index].iter().map(Block::id).collect()
    }

    /// Returns the kind of the current caret block, if there is one.
    pub fn block_kind_at_caret(&self) -> Option<BlockType> {
        self.block_at_caret().map(Block::kind)
    }

    /// The grapheme length of `block`, if the document holds it.
    pub fn block_len(&self, block: BlockId) -> Option<GraphemeOffset> {
        self.doc.block(block).map(Block::len_graphemes)
    }

    /// The text `block` is measured and indexed by, if the document holds it.
    pub fn block_text(&self, block: BlockId) -> Option<String> {
        self.doc.block(block).map(Block::text)
    }

    /// The blocks the selection covers, with the boundary blocks cut down to the
    /// selected range.
    pub fn blocks_at_selection(&self) -> Vec<Block> {
        let (start, end) = self.get_selection_points();
        if start == end {
            return Vec::new();
        }

        let mut blocks = Vec::new();
        for id in self.block_ids_between(start.block_id, end.block_id) {
            let Some(block) = self.doc.block(id) else {
                continue;
            };
            let Some(range) = self.local_range(id, start, end) else {
                continue;
            };

            let mut inlines = block.inlines().to_vec();
            Self::split_off(&mut inlines, range.end);
            let selected = Self::split_off(&mut inlines, range.start);

            let mut selected_block = Block::new(block.id(), block.kind());
            selected_block.attrs = block.attrs().clone();
            selected_block.inlines = selected;
            blocks.push(selected_block);
        }

        blocks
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

    /// The kind a new block gets when its kind has no rule of its own.
    pub fn default_kind(&self) -> BlockType {
        self.schema.default_kind()
    }

    /// Delete everything between two points, merging the two boundary blocks into
    /// the first one. Returns where the caret belongs afterwards.
    pub fn delete_across_blocks_at(
        &mut self,
        start: (BlockId, GraphemeOffset),
        end: (BlockId, GraphemeOffset),
    ) -> Option<(BlockId, GraphemeOffset)> {
        let (start, end) = self.doc.order_points(start, end);
        let start_index = self.doc.block_index(start.0)?;
        let end_index = self.doc.block_index(end.0)?;

        if start_index == end_index {
            Self::remove_range(&mut self.doc.blocks[start_index].inlines, start.1..end.1);
            return Some(start);
        }

        let tail = Self::split_off(&mut self.doc.blocks[end_index].inlines, end.1);
        Self::remove_range(&mut self.doc.blocks[start_index].inlines, start.1..GraphemeOffset::END);
        self.doc.blocks[start_index].inlines.extend(tail);
        Self::normalize(&mut self.doc.blocks[start_index].inlines);
        self.doc.blocks.drain(start_index + 1..=end_index);

        Some(start)
    }

    /// Delete the selection, or the grapheme before the caret, or merge the caret block into the
    /// one above it or change the block kind to Paragraph if the caret is at the start of a
    /// special block.
    pub fn delete_backward(&mut self) {
        if self.delete_selection() {
            return;
        }

        if self.is_void_at_caret() {
            let block = self.selection.focus.block_id;
            if let Some(point) = self.delete_block_at(block) {
                self.place_caret(point, false);
            }
            return;
        }

        let caret = self.selection.focus;
        if !caret.index.is_zero() {
            self.remove_range_at(caret.block_id, caret.index - 1..caret.index);
            self.selection =
                Selection::caret(Point { block_id: caret.block_id, index: caret.index - 1 });
            return;
        }

        if self.block_kind_at_caret() != Some(self.schema.default_kind()) {
            self.set_block_kind(self.schema.default_kind(), BlockAttrs::default());
            return;
        }

        if let Some((previous, index)) = self.merge_block_into_previous_at(caret.block_id) {
            self.selection = Selection::caret(Point { block_id: previous, index });
            self.request_focus(previous);
        }
    }

    /// Remove `block`, returning where the caret belongs afterwards.
    pub fn delete_block_at(&mut self, block: BlockId) -> Option<Point> {
        let index = self.doc.block_index(block)?;
        self.doc.blocks.remove(index);

        if self.doc.blocks.is_empty() {
            let id = self.allocate_id();
            self.doc.blocks.push(Block::new(id, self.schema.default_kind()));
            return Some(Point { block_id: id, index: GraphemeOffset::ZERO });
        }

        if let Some(previous) = index.checked_sub(1).and_then(|index| self.doc.blocks.get(index)) {
            return Some(Point { block_id: previous.id(), index: previous.len_graphemes() });
        }

        self.doc
            .blocks
            .first()
            .map(|block| Point { block_id: block.id(), index: GraphemeOffset::ZERO })
    }

    /// Delete the selection, or the grapheme after the caret, or merge the next
    /// block into this one.
    pub fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }

        if self.is_void_at_caret() {
            let block = self.selection.focus.block_id;
            if let Some(point) = self.delete_block_at(block) {
                self.place_caret(point, false);
            }
            return;
        }

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block_id) else {
            return;
        };
        let length = block.len_graphemes();

        if caret.index < length {
            self.remove_range_at(caret.block_id, caret.index..caret.index + 1);
            return;
        }

        if let Some(next) = self.doc.next_block_id(caret.block_id) {
            self.delete_across_blocks_at((caret.block_id, length), (next, GraphemeOffset::ZERO));
        }
    }

    /// Remove the selected text, if any.
    pub fn delete_selection(&mut self) -> bool {
        if self.selection.is_collapsed() {
            return false;
        }

        let (start, end) = self.get_selection_points();
        let Some((block, index)) =
            self.delete_across_blocks_at((start.block_id, start.index), (end.block_id, end.index))
        else {
            return false;
        };

        let previous = self.selection.focus.block_id;
        self.selection = Selection::caret(Point { block_id: block, index });
        if block != previous {
            self.focus_caret();
        }
        true
    }

    /// Returns the document being edited.
    pub fn document(&self) -> &Document {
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

    /// The selection as `start` and `end` [`Point`]s in document order.
    ///
    /// Drag up or left and `focus` comes before `anchor`; every range operation
    /// wants the ordered pair, so it is computed here once instead of at each
    /// call site.
    pub fn get_selection_points(&self) -> (Point, Point) {
        let (start, end) = self.doc.order_points(
            (self.selection.anchor.block_id, self.selection.anchor.index),
            (self.selection.focus.block_id, self.selection.focus.index),
        );

        (Point { block_id: start.0, index: start.1 }, Point { block_id: end.0, index: end.1 })
    }

    /// Insert an atom at the caret, replacing the selection.
    pub fn insert_atom(&mut self, atom: InlineAtom) {
        if self.is_void_at_caret() {
            return;
        }

        self.delete_selection();

        let caret = self.selection.focus;
        if let Some(index) = self.insert_atom_at(caret.block_id, caret.index, atom) {
            self.selection = Selection::caret(Point { block_id: caret.block_id, index });
        }
        self.preedit = None;
    }

    /// Insert an atom at a grapheme offset in `block`, returning the offset just
    /// past it.
    pub fn insert_atom_at(
        &mut self,
        block: BlockId,
        index: GraphemeOffset,
        atom: InlineAtom,
    ) -> Option<GraphemeOffset> {
        let target = self.block_mut(block)?;
        let mut tail = Self::split_off(&mut target.inlines, index);
        target.inlines.push(Inline::Atom(atom));
        target.inlines.append(&mut tail);
        Self::normalize(&mut target.inlines);
        Some(index + 1)
    }

    /// Insert `blocks` at the caret, replacing the selection, and leave the caret
    /// after the pasted text.
    pub fn insert_blocks(&mut self, blocks: Vec<BlockData>) {
        if blocks.is_empty() {
            return;
        }

        self.delete_selection();
        let caret = self.caret();
        let Some(index) = self.doc.block_index(caret.block_id) else {
            return;
        };

        let tail = Self::split_off(&mut self.doc.blocks[index].inlines, caret.index);
        let was_empty = self.doc.blocks[index].is_empty();

        let mut blocks = blocks.into_iter();
        let first = blocks.next().expect("blocks is not empty");
        if was_empty {
            self.doc.blocks[index].kind = first.kind;
            self.doc.blocks[index].attrs = first.attrs;
        }
        self.doc.blocks[index].inlines.extend(first.inlines);

        let mut last = index;
        for block in blocks {
            let id = self.allocate_id();
            let mut created = Block::new(id, block.kind);
            created.attrs = block.attrs;
            created.inlines = block.inlines;
            last += 1;
            self.doc.blocks.insert(last, created);
        }

        let length = self.doc.blocks[last].len_graphemes();
        self.doc.blocks[last].inlines.extend(tail);
        Self::normalize(&mut self.doc.blocks[last].inlines);

        let point = Point { block_id: self.doc.blocks[last].id(), index: length };
        self.place_caret(point, false);
        self.request_focus(point.block_id);
    }

    /// Split the caret block, or leave the heading or list the caret is in when
    /// the block is empty.
    ///
    /// The new block keeps the kind a continuation rule names and starts with no
    /// attributes, so `Enter` never carries the state of the block above.
    pub fn insert_newline(&mut self) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block_id) else {
            return;
        };
        let kind = block.kind();
        let is_empty = block.is_empty();

        if self.schema.is_void(kind) {
            if let Some(created) = self.split_block_at(
                caret.block_id,
                GraphemeOffset::ZERO,
                self.schema.default_kind(),
                BlockAttrs::default(),
            ) {
                self.selection =
                    Selection::caret(Point { block_id: created, index: GraphemeOffset::ZERO });
                self.request_focus(created);
            }
            return;
        }

        if is_empty && kind != self.schema.default_kind() {
            self.set_block_kind_at(
                caret.block_id,
                self.schema.default_kind(),
                BlockAttrs::default(),
            );
            return;
        }

        let continuation = self.schema.continuation(kind);

        if let Some(created) =
            self.split_block_at(caret.block_id, caret.index, continuation, BlockAttrs::default())
        {
            self.selection =
                Selection::caret(Point { block_id: created, index: GraphemeOffset::ZERO });
            self.request_focus(created);
        }
    }

    /// Insert text at the caret, replacing the selection.
    pub fn insert_text(&mut self, text: &str) {
        if self.is_void_at_caret() {
            return;
        }

        self.delete_selection();

        let caret = self.selection.focus;
        let Some(index) = self.insert_text_at(caret.block_id, caret.index, text) else {
            return;
        };

        self.selection = Selection::caret(Point { block_id: caret.block_id, index });
        self.preedit = None;
    }

    /// Insert text at a grapheme offset in `block`, returning the offset just past
    /// it.
    pub fn insert_text_at(
        &mut self,
        block: BlockId,
        index: GraphemeOffset,
        text: &str,
    ) -> Option<GraphemeOffset> {
        if text.is_empty() {
            return Some(index);
        }

        let target = self.block_mut(block)?;
        let marks = target.marks_before_offset(index);
        let mut tail = Self::split_off(&mut target.inlines, index);
        let caret = GraphemeOffset::new(len_graphemes(&format!("{}{text}", target.text())));
        target.inlines.push(Inline::Text(InlineText::new(text, marks)));
        target.inlines.append(&mut tail);
        Self::normalize(&mut target.inlines);

        Some(caret)
    }

    /// Whether the block at the caret only stores it text. Like code blocks, math, terminal,...
    /// which are not stored any atom inline, so it calls as "verbatim" block
    pub fn is_verbatim_at_caret(&self) -> bool {
        self.block_kind_at_caret().is_some_and(|kind| self.schema.is_verbatim(kind))
    }

    /// Whether the block at the caret holds no editable text.
    pub fn is_void_at_caret(&self) -> bool {
        self.block_kind_at_caret().is_some_and(|kind| self.schema.is_void(kind))
    }

    /// Returns the marks that cover the entire selection, for the toolbar to
    /// show which formats are active.
    ///
    /// A mark counts only when every block the selection touches has it over the
    /// whole selected range in that block (done by [`Block::common_marks`]).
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

    /// The block after `block`, if there is one.
    /// Merge `block` into the block above it, returning the surviving block and
    /// the offset where the two texts joined.
    pub fn merge_block_into_previous_at(
        &mut self,
        block: BlockId,
    ) -> Option<(BlockId, GraphemeOffset)> {
        let index = self.doc.block_index(block)?;
        let previous = index.checked_sub(1)?;

        let caret = self.doc.blocks[previous].len_graphemes();
        let removed = self.doc.blocks.remove(index);
        self.doc.blocks[previous].inlines.extend(removed.inlines);
        Self::normalize(&mut self.doc.blocks[previous].inlines);

        Some((self.doc.blocks[previous].id(), caret))
    }

    pub fn next_block(&self, block: BlockId) -> Option<BlockId> {
        self.doc.next_block_id(block)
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

    /// The block before `block`, if there is one.
    pub fn previous_block(&self, block: BlockId) -> Option<BlockId> {
        self.doc.previous_block_id(block)
    }

    /// Ask for keyboard focus back on the caret block, after a toolbar press.
    pub fn refocus(&mut self) {
        let block = self.selection.focus.block_id;
        self.request_focus(block);
    }

    /// Remove a grapheme range from `block`.
    pub fn remove_range_at(&mut self, block: BlockId, range: Range<GraphemeOffset>) {
        if let Some(target) = self.block_mut(block) {
            Self::remove_range(&mut target.inlines, range);
        }
    }

    /// Replace a grapheme range in `block` with an atom, returning the offset just
    /// past it.
    pub fn replace_range_with_atom_at(
        &mut self,
        block: BlockId,
        range: Range<GraphemeOffset>,
        atom: InlineAtom,
    ) -> Option<GraphemeOffset> {
        let target = self.block_mut(block)?;
        Self::remove_range(&mut target.inlines, range.clone());
        let mut tail = Self::split_off(&mut target.inlines, range.start);
        target.inlines.push(Inline::Atom(atom));
        target.inlines.append(&mut tail);
        Self::normalize(&mut target.inlines);
        Some(range.start + 1)
    }

    /// Select the whole document.
    pub fn select_all(&mut self) {
        let Some(first) = self.doc.blocks().first() else {
            return;
        };
        let Some(last) = self.doc.blocks().last() else {
            return;
        };

        self.selection = Selection {
            anchor: Point { block_id: first.id(), index: GraphemeOffset::ZERO },
            focus: Point { block_id: last.id(), index: last.len_graphemes() },
        };
        self.focus_caret();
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
        let index = self.doc.block_index(block)?;
        if index < self.doc.block_index(start.block_id)?
            || index > self.doc.block_index(end.block_id)?
        {
            return None;
        }

        self.local_range(block, start, end)
    }

    /// Replace the attributes of `block`.
    pub fn set_block_attrs_at(&mut self, block: BlockId, attrs: BlockAttrs) {
        if let Some(target) = self.block_mut(block) {
            target.attrs = attrs;
        }
    }

    /// Change the kind and the attributes of every block the selection touches.
    pub fn set_block_kind(&mut self, kind: BlockType, attrs: BlockAttrs) {
        for id in self.block_ids_between(
            self.get_selection_points().0.block_id,
            self.get_selection_points().1.block_id,
        ) {
            self.set_block_kind_at(id, kind, attrs.clone());
        }
    }

    /// Change the kind and the attributes of `block`.
    pub fn set_block_kind_at(&mut self, block: BlockId, kind: BlockType, attrs: BlockAttrs) {
        if let Some(target) = self.block_mut(block) {
            target.kind = kind;
            target.attrs = attrs;
        }
    }

    /// Sets whether the editor is currently dragging.
    pub fn set_dragging(&mut self, dragging: bool) {
        self.dragging = dragging;
    }

    /// Sets the preedit text for the editor.
    pub fn set_preedit(&mut self, text: String) {
        self.preedit = if text.is_empty() { None } else { Some((self.selection.focus, text)) };
    }

    /// Split `block` at a grapheme offset, returning the block created below.
    pub fn split_block_at(
        &mut self,
        block: BlockId,
        at: GraphemeOffset,
        kind: BlockType,
        attrs: BlockAttrs,
    ) -> Option<BlockId> {
        let index = self.doc.block_index(block)?;
        let tail = Self::split_off(&mut self.doc.blocks[index].inlines, at);

        let new_id = self.allocate_id();
        let mut created = Block::new(new_id, kind);
        created.attrs = attrs;
        created.inlines = tail;
        Self::normalize(&mut created.inlines);
        self.doc.blocks.insert(index + 1, created);

        Some(new_id)
    }

    /// Toggle a mark over the selection.
    pub fn toggle_mark(&mut self, mark: Mark) {
        let (start, end) = self.get_selection_points();
        if start == end {
            return;
        }

        for id in self.block_ids_between(start.block_id, end.block_id) {
            let Some(range) = self.local_range(id, start, end) else {
                continue;
            };
            self.toggle_mark_at(id, range, mark);
        }
    }

    /// Toggle a mark over a grapheme range in `block`.
    pub fn toggle_mark_at(&mut self, block: BlockId, range: Range<GraphemeOffset>, mark: Mark) {
        if let Some(target) = self.block_mut(block) {
            Self::toggle_mark_range(&mut target.inlines, range, mark);
        }
    }
}

impl Editor {
    /// The next block id, with the document counter moved past it.
    pub(super) fn allocate_id(&mut self) -> BlockId {
        let id = BlockId::new(self.doc.next_id);
        self.doc.next_id += 1;
        id
    }

    /// Intersect an ordered selection with one block, described in that block's
    /// own grapheme offsets.
    pub(super) fn local_range(
        &self,
        block: BlockId,
        start: Point,
        end: Point,
    ) -> Option<Range<GraphemeOffset>> {
        let length = self.doc.block(block)?.len_graphemes();
        let from = if block == start.block_id { start.index } else { GraphemeOffset::ZERO };
        let to = if block == end.block_id { end.index } else { length };
        (from < to).then_some(from..to)
    }

    pub(super) fn request_focus(&mut self, block: BlockId) {
        self.seq += 1;
        self.focus_request = Some((block, self.seq));
    }
}

impl Editor {
    /// The block with this id, mutably.
    fn block_mut(&mut self, block: BlockId) -> Option<&mut Block> {
        self.doc.blocks.iter_mut().find(|target| target.id() == block)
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

        Point { block_id: point.block_id, index }
    }

    /// Ask for keyboard focus on the block holding the caret.
    ///
    /// The view draws a caret only inside the focused block, so focus has to
    /// follow the caret whenever a command moves it to another block.
    fn focus_caret(&mut self) {
        let block = self.selection.focus.block_id;
        self.request_focus(block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ATOM_PLACEHOLDER, AtomType, Block, BlockRule, BlockType, Document, Inline, InlineText,
        Schema,
    };

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A schema with no rules, so Enter always starts the default kind.
    fn schema() -> Schema {
        Schema::new(TEXT)
    }

    /// A kind that holds no editable text.
    const VOID: BlockType = BlockType::new("divider");

    /// A schema where `VOID` holds no editable text.
    fn void_schema() -> Schema {
        let mut schema = schema();
        schema.insert(VOID, BlockRule { is_void: true, ..BlockRule::default() });
        schema
    }

    fn void_editor(blocks: &[(BlockType, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(
                blocks.iter().map(|(kind, text)| (*kind, BlockAttrs::default(), text.to_string())),
            ),
            void_schema(),
        )
    }

    fn editor(blocks: &[(BlockType, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(
                blocks.iter().map(|(kind, text)| (*kind, BlockAttrs::default(), text.to_string())),
            ),
            schema(),
        )
    }

    fn ids(editor: &Editor) -> Vec<BlockId> {
        editor.document().blocks().iter().map(Block::id).collect()
    }

    fn text_of(editor: &Editor, id: BlockId) -> String {
        editor.document().block(id).unwrap().text_plain()
    }

    fn at(index: usize) -> GraphemeOffset {
        GraphemeOffset::new(index)
    }

    fn bold() -> Marks {
        Marks::default().with(Mark::Bold, true)
    }

    fn atom(text: &str) -> InlineAtom {
        InlineAtom::new(AtomType::new("mention"), BlockAttrs::default(), text)
    }

    fn inlines_of(editor: &Editor, id: BlockId) -> Vec<Inline> {
        editor.document().block(id).unwrap().inlines().to_vec()
    }

    #[test]
    fn typing_lands_at_the_caret_and_moves_it() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(2) }, false);

        editor.insert_text("XY");

        assert_eq!(text_of(&editor, id), "heXYllo");
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::new(4) });
    }

    #[test]
    fn typing_in_a_void_block_does_nothing() {
        let mut editor = void_editor(&[(VOID, "")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);

        editor.insert_text("x");

        assert_eq!(text_of(&editor, id), "");
        assert_eq!(editor.document().blocks().len(), 1);
    }

    #[test]
    fn enter_on_a_void_block_starts_a_text_block_after_it() {
        let mut editor = void_editor(&[(VOID, "")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);

        editor.insert_newline();

        let blocks = editor.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind(), VOID);
        assert_eq!(blocks[1].kind(), TEXT);
        assert_eq!(editor.caret().block_id, blocks[1].id());
    }

    #[test]
    fn backspace_on_a_void_block_deletes_it() {
        let mut editor = void_editor(&[(TEXT, "one"), (VOID, "")]);
        let first = ids(&editor)[0];
        let void = ids(&editor)[1];
        editor.place_caret(Point { block_id: void, index: GraphemeOffset::ZERO }, false);

        editor.delete_backward();

        assert_eq!(ids(&editor), [first]);
        assert_eq!(editor.caret(), Point { block_id: first, index: at(3) });
    }

    #[test]
    fn delete_forward_on_a_void_block_deletes_it() {
        let mut editor = void_editor(&[(VOID, ""), (TEXT, "two")]);
        let void = ids(&editor)[0];
        let second = ids(&editor)[1];
        editor.place_caret(Point { block_id: void, index: GraphemeOffset::ZERO }, false);

        editor.delete_forward();

        assert_eq!(ids(&editor), [second]);
        assert_eq!(editor.caret(), Point { block_id: second, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn deleting_the_only_void_block_leaves_an_empty_text_block() {
        let mut editor = void_editor(&[(VOID, "")]);
        let void = ids(&editor)[0];
        editor.place_caret(Point { block_id: void, index: GraphemeOffset::ZERO }, false);

        editor.delete_backward();

        let blocks = editor.document().blocks();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind(), TEXT);
        assert_ne!(blocks[0].id(), void);
    }

    #[test]
    fn shift_extends_the_selection_into_the_next_block() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let ids = ids(&editor);
        editor.place_caret(Point { block_id: ids[0], index: GraphemeOffset::new(1) }, false);

        editor.place_caret(Point { block_id: ids[1], index: GraphemeOffset::new(1) }, true);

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
        editor.place_caret(Point { block_id: ids[1], index: GraphemeOffset::ZERO }, false);

        editor.delete_backward();

        assert_eq!(editor.document().blocks().len(), 1);
        assert_eq!(text_of(&editor, ids[0]), "onetwo");
        assert_eq!(editor.caret(), Point { block_id: ids[0], index: GraphemeOffset::new(3) });
    }

    #[test]
    fn deleting_a_selection_across_blocks_removes_it() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two"), (TEXT, "three")]);
        let ids = ids(&editor);
        editor.place_caret(Point { block_id: ids[0], index: GraphemeOffset::new(1) }, false);
        editor.place_caret(Point { block_id: ids[2], index: GraphemeOffset::new(2) }, true);

        editor.delete_backward();

        assert_eq!(editor.document().blocks().len(), 1);
        assert_eq!(text_of(&editor, ids[0]), "oree");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn enter_splits_the_block_and_asks_for_focus() {
        let mut editor = editor(&[(BlockType::new("heading"), "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(2) }, false);

        editor.insert_newline();

        let ids = ids(&editor);
        assert_eq!(ids.len(), 2);
        assert_eq!(text_of(&editor, ids[0]), "he");
        assert_eq!(text_of(&editor, ids[1]), "llo");
        assert_eq!(editor.document().block(ids[1]).unwrap().kind(), TEXT);
        assert_eq!(editor.caret(), Point { block_id: ids[1], index: GraphemeOffset::ZERO });
        assert!(editor.focus_request().is_some());
    }

    #[test]
    fn enter_in_a_continuing_kind_keeps_the_kind_and_starts_without_attributes() {
        let list = BlockType::new("list");
        let mut schema = schema();
        schema.insert(list, BlockRule { is_continuation: true, ..BlockRule::default() });
        let mut editor = Editor::new(
            Document::from_blocks([(
                list,
                BlockAttrs::default().with_flag("ordered", true),
                "one".to_string(),
            )]),
            schema,
        );
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(3) }, false);

        editor.insert_newline();

        let created = ids(&editor)[1];
        let block = editor.document().block(created).unwrap();
        assert_eq!(block.kind(), list);
        assert_eq!(block.attrs(), &BlockAttrs::default());
    }

    #[test]
    fn enter_on_an_empty_list_item_leaves_the_list() {
        let mut editor = editor(&[(BlockType::new("list"), "")]);
        let id = ids(&editor)[0];

        editor.insert_newline();

        assert_eq!(editor.document().blocks().len(), 1);
        assert_eq!(editor.document().block(id).unwrap().kind(), TEXT);
    }

    #[test]
    fn a_mark_only_covers_the_selection() {
        let mut editor = editor(&[(TEXT, "abcdef")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(2) }, false);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(4) }, true);

        editor.toggle_mark(Mark::Bold);

        let block = editor.document().block(id).unwrap();
        let texts: Vec<&str> = block.inlines().iter().map(Inline::text).collect();
        assert_eq!(texts, ["ab", "cd", "ef"]);
        assert_eq!(
            block.inlines()[1],
            Inline::Text(InlineText::new("cd", Marks::default().with(Mark::Bold, true)))
        );
    }

    #[test]
    fn replacing_a_query_with_an_atom_inserts_one_offset() {
        let mut editor = editor(&[(TEXT, "hi @al")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(6) }, false);

        let Some(index) = editor.replace_range_with_atom_at(
            id,
            GraphemeOffset::new(3)..GraphemeOffset::new(6),
            InlineAtom::new(AtomType::new("mention"), BlockAttrs::default(), "@Alice"),
        ) else {
            panic!("the block exists");
        };
        editor.place_caret(Point { block_id: id, index }, false);
        editor.refocus();

        assert_eq!(text_of(&editor, id), "hi @Alice");
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::new(4) });
        assert_eq!(editor.document().block(id).unwrap().len_graphemes(), GraphemeOffset::new(4));
        assert!(editor.focus_request().is_some());
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut editor = editor(&[(TEXT, "hello world")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(6) }, false);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(11) }, true);

        editor.insert_text("there");

        assert_eq!(text_of(&editor, id), "hello there");
    }

    #[test]
    fn backspace_removes_a_whole_grapheme() {
        let mut editor = editor(&[(TEXT, "a👨‍👩‍👧‍👦")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(2) }, false);

        editor.delete_backward();

        assert_eq!(text_of(&editor, id), "a");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn typing_a_combining_mark_leaves_the_caret_inside_its_grapheme() {
        let mut editor = editor(&[(TEXT, "e")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(1) }, false);

        editor.insert_text("\u{0302}");

        assert_eq!(text_of(&editor, id), "e\u{0302}");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn typing_inherits_the_marks_before_the_caret() {
        let mut editor = editor(&[(TEXT, "abc")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(3), Mark::Bold);

        editor.insert_text_at(id, at(2), "X");

        assert_eq!(text_of(&editor, id), "abXc");
        assert_eq!(inlines_of(&editor, id), [Inline::Text(InlineText::new("abXc", bold()))]);
    }

    #[test]
    fn typing_right_after_a_bold_run_stays_bold() {
        let mut editor = editor(&[(TEXT, "bold plain")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(4), Mark::Bold);

        editor.insert_text_at(id, at(4), "!");

        assert_eq!(
            inlines_of(&editor, id),
            [
                Inline::Text(InlineText::new("bold!", bold())),
                Inline::Text(InlineText::new(" plain", Marks::default())),
            ]
        );
    }

    #[test]
    fn deleting_across_a_run_boundary_keeps_the_remaining_marks() {
        let mut editor = editor(&[(TEXT, "boldplain")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(4), Mark::Bold);

        editor.remove_range_at(id, at(3)..at(4));

        assert_eq!(
            inlines_of(&editor, id),
            [
                Inline::Text(InlineText::new("bol", bold())),
                Inline::Text(InlineText::new("plain", Marks::default())),
            ]
        );
    }

    #[test]
    fn toggling_a_mark_twice_restores_the_original_runs() {
        let mut editor = editor(&[(TEXT, "hello world")]);
        let id = ids(&editor)[0];
        let original = editor.document().block(id).unwrap().clone();

        editor.toggle_mark_at(id, at(6)..at(11), Mark::Italic);
        assert_ne!(editor.document().block(id).unwrap(), &original);

        editor.toggle_mark_at(id, at(6)..at(11), Mark::Italic);
        assert_eq!(editor.document().block(id).unwrap(), &original);
    }

    #[test]
    fn toggling_over_a_partly_formatted_range_turns_the_mark_on_everywhere() {
        let mut editor = editor(&[(TEXT, "abcdef")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(2), Mark::Bold);

        editor.toggle_mark_at(id, at(1)..at(4), Mark::Bold);

        assert_eq!(
            inlines_of(&editor, id),
            [
                Inline::Text(InlineText::new("abcd", bold())),
                Inline::Text(InlineText::new("ef", Marks::default())),
            ]
        );
    }

    #[test]
    fn common_marks_only_reports_marks_shared_by_the_whole_range() {
        let mut editor = editor(&[(TEXT, "abcdef")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(3), Mark::Bold);

        let block = editor.document().block(id).unwrap();
        assert_eq!(block.common_marks(at(0)..at(3)), bold());
        assert_eq!(block.common_marks(at(0)..at(4)), Marks::default());
        assert_eq!(block.common_marks(at(5)..at(5)), Marks::default());
        assert_eq!(block.common_marks(at(3)..at(3)), bold());
    }

    #[test]
    fn runs_never_end_up_adjacent_with_the_same_marks() {
        let mut editor = editor(&[(TEXT, "abcdef")]);
        let id = ids(&editor)[0];

        editor.toggle_mark_at(id, at(0)..at(3), Mark::Bold);
        editor.toggle_mark_at(id, at(3)..at(6), Mark::Bold);

        assert_eq!(inlines_of(&editor, id), [Inline::Text(InlineText::new("abcdef", bold()))]);
    }

    #[test]
    fn replacing_the_whole_text_starts_unformatted() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(5), Mark::Code);

        editor.remove_range_at(id, at(0)..at(5));
        editor.insert_text_at(id, at(0), "brand new");

        assert_eq!(text_of(&editor, id), "brand new");
        assert_eq!(
            inlines_of(&editor, id),
            [Inline::Text(InlineText::new("brand new", Marks::default()))]
        );
    }

    #[test]
    fn deleting_everything_leaves_an_empty_block() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];

        editor.remove_range_at(id, at(0)..at(5));

        let block = editor.document().block(id).unwrap();
        assert!(block.is_empty());
        assert_eq!(block.text_plain(), "");
        assert_eq!(block.len_graphemes().get(), 0);
    }

    #[test]
    fn inserting_text_keeps_the_marks_around_it() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(5), Mark::Bold);

        editor.insert_text_at(id, at(2), "XY");

        assert_eq!(text_of(&editor, id), "heXYllo");
        assert_eq!(inlines_of(&editor, id), [Inline::Text(InlineText::new("heXYllo", bold()))]);
    }

    #[test]
    fn removing_a_range_keeps_the_text_outside_it() {
        let mut editor = editor(&[(TEXT, "hello world")]);
        let id = ids(&editor)[0];

        editor.remove_range_at(id, at(5)..at(11));

        assert_eq!(text_of(&editor, id), "hello");
    }

    #[test]
    fn offsets_count_graphemes_not_code_points() {
        let family = "👨‍👩‍👧‍👦";
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];

        let caret = editor.insert_text_at(id, at(1), family).unwrap();

        assert_eq!(caret, at(2));
        assert_eq!(editor.document().block(id).unwrap().len_graphemes().get(), 3);
        assert_eq!(text_of(&editor, id), format!("a{family}b"));
    }

    #[test]
    fn a_toggled_mark_covers_the_whole_grapheme() {
        let mut editor = editor(&[(TEXT, "e\u{0302}x")]);
        let id = ids(&editor)[0];

        editor.toggle_mark_at(id, at(0)..at(1), Mark::Bold);

        assert_eq!(
            inlines_of(&editor, id),
            [
                Inline::Text(InlineText::new("e\u{0302}", bold())),
                Inline::Text(InlineText::new("x", Marks::default())),
            ]
        );
    }

    #[test]
    fn removing_a_grapheme_takes_its_combining_marks_with_it() {
        let mut editor = editor(&[(TEXT, "ae\u{0302}b")]);
        let id = ids(&editor)[0];

        editor.remove_range_at(id, at(1)..at(2));

        assert_eq!(text_of(&editor, id), "ab");
    }

    #[test]
    fn a_combining_mark_typed_after_a_letter_joins_its_grapheme() {
        let mut editor = editor(&[(TEXT, "e")]);
        let id = ids(&editor)[0];

        let caret = editor.insert_text_at(id, at(1), "\u{0301}").unwrap();

        assert_eq!(caret, at(1));
        assert_eq!(editor.document().block(id).unwrap().len_graphemes().get(), 1);
    }

    #[test]
    fn an_atom_takes_one_grapheme_offset() {
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];

        let caret = editor.insert_atom_at(id, at(1), atom("@an")).unwrap();

        let block = editor.document().block(id).unwrap();
        assert_eq!(caret, at(2));
        assert_eq!(block.len_graphemes(), at(3));
        assert_eq!(block.text_plain(), "a@anb");
        assert_eq!(block.text(), format!("a{ATOM_PLACEHOLDER}b"));
    }

    #[test]
    fn text_typed_after_an_atom_carries_no_marks() {
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(2), Mark::Bold);
        editor.insert_atom_at(id, at(1), atom("@an"));

        editor.insert_text_at(id, at(2), "x");

        assert_eq!(text_of(&editor, id), "a@anxb");
        assert_eq!(
            inlines_of(&editor, id),
            [
                Inline::Text(InlineText::new("a", bold())),
                Inline::Atom(atom("@an")),
                Inline::Text(InlineText::new("x", Marks::default())),
                Inline::Text(InlineText::new("b", bold())),
            ]
        );
    }

    #[test]
    fn removing_a_range_containing_an_atom_drops_the_atom() {
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];
        editor.insert_atom_at(id, at(1), atom("@an"));

        editor.remove_range_at(id, at(0)..at(3));

        let block = editor.document().block(id).unwrap();
        assert!(block.is_empty());
        assert_eq!(block.text_plain(), "");
    }

    #[test]
    fn splitting_at_an_atom_boundary_keeps_it_whole() {
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];
        editor.insert_atom_at(id, at(1), atom("@an"));

        let created = editor.split_block_at(id, at(1), TEXT, BlockAttrs::default()).unwrap();

        assert_eq!(text_of(&editor, id), "a");
        assert_eq!(
            inlines_of(&editor, created),
            [Inline::Atom(atom("@an")), Inline::Text(InlineText::new("b", Marks::default())),]
        );
    }

    #[test]
    fn toggling_a_mark_leaves_atoms_alone() {
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];
        editor.insert_atom_at(id, at(1), atom("@an"));

        editor.toggle_mark_at(id, at(0)..at(3), Mark::Bold);

        let inlines = inlines_of(&editor, id);
        assert!(matches!(inlines[1], Inline::Atom(_)));
        assert_eq!(inlines[0], Inline::Text(InlineText::new("a", bold())));
        assert_eq!(inlines[2], Inline::Text(InlineText::new("b", bold())));
    }

    #[test]
    fn common_marks_ignores_atoms() {
        let mut editor = editor(&[(TEXT, "a")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(1), Mark::Bold);
        editor.insert_atom_at(id, at(1), atom("@an"));
        editor.insert_text_at(id, at(2), "b");

        let block = editor.document().block(id).unwrap();
        assert_eq!(block.text_plain(), "a@anb");
        assert_eq!(block.common_marks(at(0)..at(3)), Marks::default());
        assert_eq!(block.common_marks(at(0)..at(1)), bold());
    }

    #[test]
    fn splitting_keeps_the_marks_on_both_sides() {
        let mut editor = editor(&[(TEXT, "hello world")]);
        let id = ids(&editor)[0];
        editor.toggle_mark_at(id, at(0)..at(5), Mark::Bold);

        let created = editor.split_block_at(id, at(5), TEXT, BlockAttrs::default()).unwrap();

        assert_eq!(inlines_of(&editor, id), [Inline::Text(InlineText::new("hello", bold()))]);
        assert_eq!(
            inlines_of(&editor, created),
            [Inline::Text(InlineText::new(" world", Marks::default()))]
        );
    }

    #[test]
    fn splitting_gives_the_new_block_the_kind_and_attributes_it_is_handed() {
        let mut editor = editor(&[(TEXT, "fn main")]);
        let id = ids(&editor)[0];
        let attrs = BlockAttrs::default().with_text("language", "rust");
        let kind = BlockType::new("code");

        let created = editor.split_block_at(id, at(7), kind, attrs.clone()).unwrap();

        let block = editor.document().block(created).unwrap();
        assert_eq!(block.kind(), kind);
        assert_eq!(block.attrs(), &attrs);
    }
}
