//! The whole document: an ordered list of blocks, and the edits that span them.

use super::{Block, BlockId, BlockKind};

/// Convert a character index into the UTF-16 code unit index Freya uses for
/// carets and selections.
///
/// The model counts characters because that is what Rust strings are made of.
/// Freya counts UTF-16 code units, which only differs for characters outside the
/// Basic Multilingual Plane (emoji, some symbols). Every crossing between the
/// text editor and the model goes through this pair of helpers.
pub fn char_to_utf16(text: &str, char_index: usize) -> usize {
    text.chars().take(char_index).map(char::len_utf16).sum()
}

/// Convert a UTF-16 code unit index from Freya into a character index.
pub fn utf16_to_char(text: &str, utf16_index: usize) -> usize {
    let mut utf16 = 0;
    for (char_index, character) in text.chars().enumerate() {
        if utf16 + character.len_utf16() > utf16_index {
            return char_index;
        }
        utf16 += character.len_utf16();
    }
    text.chars().count()
}

/// The whole document: an ordered list of blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    blocks: Vec<Block>,
    next_id: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// A document holding a single empty paragraph.
    pub fn new() -> Self {
        Self::from_blocks([(BlockKind::Paragraph, String::new())])
    }

    pub fn from_blocks(blocks: impl IntoIterator<Item = (BlockKind, String)>) -> Self {
        let mut next_id = 0;
        let blocks = blocks
            .into_iter()
            .map(|(kind, text)| {
                let id = BlockId::new(next_id);
                next_id += 1;
                Block::with_text(id, kind, &text)
            })
            .collect();
        Self { blocks, next_id }
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.blocks.iter().find(|block| block.id() == id)
    }

    pub fn block_mut(&mut self, id: BlockId) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|block| block.id() == id)
    }

    pub fn index_of(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|block| block.id() == id)
    }

    pub fn previous_id(&self, id: BlockId) -> Option<BlockId> {
        let index = self.index_of(id)?;
        self.blocks.get(index.checked_sub(1)?).map(Block::id)
    }

    pub fn next_id(&self, id: BlockId) -> Option<BlockId> {
        let index = self.index_of(id)?;
        self.blocks.get(index + 1).map(Block::id)
    }

    pub fn set_kind(&mut self, id: BlockId, kind: BlockKind) {
        if let Some(block) = self.block_mut(id) {
            block.set_kind(kind);
        }
    }

    /// Split a block at a character offset, returning the block created below.
    pub fn split(&mut self, id: BlockId, at: usize) -> Option<BlockId> {
        let index = self.index_of(id)?;
        let tail;
        let kind;
        {
            let block = &mut self.blocks[index];
            kind = block.kind().on_split();
            tail = block.split_cells(at);
        }

        let new_id = self.allocate_id();
        let mut created = Block::new(new_id, kind);
        created.set_cells(tail);
        self.blocks.insert(index + 1, created);
        Some(new_id)
    }

    /// Merge a block into the one above it, returning the surviving block and
    /// the character offset where the two texts joined.
    pub fn merge_with_previous(&mut self, id: BlockId) -> Option<(BlockId, usize)> {
        let index = self.index_of(id)?;
        let previous = index.checked_sub(1)?;

        let caret = self.blocks[previous].len_chars();
        let removed = self.blocks.remove(index);

        let mut cells = self.blocks[previous].cells();
        cells.extend(removed.cells());
        self.blocks[previous].set_cells(cells);

        Some((self.blocks[previous].id(), caret))
    }

    /// The number shown next to an ordered list item.
    pub fn ordered_number(&self, index: usize) -> usize {
        let mut number = 0;
        for block in self.blocks[..=index].iter().rev() {
            if block.kind() != BlockKind::Numbered {
                break;
            }
            number += 1;
        }
        number
    }

    /// Delete everything between two points, merging the two boundary blocks into
    /// the first one. Returns where the caret belongs afterwards.
    pub fn delete_range(
        &mut self,
        start: (BlockId, usize),
        end: (BlockId, usize),
    ) -> Option<(BlockId, usize)> {
        let (start, end) = self.sorted(start, end);
        let start_index = self.index_of(start.0)?;
        let end_index = self.index_of(end.0)?;

        if start_index == end_index {
            self.blocks[start_index].remove_range(start.1..end.1);
            return Some(start);
        }

        let prefix = self.blocks[start_index].text_range(0..start.1);
        let suffix = self.blocks[end_index].text_range(end.1..usize::MAX);
        self.blocks[start_index].replace_text(&format!("{prefix}{suffix}"));
        self.blocks.drain(start_index + 1..=end_index);

        Some(start)
    }

    /// Put two points in document order.
    pub fn sorted(
        &self,
        a: (BlockId, usize),
        b: (BlockId, usize),
    ) -> ((BlockId, usize), (BlockId, usize)) {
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

    fn doc(blocks: &[(BlockKind, &str)]) -> Document {
        Document::from_blocks(blocks.iter().map(|(kind, text)| (*kind, text.to_string())))
    }

    fn bold() -> Marks {
        Marks::default().with(Mark::Bold, true)
    }

    fn first_id(document: &Document) -> BlockId {
        document.blocks()[0].id()
    }

    #[test]
    fn splitting_keeps_the_text_and_marks_on_both_sides() {
        let mut document = doc(&[(BlockKind::Paragraph, "hello world")]);
        let id = first_id(&document);
        document
            .block_mut(id)
            .unwrap()
            .toggle_mark(0..5, Mark::Bold);

        let created = document.split(id, 5).unwrap();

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
    fn splitting_a_heading_starts_a_paragraph() {
        let mut document = doc(&[(BlockKind::Heading(1), "Title")]);
        let id = first_id(&document);

        let created = document.split(id, 5).unwrap();

        assert_eq!(document.block(id).unwrap().kind(), BlockKind::Heading(1));
        assert_eq!(
            document.block(created).unwrap().kind(),
            BlockKind::Paragraph
        );
    }

    #[test]
    fn splitting_a_list_item_continues_the_list() {
        let mut document = doc(&[(BlockKind::Bulleted, "one")]);
        let id = first_id(&document);

        let created = document.split(id, 3).unwrap();

        assert_eq!(document.block(created).unwrap().kind(), BlockKind::Bulleted);
    }

    #[test]
    fn merging_reports_where_the_textes_join() {
        let mut document = doc(&[
            (BlockKind::Paragraph, "hello"),
            (BlockKind::Paragraph, " world"),
        ]);
        let second = document.blocks()[1].id();

        let (surviving, caret) = document.merge_with_previous(second).unwrap();

        assert_eq!(document.blocks().len(), 1);
        assert_eq!(
            document.block(surviving).unwrap().plain_text(),
            "hello world"
        );
        assert_eq!(caret, 5);
    }

    #[test]
    fn merging_the_first_block_does_nothing() {
        let mut document = doc(&[(BlockKind::Paragraph, "only")]);
        let id = first_id(&document);

        assert_eq!(document.merge_with_previous(id), None);
        assert_eq!(document.blocks().len(), 1);
    }

    #[test]
    fn ordered_list_numbering_restarts_after_a_paragraph() {
        let document = doc(&[
            (BlockKind::Numbered, "one"),
            (BlockKind::Numbered, "two"),
            (BlockKind::Paragraph, "break"),
            (BlockKind::Numbered, "one again"),
        ]);

        assert_eq!(document.ordered_number(0), 1);
        assert_eq!(document.ordered_number(1), 2);
        assert_eq!(document.ordered_number(3), 1);
    }

    #[test]
    fn deleting_inside_a_block_keeps_the_blocks() {
        let mut document = doc(&[(BlockKind::Paragraph, "hello")]);
        let id = document.blocks()[0].id();

        let caret = document.delete_range((id, 1), (id, 4));

        assert_eq!(caret, Some((id, 1)));
        assert_eq!(document.block(id).unwrap().plain_text(), "ho");
        assert_eq!(document.blocks().len(), 1);
    }

    #[test]
    fn deleting_across_blocks_merges_them() {
        let mut document = doc(&[
            (BlockKind::Paragraph, "one"),
            (BlockKind::Paragraph, "two"),
            (BlockKind::Paragraph, "three"),
        ]);
        let first = document.blocks()[0].id();
        let last = document.blocks()[2].id();

        let caret = document.delete_range((first, 1), (last, 2));

        assert_eq!(caret, Some((first, 1)));
        assert_eq!(document.blocks().len(), 1);
        assert_eq!(document.block(first).unwrap().plain_text(), "oree");
    }

    #[test]
    fn character_and_utf16_indices_round_trip() {
        let text = "Tiếng Việt có dấu";

        for char_index in 0..=text.chars().count() {
            let utf16_index = char_to_utf16(text, char_index);
            assert_eq!(utf16_to_char(text, utf16_index), char_index);
        }
    }

    #[test]
    fn characters_outside_the_basic_plane_take_two_utf16_units() {
        let text = "a😀b";

        assert_eq!(char_to_utf16(text, 1), 1);
        assert_eq!(char_to_utf16(text, 2), 3);
        assert_eq!(utf16_to_char(text, 2), 1);
        assert_eq!(utf16_to_char(text, 3), 2);
        assert_eq!(utf16_to_char(text, 99), 3);
    }
}
