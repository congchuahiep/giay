//! One mutable editing session over an `Editor`.
//!
//! A transaction borrows the editor, marks the blocks it changes, and
//! normalizes the affected parts of the tree when it is dropped.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::model::{
    Block, BlockAttrs, BlockData, BlockId, BlockType, ChildrenRule, GraphemeOffset, Inline,
    InlineAtom, InlineText, MarkType, Path, len_graphemes,
};

use super::inline;
use super::normalize;
use super::{Editor, Point, Selection};

/// The blocks a transaction changed, plus whether the top-level block list changed.
#[derive(Default)]
pub(super) struct DirtySet {
    /// Whether the top-level block list changed.
    pub(super) root: bool,
    /// Blocks whose kind or direct child list changed.
    pub(super) blocks: BTreeSet<BlockId>,
}

impl DirtySet {
    /// Whether no block and no top-level list is marked.
    pub(super) fn is_empty(&self) -> bool {
        !self.root && self.blocks.is_empty()
    }
}

/// A mutable editing session over one `Editor`.
pub struct Transaction<'a> {
    /// The editor borrowed for the session.
    pub(super) editor: &'a mut Editor,
    /// The blocks changed during the session, normalized when it ends.
    dirty: DirtySet,
}

impl<'a> Transaction<'a> {
    /// Start an editing session for `editor`.
    pub(super) fn new(editor: &'a mut Editor) -> Self {
        Self { editor, dirty: DirtySet::default() }
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }

        let dirty = std::mem::take(&mut self.dirty);
        if dirty.is_empty() {
            return;
        }
        if normalize::normalize_dirty(&mut self.editor.doc, &self.editor.schema, dirty) {
            self.touch_document();
        }
    }
}

impl std::ops::Deref for Transaction<'_> {
    type Target = Editor;

    fn deref(&self) -> &Editor {
        self.editor
    }
}

