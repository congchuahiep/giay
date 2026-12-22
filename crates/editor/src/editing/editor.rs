//! The document, the caret, the selection and the keys, edited as one unit.
//!
//! Freya's `use_editable` drives one `paragraph()`: its caret, its selection and
//! the keys it handles all belong to a single block. A block editor needs the
//! opposite, one caret and one selection over the whole document, so that state
//! lives here instead, next to the document model.
//!
//! Every method names where its target comes from. No suffix means the target
//! arrives through the parameters, as in the model layer (`delete_block`,
//! `block_text`, `insert_text`). A method that finds its target in the editor's
//! own state carries that state in the name: `_at_selection` reads the
//! selection (`insert_text_at_selection`, `indent_at_selection`) and `_at_path`
//! takes a `Path` (`block_mut_at_path`). A name that already says `selection`
//! or `caret` does not repeat it (`delete_selection`, `caret_offset_in`). A new
//! method must follow this rule.

use std::ops::Range;

use crate::model::{
    Block, BlockAttrs, BlockData, BlockId, BlockType, Document, GraphemeOffset, Inline, InlineAtom,
    InlineText, Mark, Marks, Path, Schema, len_graphemes,
};

use super::inline;
use super::{Point, Selection};

/// The document, the caret and the selection, edited as one unit.
#[derive(Clone, PartialEq)]
pub struct Editor {
    /// The block tree being edited.
    pub(super) doc: Document,

    /// The rules for each block kind the editor knows.
    pub(super) schema: Schema,

    /// The anchor and focus of the selection; equal when it is a caret.
    selection: Selection,

    /// The IME composition and the point where it started, when composing.
    preedit: Option<(Point, String)>,

    /// Whether a pointer drag is updating the selection.
    dragging: bool,

    /// The last block asked to take keyboard focus, with its request sequence.
    focus_request: Option<(BlockId, u64)>,

    /// The last block asked to scroll into view, with its request sequence.
    scroll_request: Option<(BlockId, u64)>,

    /// The sequence shared by focus and scroll requests.
    seq: u64,

    /// Counts document mutations; caret, selection and request changes do not
    /// touch it. Using to check if the document has changed since the last
    /// focus or scroll request.
    document_revision: u64,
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
            scroll_request: None,
            seq: 0,
            document_revision: 0,
        }
    }
}

impl Editor {
    /// Return the block the caret sits in, if there is one.
    pub fn block_at_caret(&self) -> Option<&Block> {
        self.doc.block(self.caret().block_id)
    }

