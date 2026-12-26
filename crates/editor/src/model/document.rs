//! The whole document: a tree of blocks, and the reads that span them.
//!
//! Document keeps two orders at once: the blocks are stored as a nested tree, and
//! they are drawn as one flat sequence. A read that stays among the children of
//! one parent says so with `_sibling` (`previous_block_sibling`); a read with no
//! suffix works on the flattened sequence (`block_ids`, `next_block`,
//! `previous_block`), which is the order blocks appear on screen.

use super::{Block, BlockData, BlockId, BlockType, GraphemeOffset, Path};

/// The whole document: a tree of blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub(crate) blocks: Vec<Block>,
}

impl Document {
    /// A document holding one block per item, all at the top level.
    pub fn from_blocks(blocks: impl IntoIterator<Item = BlockData>) -> Self {
        Self { blocks: blocks.into_iter().map(Block::from_data).collect() }
    }

    /// A document holding `blocks` at the top level.
    #[cfg(test)]
    pub(crate) fn from_tree(blocks: Vec<Block>) -> Self {
        Self { blocks }
    }

    /// A document holding one empty block of `kind`.
    pub fn new(kind: BlockType) -> Self {
        Self::from_blocks([BlockData::new(kind, Vec::new())])
    }
}

impl Document {
    /// Find the block with this id, wherever it sits in the tree.
    pub fn block(&self, id: BlockId) -> Option<&Block> {
        fn find(blocks: &[Block], id: BlockId) -> Option<&Block> {
            for block in blocks {
                if block.id == id {
                    return Some(block);
                }
                if let Some(found) = find(&block.children, id) {
                    return Some(found);
                }
            }
            None
        }

        find(&self.blocks, id)
    }

    /// Every id of the tree, flattened the way the blocks are drawn: a block,
    /// then the blocks inside it, then its next sibling.
    pub fn block_ids(&self) -> Vec<BlockId> {
        fn walk(blocks: &[Block], ids: &mut Vec<BlockId>) {
            for block in blocks {
                ids.push(block.id);
                walk(&block.children, ids);
            }
        }

        let mut ids = Vec::new();
        walk(&self.blocks, &mut ids);
        ids
    }

    /// Get all the blocks at the top level, in order.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Whether `id` sits inside `ancestor`.
    pub fn is_inside(&self, id: BlockId, ancestor: BlockId) -> bool {
        let mut current = id;
        while let Some(parent) = self.parent_of(current) {
            if parent == ancestor {
                return true;
            }
            current = parent;
        }

        false
    }

    /// Whether the block with `id` is the last of its parent's children.
    pub fn is_last_child(&self, id: BlockId) -> bool {
        let Some(parent) = self.parent_of(id) else {
            return false;
        };

        self.block(parent).and_then(|block| block.children.last()).map(Block::id) == Some(id)
    }

    /// The block drawn right after `block`: its first child when it has one, then
    /// its next sibling, then the next block of an ancestor.
    pub fn next_block(&self, id: BlockId) -> Option<BlockId> {
        let ids = self.block_ids();
        let index = ids.iter().position(|block| *block == id)?;

        ids.get(index + 1).copied()
    }

    /// Put two points in document order.
    pub fn order_points(
        &self,
        a: (BlockId, GraphemeOffset),
        b: (BlockId, GraphemeOffset),
    ) -> ((BlockId, GraphemeOffset), (BlockId, GraphemeOffset)) {
        let order = match (self.path_of(a.0), self.path_of(b.0)) {
            (Some(a_path), Some(b_path)) => a_path.cmp(&b_path),
            _ => std::cmp::Ordering::Equal,
        };

        match order {
            std::cmp::Ordering::Greater => (b, a),
            std::cmp::Ordering::Equal if a.1 > b.1 => (b, a),
            _ => (a, b),
        }
    }

    /// The id of the block holding `id`, or `None` at the top level.
    pub fn parent_of(&self, id: BlockId) -> Option<BlockId> {
        let parent = self.path_of(id)?.parent()?;

        self.block_at_path(&parent).map(Block::id)
    }