impl Transaction<'_> {
    /// Delete the selection or the grapheme before the caret, merge the caret block into the one
    /// above it, replace a caret void block with an empty default block, focus a void sibling
    /// above the caret block, or turn a special block at the caret start into Paragraph.
    pub fn delete_backward_at_selection(&mut self) {
        if self.delete_selection() {
            return;
        }

        if self.is_void_at_caret() {
            let block = self.editor.selection.focus.block_id;
            let Some(path) = self.editor.doc.path_of(block) else {
                return;
            };
            let index = path.last().copied().unwrap_or(0);
            let _ = self.take_block(block);
            let id = BlockId::new();
            let created = Block::new(id, self.editor.schema.default_kind());
            if let Some(siblings) = self.siblings_mut_at_path(&path) {
                siblings.insert(index.min(siblings.len()), created);
            }
            self.editor.selection =
                Selection::caret(Point { block_id: id, index: GraphemeOffset::ZERO });
            self.editor.request_focus(id);
            return;
        }

        let caret = self.editor.selection.focus;
        if !caret.index.is_zero() {
            self.remove_range(caret.block_id, caret.index - 1..caret.index);
            self.editor.selection =
                Selection::caret(Point { block_id: caret.block_id, index: caret.index - 1 });
            return;
        }

        if self.block_kind_at_caret() != Some(self.editor.schema.default_kind()) {
            self.set_block_kind_at_selection(
                self.editor.schema.default_kind(),
                BlockAttrs::default(),
            );
            return;
        }

        if let Some(previous) = self.editor.doc.previous_block_sibling(caret.block_id)
            && self.is_void(previous)
        {
            self.editor.selection =
                Selection::caret(Point { block_id: previous, index: GraphemeOffset::ZERO });
            self.editor.request_focus(previous);
            return;
        }

        if let Some((previous, index)) = self.merge_block_into_previous(caret.block_id) {
            self.editor.selection = Selection::caret(Point { block_id: previous, index });
            self.editor.request_focus(previous);
        }
    }

    /// Delete everything between two points, merging the two boundary blocks into
    /// the first one. Returns where the caret belongs afterwards.
    pub fn delete_between(
        &mut self,
        start: (BlockId, GraphemeOffset),
        end: (BlockId, GraphemeOffset),
    ) -> Option<(BlockId, GraphemeOffset)> {
        let (start, end) = self.editor.doc.order_points(start, end);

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
        self.editor.doc.path_of(block)?;
        let previous = self.editor.doc.previous_block(block);
        let _ = self.take_block(block);

        if self.editor.doc.blocks().is_empty() {
            let id = BlockId::new();
            self.editor.doc.blocks.push(Block::new(id, self.editor.schema.default_kind()));
            self.touch_document();
            return Some(Point { block_id: id, index: GraphemeOffset::ZERO });
        }

        if let Some(previous) = previous.and_then(|id| self.editor.doc.block(id)) {
            return Some(Point { block_id: previous.id(), index: previous.len_graphemes() });
        }

        self.editor
            .doc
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
            let block = self.editor.selection.focus.block_id;
            if let Some(point) = self.delete_block(block) {
                self.editor.place_caret(point, false);
            }
            return;
        }

        let caret = self.editor.selection.focus;
        let Some(block) = self.editor.doc.block(caret.block_id) else {
            return;
        };
        let length = block.len_graphemes();

        if caret.index < length {
            self.remove_range(caret.block_id, caret.index..caret.index + 1);
            return;
        }

        if let Some(next) = self.editor.doc.next_block(caret.block_id) {
            self.delete_between((caret.block_id, length), (next, GraphemeOffset::ZERO));
        }
    }

    /// Remove the selected text, if any.
    pub fn delete_selection(&mut self) -> bool {
        if self.editor.selection.is_collapsed() {
            return false;
        }

        let (start, end) = self.get_selection_points();
        let Some((block, index)) =
            self.delete_between((start.block_id, start.index), (end.block_id, end.index))
        else {
            return false;
        };

        let previous = self.editor.selection.focus.block_id;
        self.editor.selection = Selection::caret(Point { block_id: block, index });
        if block != previous {
            self.editor.refocus_at_selection();
        }
        true
    }

    /// Duplicate `block` and its children right after it, returning the copy's ID.
    pub fn duplicate_block(&mut self, block: BlockId) -> Option<BlockId> {
        let copy = self.editor.doc.block(block)?.duplicate();
        let id = copy.id();
        self.insert_blocks_after(block, [copy]);
        Some(id)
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
            if moved.iter().any(|moved_block| self.editor.doc.is_inside(block, *moved_block)) {
                continue;
            }
            let Some(previous_block) = self.editor.doc.previous_block_sibling(block) else {
                continue;
            };
            let Some(previous_block_kind) = self.editor.doc.block(previous_block).map(Block::kind)
            else {
                continue;
            };
            if !matches!(self.editor.schema.children_rule(previous_block_kind), ChildrenRule::Any) {
                continue;
            }
            let existing = self
                .editor
                .doc
                .block(previous_block)
                .map(|block| block.children().len())
                .unwrap_or(0);
            let Some(taken) = self.take_block(block) else {
                continue;
            };
            let index = existing;

            if self.insert_child(previous_block, index, taken) {
                moved.push(block);
            }
        }
        self.editor.refocus_at_selection();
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

        let caret = self.editor.selection.focus;
        if let Some(index) = self.insert_atom(caret.block_id, caret.index, atom) {
            self.editor.selection = Selection::caret(Point { block_id: caret.block_id, index });
        }
        self.editor.preedit = None;
    }

    /// Insert `data` right after the block `after`, as its sibling.
    pub fn insert_block_after(&mut self, after: BlockId, data: BlockData) -> Option<BlockId> {
        self.editor.doc.path_of(after)?;
        let block = Block::from_data(data);
        let id = block.id();
        self.insert_blocks_after(after, [block]);
        Some(id)
    }

    /// Insert `blocks` right after the block `id`, as its siblings.
    pub fn insert_blocks_after(&mut self, id: BlockId, blocks: impl IntoIterator<Item = Block>) {
        let blocks: Vec<Block> = blocks.into_iter().collect();
        if blocks.is_empty() {
            return;
        }

        let Some(path) = self.editor.doc.path_of(id) else {
            return;
        };
        let Some(index) = path.last().copied() else {
            return;
        };

        let parent = self.editor.doc.parent_of(id);
        match parent {
            Some(parent) => self.mark_child_list(parent),
            None => self.mark_all(),
        }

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
            {
                let target = self.block_mut(caret.block_id).expect("the caret block exists");
                target.kind = first.kind;
                target.attrs = first.attrs;
                target.inlines = first.inlines;
                let mut children = first.children;
                children.append(&mut target.children);
                target.children = children;
            }
            self.mark_kind_change(caret.block_id);
        }

        let last_id = pasted.last().map(Block::id).unwrap_or(caret.block_id);
        if !pasted.is_empty() {
            self.insert_blocks_after(caret.block_id, pasted);
        }

        let point = Point { block_id: last_id, index: last_index };
        self.editor.place_caret(point, false);
        self.editor.request_focus(last_id);
    }

    /// Split the caret block, or leave the heading, list or container the caret
    /// is in when the block is empty.
    ///
    /// The new block keeps the kind a continuation rule names and starts with no
    /// attributes, so `Enter` never carries the state of the block above.
    pub fn insert_newline_at_selection(&mut self) {
        self.delete_selection();

        let caret = self.editor.selection.focus;
        let Some(block) = self.editor.doc.block(caret.block_id) else {
            return;
        };
        let kind = block.kind();
        let is_empty = block.is_empty();

        if self.editor.schema.is_void(kind) {
            if let Some(created) = self.split_block(
                caret.block_id,
                GraphemeOffset::ZERO,
                self.editor.schema.default_kind(),
                BlockAttrs::default(),
            ) {
                self.editor.selection =
                    Selection::caret(Point { block_id: created, index: GraphemeOffset::ZERO });
                self.editor.request_focus(created);
            }
            return;
        }

        if matches!(self.editor.schema.children_rule(kind), ChildrenRule::Any)
            && !block.children().is_empty()
        {
            let Some(target) = self.block_mut(caret.block_id) else {
                return;
            };
            let tail = inline::split_off(&mut target.inlines, caret.index);
            let mut created = Block::new(BlockId::new(), self.editor.schema.continuation(kind));
            created.inlines = tail;
            inline::normalize(&mut created.inlines);
            let created_id = created.id();
            self.insert_child(caret.block_id, 0, created);
            self.editor.selection =
                Selection::caret(Point { block_id: created_id, index: GraphemeOffset::ZERO });
            self.editor.request_focus(created_id);
            return;
        }

        if is_empty && block.children().is_empty() && kind != self.editor.schema.default_kind() {
            self.set_block_kind(
                caret.block_id,
                self.editor.schema.default_kind(),
                BlockAttrs::default(),
            );
            return;
        }

        if is_empty && self.editor.doc.is_last_child(caret.block_id) {
            self.outdent_at_selection();
            return;
        }

        let continuation = self.editor.schema.continuation(kind);

        if let Some(created) =
            self.split_block(caret.block_id, caret.index, continuation, BlockAttrs::default())
        {
            self.editor.selection =
                Selection::caret(Point { block_id: created, index: GraphemeOffset::ZERO });
            self.editor.request_focus(created);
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

        let caret = self.editor.selection.focus;
        let Some(index) = self.insert_text(caret.block_id, caret.index, text) else {
            return;
        };

        self.editor.selection = Selection::caret(Point { block_id: caret.block_id, index });
        self.editor.preedit = None;
    }

    /// Merge `block` into the block above it, returning the surviving block and
    /// the offset where the two texts joined.
    pub fn merge_block_into_previous(
        &mut self,
        block: BlockId,
    ) -> Option<(BlockId, GraphemeOffset)> {
        let previous = self.editor.doc.previous_block(block)?;
        let caret = self.editor.doc.block(previous)?.len_graphemes();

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
            if moves.iter().any(|(moved, _)| self.editor.doc.is_inside(block, *moved)) {
                continue;
            }
            let Some(parent) = self.editor.doc.parent_of(block) else {
                continue;
            };
            let Some(parent_kind) = self.editor.doc.block(parent).map(Block::kind) else {
                continue;
            };
            if matches!(self.editor.schema.children_rule(parent_kind), ChildrenRule::Single(_)) {
                continue;
            }
            moves.push((block, parent));
        }

        // Applying the moves bottom up keeps the siblings in their order.
        for (block, parent) in moves.into_iter().rev() {
            let Some(taken) = self.take_block(block) else {
                continue;
            };
            self.insert_blocks_after(parent, [taken]);
        }
        self.editor.refocus_at_selection();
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

    /// Replace the attributes of `block`.
    pub fn set_block_attrs(&mut self, block: BlockId, attrs: BlockAttrs) {
        if let Some(target) = self.block_mut(block) {
            target.attrs = attrs;
        }
    }

    /// Change the kind and the attributes of `block`.
    pub fn set_block_kind(&mut self, block: BlockId, kind: BlockType, attrs: BlockAttrs) {
        let changed = if let Some(target) = self.block_mut(block) {
            target.kind = kind;
            target.attrs = attrs;
            true
        } else {
            false
        };
        if changed {
            self.mark_kind_change(block);
        }
    }

    /// Change the kind and the attributes of every block the selection touches.
    pub fn set_block_kind_at_selection(&mut self, kind: BlockType, attrs: BlockAttrs) {
        let ids = self.block_ids_between(
            self.get_selection_points().0.block_id,
            self.get_selection_points().1.block_id,
        );
        if ids.is_empty() {
            return;
        }
        for id in ids {
            self.set_block_kind(id, kind, attrs.clone());
        }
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
    pub fn toggle_mark(&mut self, block: BlockId, range: Range<GraphemeOffset>, mark: MarkType) {
        if let Some(target) = self.block_mut(block) {
            inline::toggle_mark_range(&mut target.inlines, range, mark);
        }
    }

    /// Toggle a mark over the selection.
    pub fn toggle_mark_at_selection(&mut self, mark: MarkType) {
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

impl Transaction<'_> {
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
        let found = find(&mut self.editor.doc.blocks, block)?;
        Some(found)
    }

    fn block_mut_at_path(&mut self, path: &Path) -> Option<&mut Block> {
        let (first, rest) = path.split_first()?;
        self.touch_document();
        let mut block = self.editor.doc.blocks.get_mut(*first)?;
        for index in rest {
            block = block.children.get_mut(*index)?;
        }

        Some(block)
    }

    /// Put `block` at `index` among the children of `parent`, or after the last
    /// child when `index` is past them.
    fn insert_child(&mut self, parent: BlockId, index: usize, block: Block) -> bool {
        let Some(path) = self.editor.doc.path_of(parent) else {
            return false;
        };
        {
            let Some(target) = self.block_mut_at_path(&path) else {
                return false;
            };

            let index = index.min(target.children.len());
            target.children.insert(index, block);
        }
        self.mark_child_list(parent);
        true
    }

    fn mark_all(&mut self) {
        self.dirty.root = true;
    }

    fn mark_block(&mut self, block: BlockId) {
        self.dirty.blocks.insert(block);
    }

    fn mark_child_list(&mut self, parent: BlockId) {
        self.dirty.blocks.insert(parent);
    }

    fn mark_kind_change(&mut self, block: BlockId) {
        self.mark_block(block);
        if let Some(parent) = self.editor.doc.parent_of(block) {
            self.mark_child_list(parent);
        }
    }

    /// The mutable sibling list holding `path`.
    fn siblings_mut_at_path(&mut self, path: &Path) -> Option<&mut Vec<Block>> {
        if path.len() == 1 {
            self.touch_document();
            return Some(&mut self.editor.doc.blocks);
        }
        self.block_mut_at_path(&path.parent()?).map(|block| &mut block.children)
    }

    /// Remove `id` block with its subtree, returning the block.
    fn take_block(&mut self, id: BlockId) -> Option<Block> {
        let path = self.editor.doc.path_of(id)?;
        let parent = self.editor.doc.parent_of(id);
        let index = *path.last()?;
        let taken = self.siblings_mut_at_path(&path)?.remove(index);
        match parent {
            Some(parent) => self.mark_child_list(parent),
            None => self.mark_all(),
        }
        Some(taken)
    }

    /// Record that the document has been mutated.
    fn touch_document(&mut self) {
        self.editor.document_revision = self.editor.document_revision.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BlockData, BlockRule, Document, Schema};

    const TEXT: BlockType = BlockType::new("text");
    const IMAGE: BlockType = BlockType::new("image");
    const CAPTION: BlockType = BlockType::new("caption");
    const CALLOUT: BlockType = BlockType::new("callout");
    const CHILD: BlockType = BlockType::new("child");

    fn schema() -> Schema {
        let mut schema = Schema::new(TEXT);
        schema.insert(
            IMAGE,
            BlockRule {
                children: ChildrenRule::Single(CAPTION),
                is_void: true,
                ..BlockRule::default()
            },
        );
        schema.insert(
            CALLOUT,
            BlockRule { children: ChildrenRule::Single(CHILD), ..BlockRule::default() },
        );
        schema
    }

    #[test]
    fn a_transaction_publishes_a_normalized_tree_when_it_drops() {
        let mut editor =
            Editor::new(Document::from_blocks([BlockData::new(IMAGE, Vec::new())]), schema());
        let image = editor.document().blocks()[0].id();
        let caption = editor.document().blocks()[0].children()[0].id();

        let mut tx = editor.transaction();
        tx.set_block_kind(image, CALLOUT, BlockAttrs::default());
        assert_eq!(tx.document().block(image).unwrap().children()[0].kind(), CAPTION);
        drop(tx);

        let block = editor.document().block(image).unwrap();
        assert_eq!(block.kind(), CALLOUT);
        assert_eq!(block.children().len(), 1);
        let child = block.children()[0].id();
        assert_eq!(block.children()[0].kind(), CHILD);
        assert_eq!(editor.document().block_ids(), [image, child, caption]);
        assert_eq!(editor.document().parent_of(caption), None);
    }

    #[test]
    fn several_commands_in_one_transaction_normalize_together() {
        let first = BlockId::new();
        let second = BlockId::new();
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::new(TEXT, Vec::new()),
                BlockData::new(TEXT, Vec::new()),
            ]),
            schema(),
        );
        for block in editor.document().blocks() {
            if block.id() == first {
                assert_eq!(block.children().len(), 0);
            }
            if block.id() == second {
                assert_eq!(block.children().len(), 0);
            }
        }

        editor.select_all();
        let mut tx = editor.transaction();
        tx.set_block_kind_at_selection(IMAGE, BlockAttrs::default());
        assert!(tx.document().blocks().iter().all(|block| block.children().is_empty()));
        drop(tx);

        let blocks = editor.document().blocks();
        assert_eq!(blocks.len(), 2);
        for block in blocks {
            assert_eq!(block.kind(), IMAGE);
            assert_eq!(block.children().len(), 1);
            assert_eq!(block.children()[0].kind(), CAPTION);
        }
    }

    #[test]
    fn changing_a_single_slot_child_repairs_its_parent() {
        let mut editor =
            Editor::new(Document::from_blocks([BlockData::new(IMAGE, Vec::new())]), schema());
        let image = editor.document().blocks()[0].id();
        let old_caption = editor.document().blocks()[0].children()[0].id();

        let mut tx = editor.transaction();
        tx.set_block_kind(old_caption, TEXT, BlockAttrs::default());
        drop(tx);

        let image_block = editor.document().block(image).unwrap();
        assert_eq!(image_block.children().len(), 1);
        let new_caption = image_block.children()[0].id();
        assert_ne!(new_caption, old_caption);
        assert_eq!(image_block.children()[0].kind(), CAPTION);
        assert_eq!(editor.document().parent_of(old_caption), None);
    }

    #[test]
    fn normalizing_one_block_leaves_other_blocks_untouched() {
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "first"),
                BlockData::from_text(TEXT, "second"),
            ]),
            schema(),
        );
        let first = editor.document().blocks()[0].id();
        let second = editor.document().blocks()[1].id();

        let mut tx = editor.transaction();
        tx.set_block_kind(first, CALLOUT, BlockAttrs::default());
        drop(tx);

        assert_eq!(editor.document().block(first).unwrap().kind(), CALLOUT);
        assert_eq!(editor.document().block(second).unwrap().kind(), TEXT);
        assert_eq!(editor.document().block(second).unwrap().children().len(), 0);
    }
}