    /// Return every block id from `start` to `end` in document order.
    pub fn block_ids_between(&self, start: BlockId, end: BlockId) -> Vec<BlockId> {
        let order = self.doc.block_ids();
        let (Some(start_index), Some(end_index)) =
            (order.iter().position(|id| *id == start), order.iter().position(|id| *id == end))
        else {
            return Vec::new();
        };
        if start_index > end_index {
            return Vec::new();
        }

        order[start_index..=end_index].to_vec()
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

    /// The blocks the selection covers, in the order they are drawn, each cut down
    /// to the part the selection covers.
    pub fn blocks_at_selection(&self) -> Vec<Block> {
        let (start, end) = self.get_selection_points();
        let mut blocks = Vec::new();
        for id in self.block_ids_between(start.block_id, end.block_id) {
            let Some(block) = self.doc.block(id) else {
                continue;
            };
            let Some(range) = self.local_range(id, start, end).or_else(|| {
                (block.len_graphemes().is_zero() && !self.selection.is_collapsed())
                    .then_some(GraphemeOffset::ZERO..GraphemeOffset::ZERO)
            }) else {
                continue;
            };

            let mut inlines = block.inlines().to_vec();
            inline::split_off(&mut inlines, range.end);
            let selected = inline::split_off(&mut inlines, range.start);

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

    /// Delete the selection, or the grapheme before the caret, or merge the caret block into the
    /// one above it or change the block kind to Paragraph if the caret is at the start of a
    /// special block.
    pub fn delete_backward_at_selection(&mut self) {
        if self.delete_selection() {
            return;
        }

        if self.is_void_at_caret() {
            let block = self.selection.focus.block_id;
            if let Some(point) = self.delete_block(block) {
                self.place_caret(point, false);
            }
            return;
        }

        let caret = self.selection.focus;
        if !caret.index.is_zero() {
            self.remove_range(caret.block_id, caret.index - 1..caret.index);
            self.selection =
                Selection::caret(Point { block_id: caret.block_id, index: caret.index - 1 });
            return;
        }

        if self.block_kind_at_caret() != Some(self.schema.default_kind()) {
            self.set_block_kind_at_selection(self.schema.default_kind(), BlockAttrs::default());
            return;
        }

        if let Some((previous, index)) = self.merge_block_into_previous(caret.block_id) {
            self.selection = Selection::caret(Point { block_id: previous, index });
            self.request_focus(previous);
        }
    }

    /// Delete everything between two points, merging the two boundary blocks into
    /// the first one. Returns where the caret belongs afterwards.
    pub fn delete_between(
        &mut self,
        start: (BlockId, GraphemeOffset),
        end: (BlockId, GraphemeOffset),
    ) -> Option<(BlockId, GraphemeOffset)> {
        let (start, end) = self.doc.order_points(start, end);

        if start.0 == end.0 {
            let target = self.block_mut(start.0)?;
            inline::remove_range(&mut target.inlines, start.1..end.1);
            return Some(start);
        }

        let tail = {
            let target = self.block_mut(end.0)?;
            inline::split_off(&mut target.inlines, end.1)
        };
        {
            let target = self.block_mut(start.0)?;
            inline::remove_range(&mut target.inlines, start.1..GraphemeOffset::END);
            target.inlines.extend(tail);
            inline::normalize(&mut target.inlines);
        }

        for id in self.block_ids_between(start.0, end.0).into_iter().skip(1) {
            let _ = self.take_block(id);
        }

        Some(start)
    }

    /// Remove `block`, returning where the caret belongs afterwards.
    pub fn delete_block(&mut self, block: BlockId) -> Option<Point> {
        self.doc.path_of(block)?;
        let previous = self.doc.previous_block(block);
        let _ = self.take_block(block);

        if self.doc.blocks().is_empty() {
            let id = BlockId::new();
            self.doc.blocks.push(Block::new(id, self.schema.default_kind()));
            self.touch_document();
            return Some(Point { block_id: id, index: GraphemeOffset::ZERO });
        }

        if let Some(previous) = previous.and_then(|id| self.doc.block(id)) {
            return Some(Point { block_id: previous.id(), index: previous.len_graphemes() });
        }

        self.doc
            .blocks()
            .first()
            .map(|block| Point { block_id: block.id(), index: GraphemeOffset::ZERO })
    }

    /// Delete the selection, or the grapheme after the caret, or merge the next
    /// block into this one.
    pub fn delete_forward_at_selection(&mut self) {
        if self.delete_selection() {
            return;
        }

        if self.is_void_at_caret() {
            let block = self.selection.focus.block_id;
            if let Some(point) = self.delete_block(block) {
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
            self.remove_range(caret.block_id, caret.index..caret.index + 1);
            return;
        }

        if let Some(next) = self.doc.next_block(caret.block_id) {
            self.delete_between((caret.block_id, length), (next, GraphemeOffset::ZERO));
        }
    }

    /// Remove the selected text, if any.
    pub fn delete_selection(&mut self) -> bool {
        if self.selection.is_collapsed() {
            return false;
        }

        let (start, end) = self.get_selection_points();
        let Some((block, index)) =
            self.delete_between((start.block_id, start.index), (end.block_id, end.index))
        else {
            return false;
        };

        let previous = self.selection.focus.block_id;
        self.selection = Selection::caret(Point { block_id: block, index });
        if block != previous {
            self.refocus_at_selection();
        }
        true
    }

    /// Returns the document being edited.
    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// The counter that increments whenever the document is mutated.
    ///
    /// Mutable block access, structural rewrites and block insertion bump it.
    /// Caret, selection, preedit, dragging, focus request and scroll request
    /// changes leave it unchanged.
    pub fn document_revision(&self) -> u64 {
        self.document_revision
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

    /// Move the caret block, or every block the selection covers, into the
    /// children of the container right above it.
    pub fn indent_at_selection(&mut self) {
        let mut blocks =
            self.blocks_at_selection().into_iter().map(|block| block.id()).collect::<Vec<_>>();
        if blocks.is_empty() {
            blocks.extend(self.block_at_caret().map(|block| block.id()));
        }

        let mut moved = Vec::new();
        for block in blocks {
            // A block inside one that already moved travels with it.
            if moved.iter().any(|moved_block| self.doc.is_inside(block, *moved_block)) {
                continue;
            }
            let Some(previous_block) = self.doc.previous_block_sibling(block) else {
                continue;
            };
            let Some(previous_block_kind) = self.doc.block(previous_block).map(Block::kind) else {
                continue;
            };
            if !self.schema.is_container(previous_block_kind) {
                continue;
            }
            let Some(taken) = self.take_block(block) else {
                continue;
            };
            let index =
                self.doc.block(previous_block).map(|block| block.children().len()).unwrap_or(0);

            if self.insert_child(previous_block, index, taken) {
                moved.push(block);
            }
        }
        self.refocus_at_selection();
    }

    /// Insert an atom at a grapheme offset in `block`, returning the offset just
    /// past it.
    pub fn insert_atom(
        &mut self,
        block: BlockId,
        index: GraphemeOffset,
        atom: InlineAtom,
    ) -> Option<GraphemeOffset> {
        let target = self.block_mut(block)?;
        let mut tail = inline::split_off(&mut target.inlines, index);
        target.inlines.push(Inline::Atom(atom));
        target.inlines.append(&mut tail);
        inline::normalize(&mut target.inlines);
        Some(index + 1)
    }

    /// Insert an atom at the caret, replacing the selection.
    pub fn insert_atom_at_selection(&mut self, atom: InlineAtom) {
        if self.is_void_at_caret() {
            return;
        }

        self.delete_selection();

        let caret = self.selection.focus;
        if let Some(index) = self.insert_atom(caret.block_id, caret.index, atom) {
            self.selection = Selection::caret(Point { block_id: caret.block_id, index });
        }
        self.preedit = None;
    }

    /// Insert `blocks` right after the block `id`, as its siblings.
    pub fn insert_blocks_after(&mut self, id: BlockId, blocks: impl IntoIterator<Item = Block>) {
        let Some(path) = self.doc.path_of(id) else {
            return;
        };
        let Some(index) = path.last().copied() else {
            return;
        };
        let Some(siblings) = self.siblings_mut_at_path(&path) else {
            return;
        };

        let mut at = index + 1;
        for block in blocks {
            siblings.insert(at, block);
            at += 1;
        }
    }

    /// Insert `blocks` at the caret, replacing the selection, and leave the caret
    /// after the pasted text.
    pub fn insert_blocks_at_selection(&mut self, blocks: Vec<BlockData>) {
        if blocks.is_empty() {
            return;
        }

        self.delete_selection();
        let caret = self.caret();
        let Some(target) = self.block_mut(caret.block_id) else {
            return;
        };
        let was_empty = target.is_empty();
        let tail = inline::split_off(&mut target.inlines, caret.index);

        let mut pasted = blocks.into_iter().map(Block::from_data).collect::<Vec<_>>();
        let last_index = pasted.last().map(Block::len_graphemes).unwrap_or(GraphemeOffset::ZERO);

        // The text after the caret joins the last pasted block, so the caret lands
        // between the pasted text and the text it was cut from.
        if let Some(last) = pasted.last_mut() {
            last.inlines.extend(tail);
            inline::normalize(&mut last.inlines);
        }

        if was_empty {
            let first = pasted.remove(0);
            let target = self.block_mut(caret.block_id).expect("the caret block exists");
            target.kind = first.kind;
            target.attrs = first.attrs;
            target.inlines = first.inlines;
            let mut children = first.children;
            children.append(&mut target.children);
            target.children = children;
        }

        let last_id = pasted.last().map(Block::id).unwrap_or(caret.block_id);
        if !pasted.is_empty() {
            self.insert_blocks_after(caret.block_id, pasted);
        }

        let point = Point { block_id: last_id, index: last_index };
        self.place_caret(point, false);
        self.request_focus(last_id);
    }

    /// Split the caret block, or leave the heading, list or container the caret
    /// is in when the block is empty.
    ///
    /// The new block keeps the kind a continuation rule names and starts with no
    /// attributes, so `Enter` never carries the state of the block above.
    pub fn insert_newline_at_selection(&mut self) {
        self.delete_selection();

        let caret = self.selection.focus;
        let Some(block) = self.doc.block(caret.block_id) else {
            return;
        };
        let kind = block.kind();
        let is_empty = block.is_empty();

        if self.schema.is_void(kind) {
            if let Some(created) = self.split_block(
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

        if self.schema.is_container(kind) && !block.children().is_empty() {
            let Some(target) = self.block_mut(caret.block_id) else {
                return;
            };
            let tail = inline::split_off(&mut target.inlines, caret.index);
            let mut created = Block::new(BlockId::new(), self.schema.continuation(kind));
            created.inlines = tail;
            inline::normalize(&mut created.inlines);
            let created_id = created.id();
            self.insert_child(caret.block_id, 0, created);
            self.selection =
                Selection::caret(Point { block_id: created_id, index: GraphemeOffset::ZERO });
            self.request_focus(created_id);
            return;
        }

        if is_empty && block.children().is_empty() && kind != self.schema.default_kind() {
            self.set_block_kind(caret.block_id, self.schema.default_kind(), BlockAttrs::default());
            return;
        }

        if is_empty && self.doc.is_last_child(caret.block_id) {
            self.outdent_at_selection();
            return;
        }

        let continuation = self.schema.continuation(kind);

        if let Some(created) =
            self.split_block(caret.block_id, caret.index, continuation, BlockAttrs::default())
        {
            self.selection =
                Selection::caret(Point { block_id: created, index: GraphemeOffset::ZERO });
            self.request_focus(created);
        }
    }

    /// Insert text at a grapheme offset in `block`, returning the offset just past
    /// it.
    pub fn insert_text(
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
        let mut tail = inline::split_off(&mut target.inlines, index);
        let caret = GraphemeOffset::new(len_graphemes(&format!("{}{text}", target.text())));
        target.inlines.push(Inline::Text(InlineText::new(text, marks)));
        target.inlines.append(&mut tail);
        inline::normalize(&mut target.inlines);

        Some(caret)
    }

    /// Insert text at the caret, replacing the selection.
    pub fn insert_text_at_selection(&mut self, text: &str) {
        if self.is_void_at_caret() {
            return;
        }

        self.delete_selection();

        let caret = self.selection.focus;
        let Some(index) = self.insert_text(caret.block_id, caret.index, text) else {
            return;
        };

        self.selection = Selection::caret(Point { block_id: caret.block_id, index });
        self.preedit = None;
    }

    /// Whether the block at the caret only stores it text. Like code blocks, math, terminal,...
    /// which are not stored any atom inline, so it calls as "verbatim" block
    pub fn is_verbatim_at_caret(&self) -> bool {
        self.block_kind_at_caret().is_some_and(|kind| self.schema.is_verbatim(kind))
    }

    /// Whether `block` holds no editable text.
    pub fn is_void(&self, block: BlockId) -> bool {
        self.doc.block(block).is_some_and(|block| self.schema.is_void(block.kind()))
    }

    /// Whether the block at the caret holds no editable text.
    pub fn is_void_at_caret(&self) -> bool {
        self.is_void(self.caret().block_id)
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

    /// Merge `block` into the block above it, returning the surviving block and
    /// the offset where the two texts joined.
    pub fn merge_block_into_previous(
        &mut self,
        block: BlockId,
    ) -> Option<(BlockId, GraphemeOffset)> {
        let previous = self.doc.previous_block(block)?;
        let caret = self.doc.block(previous)?.len_graphemes();

        let mut removed = self.take_block(block)?;
        let children = std::mem::take(&mut removed.children);
        {
            let target = self.block_mut(previous)?;
            target.inlines.extend(removed.inlines);
            inline::normalize(&mut target.inlines);
        }
        if !children.is_empty() {
            self.insert_blocks_after(previous, children);
        }

        Some((previous, caret))
    }

    /// The block after `block`, if there is one.
    pub fn next_block(&self, block: BlockId) -> Option<BlockId> {
        self.doc.next_block(block)
    }

    /// Move the caret block, or every block the selection covers, out of its
    /// parent as the parent's next sibling.
    pub fn outdent_at_selection(&mut self) {
        let mut blocks =
            self.blocks_at_selection().into_iter().map(|block| block.id()).collect::<Vec<_>>();
        if blocks.is_empty() {
            blocks.extend(self.block_at_caret().map(|block| block.id()));
        }

        let mut moves = Vec::new();
        for block in blocks {
            // A block inside one that already moved travels with it.
            if moves.iter().any(|(moved, _)| self.doc.is_inside(block, *moved)) {
                continue;
            }
            let Some(parent) = self.doc.parent_of(block) else {
                continue;
            };
            moves.push((block, parent));
        }

        // Applying the moves bottom up keeps the siblings in their order.
        for (block, parent) in moves.into_iter().rev() {
            let Some(taken) = self.take_block(block) else {
                continue;
            };
            self.insert_blocks_after(parent, [taken]);
        }
        self.refocus_at_selection();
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
            self.refocus_at_selection();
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
        self.doc.previous_block(block)
    }

    /// Ask the view for keyboard focus on the caret block.
    ///
    /// The view draws a caret only inside the focused block, so focus has to
    /// follow the caret whenever a command moves it to another block.
    pub fn refocus_at_selection(&mut self) {
        let block = self.selection.focus.block_id;
        self.request_focus(block);
    }

    /// Remove a grapheme range from `block`.
    pub fn remove_range(&mut self, block: BlockId, range: Range<GraphemeOffset>) {
        if let Some(target) = self.block_mut(block) {
            inline::remove_range(&mut target.inlines, range);
        }
    }

    /// Replace a grapheme range in `block` with an atom, returning the offset just
    /// past it.
    pub fn replace_range_with_atom(
        &mut self,
        block: BlockId,
        range: Range<GraphemeOffset>,
        atom: InlineAtom,
    ) -> Option<GraphemeOffset> {
        let target = self.block_mut(block)?;
        inline::remove_range(&mut target.inlines, range.clone());
        let mut tail = inline::split_off(&mut target.inlines, range.start);
        target.inlines.push(Inline::Atom(atom));
        target.inlines.append(&mut tail);
        inline::normalize(&mut target.inlines);
        Some(range.start + 1)
    }

    /// The latest scroll request, as `(block, seq)`, or `None` when no scroll
    /// has been requested.
    pub fn scroll_request(&self) -> Option<(BlockId, u64)> {
        self.scroll_request
    }

    /// Ask the view to scroll `block` to the top of the viewport, bumping the
    /// request sequence.
    pub fn scroll_to_block(&mut self, block: BlockId) {
        self.seq += 1;
        self.scroll_request = Some((block, self.seq));
    }

    /// Select the whole document.
    pub fn select_all(&mut self) {
        let Some(first) = self.doc.blocks().first().map(Block::id) else {
            return;
        };
        let Some(last) = self.doc.block_ids().last().copied() else {
            return;
        };
        let Some(length) = self.doc.block(last).map(Block::len_graphemes) else {
            return;
        };

        self.selection = Selection {
            anchor: Point { block_id: first, index: GraphemeOffset::ZERO },
            focus: Point { block_id: last, index: length },
        };
        self.refocus_at_selection();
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
        let path = self.doc.path_of(block)?;
        if path < self.doc.path_of(start.block_id)? || path > self.doc.path_of(end.block_id)? {
            return None;
        }

        self.local_range(block, start, end)
    }

    /// Replace the attributes of `block`.
    pub fn set_block_attrs(&mut self, block: BlockId, attrs: BlockAttrs) {
        if let Some(target) = self.block_mut(block) {
            target.attrs = attrs;
        }
    }

    /// Change the kind and the attributes of `block`.
    pub fn set_block_kind(&mut self, block: BlockId, kind: BlockType, attrs: BlockAttrs) {
        if let Some(target) = self.block_mut(block) {
            target.kind = kind;
            target.attrs = attrs;
        }
        self.normalize_tree();
    }

    /// Change the kind and the attributes of every block the selection touches.
    pub fn set_block_kind_at_selection(&mut self, kind: BlockType, attrs: BlockAttrs) {
        for id in self.block_ids_between(
            self.get_selection_points().0.block_id,
            self.get_selection_points().1.block_id,
        ) {
            self.set_block_kind(id, kind, attrs.clone());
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
    pub fn split_block(
        &mut self,
        block: BlockId,
        at: GraphemeOffset,
        kind: BlockType,
        attrs: BlockAttrs,
    ) -> Option<BlockId> {
        let tail = {
            let target = self.block_mut(block)?;
            inline::split_off(&mut target.inlines, at)
        };

        let new_id = BlockId::new();
        let mut created = Block::new(new_id, kind);
        created.attrs = attrs;
        created.inlines = tail;
        inline::normalize(&mut created.inlines);
        self.insert_blocks_after(block, [created]);

        Some(new_id)
    }

    /// Toggle a mark over a grapheme range in `block`.
    pub fn toggle_mark(&mut self, block: BlockId, range: Range<GraphemeOffset>, mark: Mark) {
        if let Some(target) = self.block_mut(block) {
            inline::toggle_mark_range(&mut target.inlines, range, mark);
        }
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
            self.toggle_mark(id, range, mark);
        }
    }
}

impl Editor {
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
        fn find(blocks: &mut [Block], id: BlockId) -> Option<&mut Block> {
            for block in blocks {
                if block.id == id {
                    return Some(block);
                }
                if let Some(found) = find(&mut block.children, id) {
                    return Some(found);
                }
            }
            None
        }

        self.touch_document();
        let found = find(&mut self.doc.blocks, block)?;
        Some(found)
    }

    fn block_mut_at_path(&mut self, path: &Path) -> Option<&mut Block> {
        let (first, rest) = path.split_first()?;
        self.touch_document();
        let mut block = self.doc.blocks.get_mut(*first)?;
        for index in rest {
            block = block.children.get_mut(*index)?;
        }

        Some(block)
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

    /// Put `block` at `index` among the children of `parent`, or after the last
    /// child when `index` is past them.
    fn insert_child(&mut self, parent: BlockId, index: usize, block: Block) -> bool {
        let Some(path) = self.doc.path_of(parent) else {
            return false;
        };
        let Some(target) = self.block_mut_at_path(&path) else {
            return false;
        };

        let index = index.min(target.children.len());
        target.children.insert(index, block);
        true
    }

    /// Enforce the rules a document keeps: a kind that cannot hold children has
    /// none, and the document keeps at least one block.
    ///
    /// Use when a container block change to none-container kind, it must enforce
    /// all of it children to be outdent.
    fn normalize_tree(&mut self) {
        /// Enforce the rules on `block` and everything inside it, returning the
        /// children it cannot keep because its kind is not a container.
        fn normalize(block: &mut Block, schema: &Schema) -> Vec<Block> {
            let mut kept = Vec::new();
            for mut child in std::mem::take(&mut block.children) {
                let detached = normalize(&mut child, schema);
                kept.push(child);
                kept.extend(detached);
            }

            if schema.is_container(block.kind) {
                block.children = kept;
                Vec::new()
            } else {
                kept
            }
        }

        let mut normalized = Vec::new();
        for mut block in std::mem::take(&mut self.doc.blocks) {
            let detached = normalize(&mut block, &self.schema);
            normalized.push(block);
            normalized.extend(detached);
        }

        if normalized.is_empty() {
            normalized.push(Block::new(BlockId::new(), self.schema.default_kind()));
        }

        self.doc.blocks = normalized;
        self.touch_document();
    }

    fn siblings_mut_at_path(&mut self, path: &Path) -> Option<&mut Vec<Block>> {
        if path.len() == 1 {
            self.touch_document();
            return Some(&mut self.doc.blocks);
        }
        self.block_mut_at_path(&path.parent()?).map(|block| &mut block.children)
    }

    /// Remove `id` block with its subtree, returning the block.
    fn take_block(&mut self, id: BlockId) -> Option<Block> {
        let path = self.doc.path_of(id)?;
        let index = *path.last()?;
        let siblings = self.siblings_mut_at_path(&path)?;

        Some(siblings.remove(index))
    }

    /// Record that the document has been mutated.
    fn touch_document(&mut self) {
        self.document_revision = self.document_revision.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        ATOM_PLACEHOLDER, AtomType, Block, BlockAttrs, BlockRule, BlockType, Document, Inline,
        InlineText, Schema,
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
                blocks.iter().map(|(kind, text)| BlockData::from_text(*kind, text)),
            ),
            void_schema(),
        )
    }

    fn editor(blocks: &[(BlockType, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(
                blocks.iter().map(|(kind, text)| BlockData::from_text(*kind, text)),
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

        editor.insert_text_at_selection("XY");

        assert_eq!(text_of(&editor, id), "heXYllo");
        assert_eq!(editor.caret(), Point { block_id: id, index: GraphemeOffset::new(4) });
    }

    #[test]
    fn typing_in_a_void_block_does_nothing() {
        let mut editor = void_editor(&[(VOID, "")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);

        editor.insert_text_at_selection("x");

        assert_eq!(text_of(&editor, id), "");
        assert_eq!(editor.document().blocks().len(), 1);
    }

    #[test]
    fn enter_on_a_void_block_starts_a_text_block_after_it() {
        let mut editor = void_editor(&[(VOID, "")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);

        editor.insert_newline_at_selection();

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

        editor.delete_backward_at_selection();

        assert_eq!(ids(&editor), [first]);
        assert_eq!(editor.caret(), Point { block_id: first, index: at(3) });
    }

    #[test]
    fn delete_forward_on_a_void_block_deletes_it() {
        let mut editor = void_editor(&[(VOID, ""), (TEXT, "two")]);
        let void = ids(&editor)[0];
        let second = ids(&editor)[1];
        editor.place_caret(Point { block_id: void, index: GraphemeOffset::ZERO }, false);

        editor.delete_forward_at_selection();

        assert_eq!(ids(&editor), [second]);
        assert_eq!(editor.caret(), Point { block_id: second, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn deleting_the_only_void_block_leaves_an_empty_text_block() {
        let mut editor = void_editor(&[(VOID, "")]);
        let void = ids(&editor)[0];
        editor.place_caret(Point { block_id: void, index: GraphemeOffset::ZERO }, false);

        editor.delete_backward_at_selection();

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

        editor.delete_backward_at_selection();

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

        editor.delete_backward_at_selection();

        assert_eq!(editor.document().blocks().len(), 1);
        assert_eq!(text_of(&editor, ids[0]), "oree");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn document_revision_changes_only_when_the_document_changes() {
        let mut editor = editor(&[(TEXT, "one")]);
        let initial = editor.document_revision();
        let block = ids(&editor)[0];

        editor.place_caret(Point { block_id: block, index: GraphemeOffset::new(1) }, false);
        editor.select_all();
        editor.set_preedit("a".to_string());
        editor.set_dragging(true);
        editor.scroll_to_block(block);
        editor.refocus_at_selection();
        assert_eq!(editor.document_revision(), initial);

        editor.insert_text(block, GraphemeOffset::ZERO, "x");
        let changed = editor.document_revision();
        assert_ne!(changed, initial);

        editor.toggle_mark(block, GraphemeOffset::ZERO..GraphemeOffset::new(1), Mark::Bold);
        let changed_by_mark = editor.document_revision();
        assert_ne!(changed_by_mark, changed);

        editor.set_block_kind(block, TEXT, BlockAttrs::default());
        assert_ne!(editor.document_revision(), changed_by_mark);
    }

    #[test]
    fn scroll_to_block_requests_the_target_and_bumps_its_sequence() {
        let mut editor = editor(&[(TEXT, "one"), (TEXT, "two")]);
        let second = ids(&editor)[1];

        assert_eq!(editor.scroll_request(), None);

        editor.scroll_to_block(second);
        let first = editor.scroll_request().expect("first request");
        assert_eq!(first.0, second);

        editor.scroll_to_block(second);
        let second_request = editor.scroll_request().expect("second request");
        assert_eq!(second_request.0, second);
        assert!(second_request.1 > first.1);
    }

    #[test]
    fn enter_splits_the_block_and_asks_for_focus() {
        let mut editor = editor(&[(BlockType::new("heading"), "hello")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(2) }, false);

        editor.insert_newline_at_selection();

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
            Document::from_blocks([BlockData::from_text(list, "one")
                .with_attrs(BlockAttrs::default().with_flag("ordered", true))]),
            schema,
        );
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(3) }, false);

        editor.insert_newline_at_selection();

        let created = ids(&editor)[1];
        let block = editor.document().block(created).unwrap();
        assert_eq!(block.kind(), list);
        assert_eq!(block.attrs(), &BlockAttrs::default());
    }

    #[test]
    fn enter_on_an_empty_list_item_leaves_the_list() {
        let mut editor = editor(&[(BlockType::new("list"), "")]);
        let id = ids(&editor)[0];

        editor.insert_newline_at_selection();

        assert_eq!(editor.document().blocks().len(), 1);
        assert_eq!(editor.document().block(id).unwrap().kind(), TEXT);
    }

    #[test]
    fn a_mark_only_covers_the_selection() {
        let mut editor = editor(&[(TEXT, "abcdef")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(2) }, false);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(4) }, true);

        editor.toggle_mark_at_selection(Mark::Bold);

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

        let Some(index) = editor.replace_range_with_atom(
            id,
            GraphemeOffset::new(3)..GraphemeOffset::new(6),
            InlineAtom::new(AtomType::new("mention"), BlockAttrs::default(), "@Alice"),
        ) else {
            panic!("the block exists");
        };
        editor.place_caret(Point { block_id: id, index }, false);
        editor.refocus_at_selection();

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

        editor.insert_text_at_selection("there");

        assert_eq!(text_of(&editor, id), "hello there");
    }

    #[test]
    fn backspace_removes_a_whole_grapheme() {
        let mut editor = editor(&[(TEXT, "a👨‍👩‍👧‍👦")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(2) }, false);

        editor.delete_backward_at_selection();

        assert_eq!(text_of(&editor, id), "a");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn typing_a_combining_mark_leaves_the_caret_inside_its_grapheme() {
        let mut editor = editor(&[(TEXT, "e")]);
        let id = ids(&editor)[0];
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(1) }, false);

        editor.insert_text_at_selection("\u{0302}");

        assert_eq!(text_of(&editor, id), "e\u{0302}");
        assert_eq!(editor.caret().index, GraphemeOffset::new(1));
    }

    #[test]
    fn typing_inherits_the_marks_before_the_caret() {
        let mut editor = editor(&[(TEXT, "abc")]);
        let id = ids(&editor)[0];
        editor.toggle_mark(id, at(0)..at(3), Mark::Bold);

        editor.insert_text(id, at(2), "X");

        assert_eq!(text_of(&editor, id), "abXc");
        assert_eq!(inlines_of(&editor, id), [Inline::Text(InlineText::new("abXc", bold()))]);
    }

    #[test]
    fn typing_right_after_a_bold_run_stays_bold() {
        let mut editor = editor(&[(TEXT, "bold plain")]);
        let id = ids(&editor)[0];
        editor.toggle_mark(id, at(0)..at(4), Mark::Bold);

        editor.insert_text(id, at(4), "!");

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
        editor.toggle_mark(id, at(0)..at(4), Mark::Bold);

        editor.remove_range(id, at(3)..at(4));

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

        editor.toggle_mark(id, at(6)..at(11), Mark::Italic);
        assert_ne!(editor.document().block(id).unwrap(), &original);

        editor.toggle_mark(id, at(6)..at(11), Mark::Italic);
        assert_eq!(editor.document().block(id).unwrap(), &original);
    }

    #[test]
    fn toggling_over_a_partly_formatted_range_turns_the_mark_on_everywhere() {
        let mut editor = editor(&[(TEXT, "abcdef")]);
        let id = ids(&editor)[0];
        editor.toggle_mark(id, at(0)..at(2), Mark::Bold);

        editor.toggle_mark(id, at(1)..at(4), Mark::Bold);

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
        editor.toggle_mark(id, at(0)..at(3), Mark::Bold);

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

        editor.toggle_mark(id, at(0)..at(3), Mark::Bold);
        editor.toggle_mark(id, at(3)..at(6), Mark::Bold);

        assert_eq!(inlines_of(&editor, id), [Inline::Text(InlineText::new("abcdef", bold()))]);
    }

    #[test]
    fn replacing_the_whole_text_starts_unformatted() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.toggle_mark(id, at(0)..at(5), Mark::Code);

        editor.remove_range(id, at(0)..at(5));
        editor.insert_text(id, at(0), "brand new");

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

        editor.remove_range(id, at(0)..at(5));

        let block = editor.document().block(id).unwrap();
        assert!(block.is_empty());
        assert_eq!(block.text_plain(), "");
        assert_eq!(block.len_graphemes().get(), 0);
    }

    #[test]
    fn inserting_text_keeps_the_marks_around_it() {
        let mut editor = editor(&[(TEXT, "hello")]);
        let id = ids(&editor)[0];
        editor.toggle_mark(id, at(0)..at(5), Mark::Bold);

        editor.insert_text(id, at(2), "XY");

        assert_eq!(text_of(&editor, id), "heXYllo");
        assert_eq!(inlines_of(&editor, id), [Inline::Text(InlineText::new("heXYllo", bold()))]);
    }

    #[test]
    fn removing_a_range_keeps_the_text_outside_it() {
        let mut editor = editor(&[(TEXT, "hello world")]);
        let id = ids(&editor)[0];

        editor.remove_range(id, at(5)..at(11));

        assert_eq!(text_of(&editor, id), "hello");
    }

    #[test]
    fn offsets_count_graphemes_not_code_points() {
        let family = "👨‍👩‍👧‍👦";
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];

        let caret = editor.insert_text(id, at(1), family).unwrap();

        assert_eq!(caret, at(2));
        assert_eq!(editor.document().block(id).unwrap().len_graphemes().get(), 3);
        assert_eq!(text_of(&editor, id), format!("a{family}b"));
    }

    #[test]
    fn a_toggled_mark_covers_the_whole_grapheme() {
        let mut editor = editor(&[(TEXT, "e\u{0302}x")]);
        let id = ids(&editor)[0];

        editor.toggle_mark(id, at(0)..at(1), Mark::Bold);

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

        editor.remove_range(id, at(1)..at(2));

        assert_eq!(text_of(&editor, id), "ab");
    }

    #[test]
    fn a_combining_mark_typed_after_a_letter_joins_its_grapheme() {
        let mut editor = editor(&[(TEXT, "e")]);
        let id = ids(&editor)[0];

        let caret = editor.insert_text(id, at(1), "\u{0301}").unwrap();

        assert_eq!(caret, at(1));
        assert_eq!(editor.document().block(id).unwrap().len_graphemes().get(), 1);
    }

    #[test]
    fn an_atom_takes_one_grapheme_offset() {
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];

        let caret = editor.insert_atom(id, at(1), atom("@an")).unwrap();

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
        editor.toggle_mark(id, at(0)..at(2), Mark::Bold);
        editor.insert_atom(id, at(1), atom("@an"));

        editor.insert_text(id, at(2), "x");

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
        editor.insert_atom(id, at(1), atom("@an"));

        editor.remove_range(id, at(0)..at(3));

        let block = editor.document().block(id).unwrap();
        assert!(block.is_empty());
        assert_eq!(block.text_plain(), "");
    }

    #[test]
    fn splitting_at_an_atom_boundary_keeps_it_whole() {
        let mut editor = editor(&[(TEXT, "ab")]);
        let id = ids(&editor)[0];
        editor.insert_atom(id, at(1), atom("@an"));

        let created = editor.split_block(id, at(1), TEXT, BlockAttrs::default()).unwrap();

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
        editor.insert_atom(id, at(1), atom("@an"));

        editor.toggle_mark(id, at(0)..at(3), Mark::Bold);

        let inlines = inlines_of(&editor, id);
        assert!(matches!(inlines[1], Inline::Atom(_)));
        assert_eq!(inlines[0], Inline::Text(InlineText::new("a", bold())));
        assert_eq!(inlines[2], Inline::Text(InlineText::new("b", bold())));
    }

    #[test]
    fn common_marks_ignores_atoms() {
        let mut editor = editor(&[(TEXT, "a")]);
        let id = ids(&editor)[0];
        editor.toggle_mark(id, at(0)..at(1), Mark::Bold);
        editor.insert_atom(id, at(1), atom("@an"));
        editor.insert_text(id, at(2), "b");

        let block = editor.document().block(id).unwrap();
        assert_eq!(block.text_plain(), "a@anb");
        assert_eq!(block.common_marks(at(0)..at(3)), Marks::default());
        assert_eq!(block.common_marks(at(0)..at(1)), bold());
    }

    #[test]
    fn splitting_keeps_the_marks_on_both_sides() {
        let mut editor = editor(&[(TEXT, "hello world")]);
        let id = ids(&editor)[0];
        editor.toggle_mark(id, at(0)..at(5), Mark::Bold);

        let created = editor.split_block(id, at(5), TEXT, BlockAttrs::default()).unwrap();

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

        let created = editor.split_block(id, at(7), kind, attrs.clone()).unwrap();

        let block = editor.document().block(created).unwrap();
        assert_eq!(block.kind(), kind);
        assert_eq!(block.attrs(), &attrs);
    }

    /// A kind that holds other blocks.
    const QUOTE: BlockType = BlockType::new("quote");

    /// A schema where `QUOTE` holds other blocks.
    fn container_schema() -> Schema {
        let mut schema = schema();
        schema.insert(QUOTE, BlockRule { is_container: true, ..BlockRule::default() });

        schema
    }

    /// A quote holding one block per `children`, followed by a paragraph.
    fn quote_editor(children: &[&str]) -> (Editor, BlockId, Vec<BlockId>, BlockId) {
        let quote_id = BlockId::new();
        let mut quote = Block::with_text(quote_id, QUOTE, "quote");
        let mut child_ids = Vec::new();
        for text in children {
            let id = BlockId::new();
            quote.children.push(Block::with_text(id, TEXT, text));
            child_ids.push(id);
        }
        let after_id = BlockId::new();
        let after = Block::with_text(after_id, TEXT, "after");

        (
            Editor::new(Document::from_tree(vec![quote, after]), container_schema()),
            quote_id,
            child_ids,
            after_id,
        )
    }

    #[test]
    fn enter_on_a_quote_with_children_opens_a_first_child() {
        let (mut editor, quote, children, _) = quote_editor(&["child"]);
        editor.place_caret(Point { block_id: quote, index: at(3) }, false);

        editor.insert_newline_at_selection();

        let created = editor.caret().block_id;
        let block = editor.document().block(quote).unwrap();
        assert_eq!(block.children().len(), 2);
        assert_eq!(block.children()[0].id(), created);
        assert_eq!(block.children()[1].id(), children[0]);
        assert_eq!(text_of(&editor, quote), "quo");
        assert_eq!(text_of(&editor, created), "te");
        assert_eq!(editor.document().parent_of(created), Some(quote));
    }

    #[test]
    fn enter_at_the_end_of_a_container_line_opens_an_empty_first_child() {
        let (mut editor, quote, children, _) = quote_editor(&["child"]);
        editor.place_caret(Point { block_id: quote, index: at(5) }, false);

        editor.insert_newline_at_selection();

        let created = editor.caret().block_id;
        let block = editor.document().block(quote).unwrap();
        assert_eq!(block.children()[0].id(), created);
        assert_eq!(text_of(&editor, created), "");
        assert_eq!(block.children()[1].id(), children[0]);
    }

    #[test]
    fn enter_in_a_child_stays_inside_the_quote() {
        let (mut editor, quote, children, _) = quote_editor(&["one"]);
        editor.place_caret(Point { block_id: children[0], index: at(1) }, false);

        editor.insert_newline_at_selection();

        assert_eq!(editor.document().block(quote).unwrap().children().len(), 2);
        assert_eq!(editor.document().parent_of(editor.caret().block_id), Some(quote));
    }

    #[test]
    fn enter_on_the_empty_last_child_leaves_the_quote() {
        let (mut editor, quote, children, after) = quote_editor(&[""]);
        editor.place_caret(Point { block_id: children[0], index: GraphemeOffset::ZERO }, false);

        editor.insert_newline_at_selection();

        assert!(editor.document().block(quote).unwrap().children().is_empty());
        assert_eq!(editor.caret().block_id, children[0]);
        assert_eq!(editor.document().block_ids(), [quote, children[0], after]);
    }

    #[test]
    fn backspace_at_the_start_of_the_quote_moves_its_children_out() {
        let (mut editor, quote, children, after) = quote_editor(&["child"]);
        editor.place_caret(Point { block_id: quote, index: GraphemeOffset::ZERO }, false);

        editor.delete_backward_at_selection();

        let block = editor.document().block(quote).unwrap();
        assert_eq!(block.kind(), TEXT);
        assert!(block.children().is_empty());
        assert_eq!(editor.document().block_ids(), [quote, children[0], after]);
    }

    #[test]
    fn backspace_at_the_start_of_the_first_child_merges_it_into_the_quote() {
        let (mut editor, quote, children, _) = quote_editor(&["child"]);
        editor.place_caret(Point { block_id: children[0], index: GraphemeOffset::ZERO }, false);

        editor.delete_backward_at_selection();

        assert_eq!(text_of(&editor, quote), "quotechild");
        assert_eq!(editor.caret(), Point { block_id: quote, index: at(5) });
        assert!(editor.document().block(quote).unwrap().children().is_empty());
    }

    #[test]
    fn delete_at_the_end_of_the_quote_pulls_the_first_child_up() {
        let (mut editor, quote, children, _) = quote_editor(&["child"]);
        editor.place_caret(Point { block_id: quote, index: at(5) }, false);

        editor.delete_forward_at_selection();

        assert_eq!(text_of(&editor, quote), "quotechild");
        assert!(editor.document().block(children[0]).is_none());
    }

    #[test]
    fn tab_moves_the_block_into_the_previous_block_sibling() {
        let (mut editor, quote, _, after) = quote_editor(&[]);
        editor.place_caret(Point { block_id: after, index: GraphemeOffset::ZERO }, false);

        editor.indent_at_selection();

        assert_eq!(editor.document().parent_of(after), Some(quote));
        assert_eq!(editor.document().block(quote).unwrap().children().len(), 1);
    }

    #[test]
    fn tab_moves_a_sibling_into_the_same_quote() {
        let (mut editor, quote, _, after) = quote_editor(&["first"]);
        editor.place_caret(Point { block_id: after, index: GraphemeOffset::ZERO }, false);

        editor.indent_at_selection();

        let children = editor.document().block(quote).unwrap().children();
        assert_eq!(children.len(), 2);
        assert_eq!(children[1].id(), after);
    }

    #[test]
    fn shift_tab_moves_the_block_out_after_the_quote() {
        let (mut editor, quote, children, after) = quote_editor(&["one", "two"]);
        editor.place_caret(Point { block_id: children[0], index: GraphemeOffset::ZERO }, false);

        editor.outdent_at_selection();

        assert_eq!(editor.document().parent_of(children[0]), None);
        assert_eq!(editor.document().block_ids(), [quote, children[1], children[0], after]);
    }

    #[test]
    fn deleting_a_quote_takes_its_subtree() {
        let lead_id = BlockId::new();
        let quote_id = BlockId::new();
        let child_id = BlockId::new();
        let after_id = BlockId::new();
        let mut quote = Block::with_text(quote_id, QUOTE, "q");
        quote.children.push(Block::with_text(child_id, TEXT, "c"));
        let lead = Block::with_text(lead_id, TEXT, "lead");
        let after = Block::with_text(after_id, TEXT, "after");
        let mut editor =
            Editor::new(Document::from_tree(vec![lead, quote, after]), container_schema());
        editor.place_caret(Point { block_id: lead_id, index: at(4) }, false);
        editor.place_caret(Point { block_id: child_id, index: at(1) }, true);

        editor.delete_backward_at_selection();

        assert!(editor.document().block(quote_id).is_none());
        assert!(editor.document().block(child_id).is_none());
        assert_eq!(editor.document().blocks().len(), 2);
        assert_eq!(text_of(&editor, lead_id), "lead");
    }

    #[test]
    fn a_selected_quote_returns_its_child_as_a_separate_block() {
        let (mut editor, quote, children, after) = quote_editor(&["child"]);
        editor.place_caret(Point { block_id: quote, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: after, index: at(5) }, true);

        let blocks = editor.blocks_at_selection();

        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0].id(), quote);
        assert_eq!(blocks[1].id(), children[0]);
        assert_eq!(blocks[2].id(), after);
        assert!(blocks.iter().all(|block| block.children().is_empty()));
    }

    #[test]
    fn pasting_a_tree_keeps_the_children() {
        let mut editor = editor(&[(TEXT, "")]);
        let child =
            BlockData::new(TEXT, vec![Inline::Text(InlineText::new("child", Marks::default()))]);
        let mut quote = BlockData::new(QUOTE, Vec::new());
        quote.children.push(child);

        editor.insert_blocks_at_selection(vec![quote]);

        let block = &editor.document().blocks()[0];
        assert_eq!(block.kind(), QUOTE);
        assert_eq!(block.children().len(), 1);
        assert_eq!(block.children()[0].text_plain(), "child");
    }

    #[test]
    fn select_all_ends_at_the_last_child() {
        let (mut editor, quote, _, after) = quote_editor(&["child"]);

        editor.select_all();

        let (start, end) = editor.get_selection_points();
        assert_eq!(start, Point { block_id: quote, index: GraphemeOffset::ZERO });
        assert_eq!(end, Point { block_id: after, index: at(5) });
    }

    #[test]
    fn tab_moves_every_selected_block_into_the_container() {
        let quote = Block::with_text(BlockId::new(), QUOTE, "q");
        let first = Block::with_text(BlockId::new(), TEXT, "one");
        let second = Block::with_text(BlockId::new(), TEXT, "two");
        let (quote_id, first_id, second_id) = (quote.id(), first.id(), second.id());
        let mut editor =
            Editor::new(Document::from_tree(vec![quote, first, second]), container_schema());
        editor.place_caret(Point { block_id: first_id, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: second_id, index: at(3) }, true);

        editor.indent_at_selection();

        let children = editor.document().block(quote_id).unwrap().children();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0].id(), first_id);
        assert_eq!(children[1].id(), second_id);
    }

    #[test]
    fn shift_tab_moves_every_selected_block_out_in_order() {
        let mut quote = Block::with_text(BlockId::new(), QUOTE, "q");
        let first = Block::with_text(BlockId::new(), TEXT, "one");
        let second = Block::with_text(BlockId::new(), TEXT, "two");
        let after = Block::with_text(BlockId::new(), TEXT, "after");
        let (quote_id, first_id, second_id, after_id) =
            (quote.id(), first.id(), second.id(), after.id());
        quote.children.push(first);
        quote.children.push(second);
        let mut editor = Editor::new(Document::from_tree(vec![quote, after]), container_schema());
        editor.place_caret(Point { block_id: first_id, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: second_id, index: at(3) }, true);

        editor.outdent_at_selection();

        assert_eq!(editor.document().block_ids(), [quote_id, first_id, second_id, after_id]);
        assert_eq!(editor.document().parent_of(first_id), None);
        assert_eq!(editor.document().parent_of(second_id), None);
    }

    #[test]
    fn tab_leaves_children_inside_their_container() {
        let (mut editor, quote, children, _) = quote_editor(&["one", "two"]);
        editor.place_caret(Point { block_id: children[0], index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: children[1], index: at(3) }, true);

        editor.indent_at_selection();

        let block = editor.document().block(quote).unwrap();
        assert_eq!(block.children().len(), 2);
        assert_eq!(block.children()[0].id(), children[0]);
        assert_eq!(block.children()[1].id(), children[1]);
    }

    #[test]
    fn shift_tab_moves_a_block_out_and_leaves_the_blocks_inside_it() {
        let mut outer = Block::with_text(BlockId::new(), QUOTE, "a");
        let mut inner = Block::with_text(BlockId::new(), QUOTE, "b");
        let child = Block::with_text(BlockId::new(), TEXT, "c");
        let (outer_id, inner_id, child_id) = (outer.id(), inner.id(), child.id());
        inner.children.push(child);
        outer.children.push(inner);
        let mut editor = Editor::new(Document::from_tree(vec![outer]), container_schema());
        editor.place_caret(Point { block_id: outer_id, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: child_id, index: at(1) }, true);

        editor.outdent_at_selection();

        assert_eq!(editor.document().parent_of(outer_id), None);
        assert_eq!(editor.document().parent_of(inner_id), None);
        assert_eq!(editor.document().parent_of(child_id), Some(inner_id));
    }
}
