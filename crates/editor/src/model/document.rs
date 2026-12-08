//! The whole document: an ordered list of blocks, and the edits that span them.

use super::{Block, BlockAttrs, BlockId, BlockType, GraphemeOffset};

/// The whole document: an ordered list of blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub(crate) blocks: Vec<Block>,
    pub(crate) next_id: u64,
}

impl Document {
    /// A document holding one block per `(kind, attributes, text)`.
    pub fn from_blocks(blocks: impl IntoIterator<Item = (BlockType, BlockAttrs, String)>) -> Self {
        let mut next_id = 0;
        let blocks = blocks
            .into_iter()
            .map(|(kind, attrs, text)| {
                let id = BlockId::new(next_id);
                next_id += 1;
                let mut block = Block::with_text(id, kind, &text);
                block.attrs = attrs;
                block
            })
            .collect();
        Self { blocks, next_id }
    }

    /// A document holding one empty block of `kind`.
    pub fn new(kind: BlockType) -> Self {
        Self::from_blocks([(kind, BlockAttrs::default(), String::new())])
    }
}

impl Document {
    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.blocks.iter().find(|block| block.id() == id)
    }

    pub fn block_index(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|block| block.id() == id)
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn next_block_id(&self, id: BlockId) -> Option<BlockId> {
        let index = self.block_index(id)?;
        self.blocks.get(index + 1).map(Block::id)
    }

    /// Put two points in document order.
    pub fn order_points(
        &self,
        a: (BlockId, GraphemeOffset),
        b: (BlockId, GraphemeOffset),
    ) -> ((BlockId, GraphemeOffset), (BlockId, GraphemeOffset)) {
        let order = match (self.block_index(a.0), self.block_index(b.0)) {
            (Some(a_index), Some(b_index)) => a_index.cmp(&b_index),
            _ => std::cmp::Ordering::Equal,
        };

        match order {
            std::cmp::Ordering::Greater => (b, a),
            std::cmp::Ordering::Equal if a.1 > b.1 => (b, a),
            _ => (a, b),
        }
    }

    /// The block before `id`, if there is one.
    pub fn previous_block_id(&self, id: BlockId) -> Option<BlockId> {
        let index = self.block_index(id)?;
        self.blocks.get(index.checked_sub(1)?).map(Block::id)
    }
}
