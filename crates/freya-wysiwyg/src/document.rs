//! The document model behind the editor.
//!
//! The model is the single source of truth. A block owns a list of runs, and the
//! plain text a block hands to its text editor is the concatenation of those
//! runs. Inline formatting ("marks") lives on the runs, so the text the editor
//! manipulates and the text the view renders are always the same string.
//!
//! Nothing in this module touches the GUI, so every rule below is unit tested.

use std::ops::Range;

/// Inline formatting that applies to a run of characters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strikethrough: bool,
}

/// A single inline format, as toggled from the toolbar or a shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Code,
    Strikethrough,
}

impl Marks {
    pub fn has(self, mark: Mark) -> bool {
        match mark {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Code => self.code,
            Mark::Strikethrough => self.strikethrough,
        }
    }

    pub fn with(self, mark: Mark, enabled: bool) -> Self {
        let mut marks = self;
        match mark {
            Mark::Bold => marks.bold = enabled,
            Mark::Italic => marks.italic = enabled,
            Mark::Code => marks.code = enabled,
            Mark::Strikethrough => marks.strikethrough = enabled,
        }
        marks
    }

    pub fn intersect(self, other: Self) -> Self {
        Marks {
            bold: self.bold && other.bold,
            italic: self.italic && other.italic,
            code: self.code && other.code,
            strikethrough: self.strikethrough && other.strikethrough,
        }
    }
}

/// A run of characters sharing the same marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub marks: Marks,
}

impl Run {
    pub fn new(text: impl Into<String>, marks: Marks) -> Self {
        Self {
            text: text.into(),
            marks,
        }
    }
}

/// The shape of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading(u8),
    Bulleted,
    Numbered,
}

impl BlockKind {
    /// The kind a block becomes when the caret continues on a new line.
    ///
    /// Pressing Enter at the end of a heading starts a paragraph, and pressing
    /// Enter in a list keeps the list going.
    fn on_split(self) -> Self {
        match self {
            BlockKind::Heading(_) => BlockKind::Paragraph,
            kind => kind,
        }
    }
}

/// Identifies a block for the lifetime of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(u64);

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

/// Byte offset of a character index, or the end of the string.
fn byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

/// One paragraph, heading or list item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    id: BlockId,
    kind: BlockKind,
    runs: Vec<Run>,
}

impl Block {
    pub fn new(id: BlockId, kind: BlockKind) -> Self {
        Self {
            id,
            kind,
            runs: Vec::new(),
        }
    }

    pub fn with_text(id: BlockId, kind: BlockKind, text: &str) -> Self {
        let mut block = Self::new(id, kind);
        block.replace_text(text);
        block
    }

    pub fn id(&self) -> BlockId {
        self.id
    }

    pub fn kind(&self) -> BlockKind {
        self.kind
    }

    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    pub fn len_chars(&self) -> usize {
        self.runs.iter().map(|run| run.text.chars().count()).sum()
    }

