//! One paragraph, heading or list item, and the runs it is made of.

use std::ops::Range;

use super::{Mark, Marks};

/// Identifies a block for the lifetime of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(u64);

impl BlockId {
    pub(crate) fn new(index: u64) -> Self {
        Self(index)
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
    pub(crate) fn on_split(self) -> Self {
        match self {
            BlockKind::Heading(_) => BlockKind::Paragraph,
            kind => kind,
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
    pub(crate) fn split_cells(&mut self, index: usize) -> Vec<(char, Marks)> {
        let mut cells = self.cells();
        let index = index.min(cells.len());
        let tail = cells.split_off(index);
        self.set_cells(cells);
        tail
    }

    /// Characters paired with their marks, the form all edits work on.
    pub(crate) fn cells(&self) -> Vec<(char, Marks)> {
        self.runs
            .iter()
            .flat_map(|run| run.text.chars().map(|char| (char, run.marks)))
            .collect()
    }

    /// Rebuild the runs from characters, merging neighbours that share marks so
    /// the run list never holds two adjacent runs with the same formatting.
    pub(crate) fn set_cells(&mut self, cells: Vec<(char, Marks)>) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Marks {
        Marks::default().with(Mark::Bold, true)
    }

    #[test]
    fn typing_inherits_the_marks_before_the_caret() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abc");
        block.toggle_mark(0..3, Mark::Bold);

        block.replace_text("abXc");

        assert_eq!(block.plain_text(), "abXc");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn typing_right_after_a_bold_run_stays_bold() {
        let id = BlockId::new(0);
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
        let id = BlockId::new(0);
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
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello world");
        let original = block.clone();

        block.toggle_mark(6..11, Mark::Italic);
        assert_ne!(block, original);

        block.toggle_mark(6..11, Mark::Italic);
        assert_eq!(block, original);
    }

    #[test]
    fn toggling_over_a_partly_formatted_range_turns_the_mark_on_everywhere() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abcdef");
        block.toggle_mark(0..2, Mark::Bold);

        block.toggle_mark(1..4, Mark::Bold);

        assert_eq!(block.runs().len(), 2);
        assert_eq!(block.runs()[0].text, "abcd");
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn common_marks_only_reports_marks_shared_by_the_whole_range() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abcdef");
        block.toggle_mark(0..3, Mark::Bold);

        assert_eq!(block.common_marks(0..3), bold());
        assert_eq!(block.common_marks(0..4), Marks::default());
        assert_eq!(block.common_marks(5..5), Marks::default());
        assert_eq!(block.common_marks(3..3), bold());
    }

    #[test]
    fn runs_never_end_up_adjacent_with_the_same_marks() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "abcdef");

        block.toggle_mark(0..3, Mark::Bold);
        block.toggle_mark(3..6, Mark::Bold);

        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].text, "abcdef");
    }

    #[test]
    fn replacing_the_whole_text_starts_unformatted() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello");
        block.toggle_mark(0..5, Mark::Code);

        block.replace_text("brand new");

        assert_eq!(block.plain_text(), "brand new");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, Marks::default());
    }

    #[test]
    fn deleting_everything_leaves_an_empty_block() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello");

        block.replace_text("");

        assert!(block.is_empty());
        assert_eq!(block.plain_text(), "");
        assert_eq!(block.len_chars(), 0);
    }

    #[test]
    fn inserting_text_keeps_the_marks_around_it() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello");
        block.toggle_mark(0..5, Mark::Bold);

        block.insert_text(2, "XY");

        assert_eq!(block.plain_text(), "heXYllo");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn removing_a_range_keeps_the_text_outside_it() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockKind::Paragraph, "hello world");

        block.remove_range(5..11);

        assert_eq!(block.plain_text(), "hello");
    }

    #[test]
    fn text_ranges_clamp_to_the_block() {
        let id = BlockId::new(0);
        let block = Block::with_text(id, BlockKind::Paragraph, "hello");

        assert_eq!(block.text_range(1..4), "ell");
        assert_eq!(block.text_range(2..99), "llo");
        assert_eq!(block.text_range(4..2), "");
    }
}