    /// The position of `id`, as one child index per level from the top.
    ///
    /// Example
    /// -------
    /// ```
    /// # use editor::{
    /// #     BlockData, BlockRule, BlockType, ChildrenRule, Document, Editor, GraphemeOffset, Path,
    /// #     Point, Schema,
    /// # };
    /// let text = BlockType::new("text");
    /// let quote = BlockType::new("quote");
    /// let mut schema = Schema::new(text);
    /// schema.insert(quote, BlockRule { children: ChildrenRule::Any, ..BlockRule::default() });
    /// let mut editor = Editor::new(
    ///     Document::from_blocks([
    ///         BlockData::from_text(quote, "q"),
    ///         BlockData::from_text(text, "a")
    ///     ]),
    ///     schema,
    /// );
    ///
    /// let paragraph = editor.document().blocks()[1].id();
    /// assert_eq!(editor.document().path_of(paragraph), Some(Path::new([1])));
    ///
    /// // Tab on the paragraph under the quote makes it the quote's child.
    /// editor.place_caret(Point { block_id: paragraph, index: GraphemeOffset::ZERO }, false);
    /// let mut tx = editor.transaction();
    /// tx.indent_at_selection();
    /// drop(tx);
    ///
    /// assert_eq!(editor.document().path_of(paragraph), Some(Path::new([0, 0])));
    /// ```
    pub fn path_of(&self, id: BlockId) -> Option<Path> {
        fn find(blocks: &[Block], id: BlockId, path: &mut Vec<usize>) -> bool {
            for (index, block) in blocks.iter().enumerate() {
                path.push(index);
                if block.id == id || find(&block.children, id, path) {
                    return true;
                }
                path.pop();
            }
            false
        }

        let mut path = Vec::new();
        find(&self.blocks, id, &mut path).then(|| Path::new(path))
    }

    /// The block drawn right before `block`: the last block inside the one above
    /// it, or the parent when it has no earlier sibling.
    pub fn previous_block(&self, id: BlockId) -> Option<BlockId> {
        let ids = self.block_ids();
        let index = ids.iter().position(|block| *block == id)?;

        ids.get(index.checked_sub(1)?).copied()
    }

    /// The id of the sibling just before `id`, if it has one.
    pub fn previous_block_sibling(&self, id: BlockId) -> Option<BlockId> {
        let path = self.path_of(id)?;
        let index = path.last()?;
        let siblings = self.siblings_at_path(&path)?;

        siblings.get(index.checked_sub(1)?).map(Block::id)
    }
}

impl Document {
    fn block_at_path(&self, path: &Path) -> Option<&Block> {
        let (first, rest) = path.split_first()?;
        let mut block = self.blocks.get(*first)?;
        for index in rest {
            block = block.children.get(*index)?;
        }

        Some(block)
    }

    fn siblings_at_path(&self, path: &Path) -> Option<&[Block]> {
        match path.len() {
            1 => Some(&self.blocks),
            _ => self.block_at_path(&path.parent()?).map(|block| block.children.as_slice()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kind that holds other blocks.
    const QUOTE: BlockType = BlockType::new("quote");

    fn tree() -> (Document, BlockId, BlockId, BlockId) {
        let quote_id = BlockId::new();
        let child_id = BlockId::new();
        let after_id = BlockId::new();
        let mut quote = Block::with_text(quote_id, QUOTE, "q");
        quote.children.push(Block::with_text(child_id, BlockType::new("text"), "c"));
        let after = Block::with_text(after_id, BlockType::new("text"), "a");

        (Document::from_tree(vec![quote, after]), quote_id, child_id, after_id)
    }

    #[test]
    fn a_child_sits_after_its_parent() {
        let (document, quote, child, after) = tree();

        assert_eq!(document.block_ids(), [quote, child, after]);
        assert_eq!(document.parent_of(child), Some(quote));
        assert_eq!(document.parent_of(quote), None);
        assert_eq!(document.path_of(child), Some(Path::new([0, 0])));
    }

    #[test]
    fn walking_the_tree_reaches_the_children_before_the_next_root() {
        let (document, quote, child, after) = tree();

        assert_eq!(document.next_block(quote), Some(child));
        assert_eq!(document.next_block(child), Some(after));
        assert_eq!(document.next_block(after), None);
        assert_eq!(document.previous_block(after), Some(child));
        assert_eq!(document.previous_block(child), Some(quote));
    }
}