    /// The text handed to the text editor, and the text the view renders.
    pub fn plain_text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }

    pub fn set_kind(&mut self, kind: BlockKind) {
        self.kind = kind;
    }

    /// Reconcile the runs with the text the text editor now holds.
    ///
    /// The text editor is a plain-text surface, so it reports edits as a new
    /// string rather than as run operations. Diffing against the previous text
    /// tells us exactly which characters changed, and the replacement inherits
    /// the marks of the character before it, like a word processor does.
    pub fn replace_text(&mut self, text: &str) {
        let old = self.cells();
        let new: Vec<char> = text.chars().collect();

        if old.len() == new.len() && old.iter().zip(&new).all(|((old, _), new)| old == new) {
            return;
        }

        let prefix = {
            let mut prefix = 0;
            while prefix < old.len() && prefix < new.len() && old[prefix].0 == new[prefix] {
                prefix += 1;
            }
            prefix
        };
        let suffix = {
            let mut suffix = 0;
            while suffix < old.len() - prefix
                && suffix < new.len() - prefix
                && old[old.len() - 1 - suffix].0 == new[new.len() - 1 - suffix]
            {
                suffix += 1;
            }
            suffix
        };

        let inherited = match prefix {
            0 => Marks::default(),
            prefix => old[prefix - 1].1,
        };

        let mut cells = old;
        let replaced_end = cells.len() - suffix;
        cells.splice(
            prefix..replaced_end,
            new[prefix..new.len() - suffix]
                .iter()
                .map(|char| (*char, inherited)),
        );
        self.set_cells(cells);
    }

    /// Toggle a mark over a character range. The range turns fully on unless
    /// every character in it already has the mark.
    pub fn toggle_mark(&mut self, range: Range<usize>, mark: Mark) {
        let mut cells = self.cells();
        let end = range.end.min(cells.len());
        let start = range.start.min(end);
        if start == end {
            return;
        }

        let enabled = !cells[start..end].iter().all(|(_, marks)| marks.has(mark));
        for (_, marks) in &mut cells[start..end] {
            *marks = marks.with(mark, enabled);
        }
        self.set_cells(cells);
    }

    /// Marks shared by every character in `range`, or the marks at `range.start`
    /// when the range is empty.
    pub fn common_marks(&self, range: Range<usize>) -> Marks {
        let cells = self.cells();
        let end = range.end.min(cells.len());
        let start = range.start.min(end);
        if start == end {
            return self.marks_at(start);
        }
        cells[start..end]
            .iter()
            .map(|(_, marks)| *marks)
            .reduce(Marks::intersect)
            .unwrap_or_default()
    }

    /// Marks that typing at `index` would inherit.
    pub fn marks_at(&self, index: usize) -> Marks {
        let cells = self.cells();
        if cells.is_empty() {
            return Marks::default();
        }
        let index = index.min(cells.len());
        let previous = index.saturating_sub(1);
        cells[previous].1
    }

    /// Insert text at a character offset. The inserted text inherits the marks of
    /// the character before it, the way typing does.
    pub fn insert_text(&mut self, index: usize, text: &str) {
        if text.is_empty() {
            return;
        }

        let mut plain = self.plain_text();
        let byte = byte_index(&plain, index);
        plain.insert_str(byte, text);
        self.replace_text(&plain);
    }

    /// Remove a character range.
    pub fn remove_range(&mut self, range: Range<usize>) {
        let plain = self.plain_text();
        let start = byte_index(&plain, range.start);
        let end = byte_index(&plain, range.end);
        if start >= end {
            return;
        }

        let mut rest = plain;
        rest.replace_range(start..end, "");
        self.replace_text(&rest);
    }

    /// Text between two character offsets.
    pub fn text_range(&self, range: Range<usize>) -> String {
        self.plain_text()
            .chars()
            .skip(range.start)
            .take(range.end.saturating_sub(range.start))
            .collect()
    }

    /// Split the runs at `index`, returning the runs that move to the new block.
    fn split_cells(&mut self, index: usize) -> Vec<(char, Marks)> {
        let mut cells = self.cells();
        let index = index.min(cells.len());
        let tail = cells.split_off(index);
        self.set_cells(cells);
        tail
    }

    /// Characters paired with their marks, the form all edits work on.
    fn cells(&self) -> Vec<(char, Marks)> {
        self.runs
            .iter()
            .flat_map(|run| run.text.chars().map(|char| (char, run.marks)))
            .collect()
    }

    /// Rebuild the runs from characters, merging neighbours that share marks so
    /// the run list never holds two adjacent runs with the same formatting.
    fn set_cells(&mut self, cells: Vec<(char, Marks)>) {
        let mut runs: Vec<Run> = Vec::new();
        for (char, marks) in cells {
            match runs.last_mut() {
                Some(run) if run.marks == marks => run.text.push(char),
                _ => {
                    let mut text = String::new();
                    text.push(char);
                    runs.push(Run::new(text, marks));
                }
            }
        }
        self.runs = runs;
    }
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
                let id = BlockId(next_id);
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
        self.blocks.iter().find(|block| block.id == id)
    }

    pub fn block_mut(&mut self, id: BlockId) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|block| block.id == id)
    }

    pub fn index_of(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|block| block.id == id)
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
        let id = BlockId(self.next_id);
        self.next_id += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn typing_inherits_the_marks_before_the_caret() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abc");
        block.toggle_mark(0..3, Mark::Bold);

        block.replace_text("abXc");

        assert_eq!(block.plain_text(), "abXc");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn typing_right_after_a_bold_run_stays_bold() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "bold plain");
        block.toggle_mark(0..4, Mark::Bold);

        block.replace_text("bold! plain");

        assert_eq!(block.plain_text(), "bold! plain");
        assert_eq!(block.runs()[0].text, "bold!");
        assert_eq!(block.runs()[0].marks, bold());
        assert_eq!(block.runs()[1].text, " plain");
        assert_eq!(block.runs()[1].marks, Marks::default());
    }

    #[test]
    fn deleting_across_a_run_boundary_keeps_the_remaining_marks() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "boldplain");
        block.toggle_mark(0..4, Mark::Bold);

        block.replace_text("bolplain");

        assert_eq!(block.plain_text(), "bolplain");
        assert_eq!(block.runs()[0].text, "bol");
        assert_eq!(block.runs()[0].marks, bold());
        assert_eq!(block.runs()[1].text, "plain");
    }

    #[test]
    fn toggling_a_mark_twice_restores_the_original_runs() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello world");
        let original = block.clone();

        block.toggle_mark(6..11, Mark::Italic);
        assert_ne!(block, original);

        block.toggle_mark(6..11, Mark::Italic);
        assert_eq!(block, original);
    }

    #[test]
    fn toggling_over_a_partly_formatted_range_turns_the_mark_on_everywhere() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abcdef");
        block.toggle_mark(0..2, Mark::Bold);

        block.toggle_mark(1..4, Mark::Bold);

        assert_eq!(block.runs().len(), 2);
        assert_eq!(block.runs()[0].text, "abcd");
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn common_marks_only_reports_marks_shared_by_the_whole_range() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abcdef");
        block.toggle_mark(0..3, Mark::Bold);

        assert_eq!(block.common_marks(0..3), bold());
        assert_eq!(block.common_marks(0..4), Marks::default());
        assert_eq!(block.common_marks(5..5), Marks::default());
        assert_eq!(block.common_marks(3..3), bold());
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
    fn runs_never_end_up_adjacent_with_the_same_marks() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abcdef");

        block.toggle_mark(0..3, Mark::Bold);
        block.toggle_mark(3..6, Mark::Bold);

        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].text, "abcdef");
    }

    #[test]
    fn replacing_the_whole_text_starts_unformatted() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello");
        block.toggle_mark(0..5, Mark::Code);

        block.replace_text("brand new");

        assert_eq!(block.plain_text(), "brand new");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, Marks::default());
    }

    #[test]
    fn deleting_everything_leaves_an_empty_block() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello");

        block.replace_text("");

        assert!(block.is_empty());
        assert_eq!(block.plain_text(), "");
        assert_eq!(block.len_chars(), 0);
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

    #[test]
    fn inserting_text_keeps_the_marks_around_it() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello");
        block.toggle_mark(0..5, Mark::Bold);

        block.insert_text(2, "XY");

        assert_eq!(block.plain_text(), "heXYllo");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn removing_a_range_keeps_the_text_outside_it() {
        let id = BlockId(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello world");

        block.remove_range(5..11);

        assert_eq!(block.plain_text(), "hello");
    }

    #[test]
    fn text_ranges_clamp_to_the_block() {
        let id = BlockId(0);
        let block = Block::with_text(id, BlockKind::Paragraph, "hello");

        assert_eq!(block.text_range(1..4), "ell");
        assert_eq!(block.text_range(2..99), "llo");
        assert_eq!(block.text_range(4..2), "");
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
}
