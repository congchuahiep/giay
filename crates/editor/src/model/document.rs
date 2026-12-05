//! The whole document: an ordered list of blocks, and the edits that span them.

use super::{Block, BlockAttrs, BlockId, BlockType, GraphemeOffset};

/// The whole document: an ordered list of blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    blocks: Vec<Block>,
    next_id: u64,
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
                block.set_attrs(attrs);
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

    pub fn block_mut(&mut self, id: BlockId) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|block| block.id() == id)
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Delete everything between two points, merging the two boundary blocks into
    /// the first one. Returns where the caret belongs afterwards.
    pub fn delete_range(
        &mut self,
        start: (BlockId, GraphemeOffset),
        end: (BlockId, GraphemeOffset),
    ) -> Option<(BlockId, GraphemeOffset)> {
        let (start, end) = self.sorted(start, end);
        let start_index = self.index_of(start.0)?;
        let end_index = self.index_of(end.0)?;

        if start_index == end_index {
            self.blocks[start_index].remove_range(start.1..end.1);
            return Some(start);
        }

        let prefix = self.blocks[start_index].text_range(GraphemeOffset::ZERO..start.1);
        let suffix = self.blocks[end_index].text_range(end.1..GraphemeOffset::END);
        self.blocks[start_index].replace_text(&format!("{prefix}{suffix}"));
        self.blocks.drain(start_index + 1..=end_index);

        Some(start)
    }

    pub fn index_of(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|block| block.id() == id)
    }

    /// Merge a block into the one above it, returning the surviving block and
    /// the grapheme offset where the two texts joined.
    pub fn merge_with_previous(&mut self, id: BlockId) -> Option<(BlockId, GraphemeOffset)> {
        let index = self.index_of(id)?;
        let previous = index.checked_sub(1)?;

        let caret = self.blocks[previous].len_graphemes();
        let removed = self.blocks.remove(index);

        let mut cells = self.blocks[previous].char_cells();
        cells.extend(removed.char_cells());
        self.blocks[previous].set_char_cells(cells);

        Some((self.blocks[previous].id(), caret))
    }

    pub fn next_id(&self, id: BlockId) -> Option<BlockId> {
        let index = self.index_of(id)?;
        self.blocks.get(index + 1).map(Block::id)
    }

    /// The number shown next to an ordered list item.
    pub fn previous_id(&self, id: BlockId) -> Option<BlockId> {
        let index = self.index_of(id)?;
        self.blocks.get(index.checked_sub(1)?).map(Block::id)
    }

    pub fn set_kind(&mut self, id: BlockId, kind: BlockType, attrs: BlockAttrs) {
        if let Some(block) = self.block_mut(id) {
            block.set_kind(kind);
            block.set_attrs(attrs);
        }
    }

    /// Put two points in document order.
    pub fn sorted(
        &self,
        a: (BlockId, GraphemeOffset),
        b: (BlockId, GraphemeOffset),
    ) -> ((BlockId, GraphemeOffset), (BlockId, GraphemeOffset)) {
        let order = match (self.index_of(a.0), self.index_of(b.0)) {
            (Some(a_index), Some(b_index)) => a_index.cmp(&b_index),
            _ => std::cmp::Ordering::Equal,
        };

        match order {
            std::cmp::Ordering::Greater => (b, a),
            std::cmp::Ordering::Equal if a.1 > b.1 => (b, a),
            _ => (a, b),
        }
    }

    /// Split a block at a grapheme offset, returning the block created below.
    ///
    /// The new block gets `kind` and `attrs` as they are passed in; nothing here
    /// derives them from the block being split.
    pub fn split(
        &mut self,
        id: BlockId,
        at: GraphemeOffset,
        kind: BlockType,
        attrs: BlockAttrs,
    ) -> Option<BlockId> {
        let index = self.index_of(id)?;
        let tail;
        {
            let block = &mut self.blocks[index];
            tail = block.split_at_grapheme(at);
        }

        let new_id = self.allocate_id();
        let mut created = Block::new(new_id, kind);
        created.set_attrs(attrs);
        created.set_char_cells(tail);
        self.blocks.insert(index + 1, created);
        Some(new_id)
    }
}

impl Document {
    fn allocate_id(&mut self) -> BlockId {
        let id = BlockId::new(self.next_id);
        self.next_id += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Mark, Marks};

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A block with no attributes of its own.
    fn plain(kind: BlockType, text: &str) -> (BlockType, BlockAttrs, String) {
        (kind, BlockAttrs::default(), text.to_string())
    }

    fn doc(blocks: &[(BlockType, &str)]) -> Document {
        Document::from_blocks(blocks.iter().map(|(kind, text)| plain(*kind, text)))
    }

    fn bold() -> Marks {
        Marks::default().with(Mark::Bold, true)
    }

    fn at(index: usize) -> GraphemeOffset {
        GraphemeOffset::new(index)
    }

    fn first_id(document: &Document) -> BlockId {
        document.blocks()[0].id()
    }

    #[test]
    fn splitting_keeps_the_text_and_marks_on_both_sides() {
        let mut document = doc(&[(TEXT, "hello world")]);
        let id = first_id(&document);
        document
            .block_mut(id)
            .unwrap()
            .toggle_mark(at(0)..at(5), Mark::Bold);

        let created = document
            .split(id, at(5), TEXT, BlockAttrs::default())
            .unwrap();

        assert_eq!(document.blocks().len(), 2);
        assert_eq!(document.block(id).unwrap().plain_text(), "hello");
        assert_eq!(document.block(id).unwrap().runs()[0].marks, bold());
        assert_eq!(document.block(created).unwrap().plain_text(), " world");
        assert_eq!(
            document.block(created).unwrap().runs()[0].marks,
            Marks::default()
        );
    }

    #[test]
    fn splitting_gives_the_new_block_the_kind_and_attributes_it_is_handed() {
        let mut document = doc(&[(BlockType::new("code"), "fn main")]);
        let id = first_id(&document);
        let attrs = BlockAttrs::default().with_text("language", "rust");

        let created = document
            .split(id, at(7), BlockType::new("code"), attrs.clone())
            .unwrap();

        assert_eq!(
            document.block(created).unwrap().kind(),
            BlockType::new("code")
        );
        assert_eq!(document.block(created).unwrap().attrs(), &attrs);
    }

    #[test]
    fn merging_reports_where_the_textes_join() {
        let mut document = doc(&[(TEXT, "hello"), (TEXT, " world")]);
        let second = document.blocks()[1].id();

        let (surviving, caret) = document.merge_with_previous(second).unwrap();

        assert_eq!(document.blocks().len(), 1);
        assert_eq!(
            document.block(surviving).unwrap().plain_text(),
            "hello world"
        );
        assert_eq!(caret, at(5));
    }

    #[test]
    fn merging_the_first_block_does_nothing() {
        let mut document = doc(&[(TEXT, "only")]);
        let id = first_id(&document);

        assert_eq!(document.merge_with_previous(id), None);
        assert_eq!(document.blocks().len(), 1);
    }

    #[test]
    fn deleting_inside_a_block_keeps_the_blocks() {
        let mut document = doc(&[(TEXT, "hello")]);
        let id = document.blocks()[0].id();

        let caret = document.delete_range((id, at(1)), (id, at(4)));

        assert_eq!(caret, Some((id, at(1))));
        assert_eq!(document.block(id).unwrap().plain_text(), "ho");
        assert_eq!(document.blocks().len(), 1);
    }

    #[test]
    fn deleting_across_blocks_merges_them() {
        let mut document = doc(&[(TEXT, "one"), (TEXT, "two"), (TEXT, "three")]);
        let first = document.blocks()[0].id();
        let last = document.blocks()[2].id();

        let caret = document.delete_range((first, at(1)), (last, at(2)));

        assert_eq!(caret, Some((first, at(1))));
        assert_eq!(document.blocks().len(), 1);
        assert_eq!(document.block(first).unwrap().plain_text(), "oree");
    }
}
