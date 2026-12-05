//! One paragraph, heading or list item, and the runs it is made of.
//!
//! Every public method here takes and returns grapheme offsets. Characters show
//! up only in the `char_*` helpers, because a mark belongs to a code point, and
//! bytes only where a `String` is cut; `model::text` owns the conversions.

use std::collections::BTreeMap;
use std::ops::Range;

use super::text::{GraphemeOffset, grapheme_to_byte, grapheme_to_char, len_graphemes};
use super::{Mark, Marks};

/// Identifies a block for the lifetime of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(u64);

impl BlockId {
    pub fn new(index: u64) -> Self {
        Self(index)
    }
}

/// The kind of a block, kept as a name so that a kind can be added without
/// changing the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockType(&'static str);

impl BlockType {
    pub fn new(name: &'static str) -> Self {
        Self(name)
    }
}

impl BlockType {
    /// A heading: text at the size [`HEADING_LEVEL`] picks, in bold.
    pub fn heading() -> Self {
        Self("heading")
    }

    /// A list item: text with a marker, numbered when [`LIST_ORDERED`] is on.
    pub fn list() -> Self {
        Self("list")
    }

    /// The name a document stores the kind as.
    pub fn name(self) -> &'static str {
        self.0
    }

    /// A paragraph: text with no marker and no attributes of its own.
    pub fn paragraph() -> Self {
        Self("paragraph")
    }
}

/// The attribute key a heading stores its level as a number in.
pub const HEADING_LEVEL: &str = "level";

/// The attribute key a list item stores whether it is ordered as a flag in.
pub const LIST_ORDERED: &str = "ordered";

/// One attribute value, in a shape a saved document holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttrValue {
    Flag(bool),
    Number(i64),
    Text(String),
}

/// The attributes of one block, keyed by the name its kind gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockAttrs(BTreeMap<String, AttrValue>);

impl BlockAttrs {
    pub fn with_flag(self, key: impl Into<String>, value: bool) -> Self {
        self.with(key, AttrValue::Flag(value))
    }

    pub fn with_number(self, key: impl Into<String>, value: i64) -> Self {
        self.with(key, AttrValue::Number(value))
    }

    pub fn with_text(self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.with(key, AttrValue::Text(value.into()))
    }
}

impl BlockAttrs {
    /// The flag under `key`, or `None` when the key is absent or holds another shape.
    pub fn flag(&self, key: &str) -> Option<bool> {
        match self.0.get(key) {
            Some(AttrValue::Flag(value)) => Some(*value),
            _ => None,
        }
    }

    /// The number under `key`, or `None` when the key is absent or holds another shape.
    pub fn number(&self, key: &str) -> Option<i64> {
        match self.0.get(key) {
            Some(AttrValue::Number(value)) => Some(*value),
            _ => None,
        }
    }

    /// The text under `key`, or `None` when the key is absent or holds another shape.
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.0.get(key) {
            Some(AttrValue::Text(value)) => Some(value.as_str()),
            _ => None,
        }
    }
}

impl BlockAttrs {
    fn with(mut self, key: impl Into<String>, value: AttrValue) -> Self {
        self.0.insert(key.into(), value);
        self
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

/// One paragraph, heading or list item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    id: BlockId,
    kind: BlockType,
    attrs: BlockAttrs,
    runs: Vec<Run>,
}

impl Block {
    pub fn new(id: BlockId, kind: BlockType) -> Self {
        Self {
            id,
            kind,
            attrs: BlockAttrs::default(),
            runs: Vec::new(),
        }
    }

    pub fn with_text(id: BlockId, kind: BlockType, text: &str) -> Self {
        let mut block = Self::new(id, kind);
        block.replace_text(text);
        block
    }
}

impl Block {
    /// The attributes this block carries, as its kind names them.
    pub fn attrs(&self) -> &BlockAttrs {
        &self.attrs
    }
    /// The text as characters paired with their marks, the form the edits inside
    /// this file work on.
    ///
    /// Marks attach to a code point, not to a grapheme, so the list is
    /// character-based; the offsets callers pass in are converted on the way.
    pub fn char_cells(&self) -> Vec<(char, Marks)> {
        self.runs
            .iter()
            .flat_map(|run| run.text.chars().map(|char| (char, run.marks)))
            .collect()
    }

    /// Marks shared by every character in the grapheme `range`, or the marks at
    /// the start of an empty range.
    pub fn common_marks(&self, range: Range<GraphemeOffset>) -> Marks {
        let range = self.char_range(range);
        let cells = self.char_cells();
        let end = range.end.min(cells.len());
        let start = range.start.min(end);
        if start == end {
            return self.marks_at_char(start);
        }
        cells[start..end]
            .iter()
            .map(|(_, marks)| *marks)
            .reduce(Marks::intersect)
            .unwrap_or_default()
    }

    pub fn id(&self) -> BlockId {
        self.id
    }

    /// Insert text at a grapheme offset, returning the offset just past it.
    ///
    /// The offset comes back from here because the block is the only place that
    /// knows where the text landed: a combining mark typed after a letter joins
    /// that letter's grapheme, so the text grows by one character but the caret
    /// must not move by one grapheme.
    pub fn insert_text(&mut self, index: GraphemeOffset, text: &str) -> GraphemeOffset {
        let mut plain = self.plain_text();
        let byte = grapheme_to_byte(&plain, index);
        plain.insert_str(byte, text);
        self.replace_text(&plain);

        GraphemeOffset::new(len_graphemes(&plain[..byte + text.len()]))
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    pub fn kind(&self) -> BlockType {
        self.kind
    }

    /// The offset just past the last grapheme, which is also the block length.
    ///
    /// Graphemes are counted over the concatenated text rather than per run: a
    /// combining accent in its own run still belongs to the letter before it.
    pub fn len_graphemes(&self) -> GraphemeOffset {
        GraphemeOffset::new(len_graphemes(&self.plain_text()))
    }

    /// The text handed to the text editor, and the text the view renders.
    pub fn plain_text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }

    /// Remove a grapheme range.
    pub fn remove_range(&mut self, range: Range<GraphemeOffset>) {
        let plain = self.plain_text();
        let start = grapheme_to_byte(&plain, range.start);
        let end = grapheme_to_byte(&plain, range.end);
        if start >= end {
            return;
        }

        let mut rest = plain;
        rest.replace_range(start..end, "");
        self.replace_text(&rest);
    }

    /// Reconcile the runs with the text the text editor now holds.
    ///
    /// The text editor is a plain-text surface, so it reports edits as a new
    /// string rather than as run operations. Diffing against the previous text
    /// tells us exactly which characters changed, and the replacement inherits
    /// the marks of the character before it, like a word processor does.
    pub fn replace_text(&mut self, text: &str) {
        let old = self.char_cells();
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
        self.set_char_cells(cells);
    }

    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// Replace the attributes the block carries.
    pub fn set_attrs(&mut self, attrs: BlockAttrs) {
        self.attrs = attrs;
    }

    /// Rebuild the runs from characters, merging neighbours that share marks so
    /// the run list never holds two adjacent runs with the same formatting.
    pub fn set_char_cells(&mut self, cells: Vec<(char, Marks)>) {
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

    pub fn set_kind(&mut self, kind: BlockType) {
        self.kind = kind;
    }

    /// Split the runs at a grapheme offset, returning the characters that move
    /// to the new block.
    pub fn split_at_grapheme(&mut self, index: GraphemeOffset) -> Vec<(char, Marks)> {
        let mut cells = self.char_cells();
        let index = grapheme_to_char(&self.plain_text(), index).min(cells.len());
        let tail = cells.split_off(index);
        self.set_char_cells(cells);
        tail
    }

    /// Text between two grapheme offsets.
    pub fn text_range(&self, range: Range<GraphemeOffset>) -> String {
        let plain = self.plain_text();
        let start = grapheme_to_byte(&plain, range.start);
        let end = grapheme_to_byte(&plain, range.end);
        plain[start.min(end)..end].to_string()
    }

    /// Toggle a mark over a grapheme range. The range turns fully on unless
    /// every character in it already has the mark.
    pub fn toggle_mark(&mut self, range: Range<GraphemeOffset>, mark: Mark) {
        let range = self.char_range(range);
        let mut cells = self.char_cells();
        let end = range.end.min(cells.len());
        let start = range.start.min(end);
        if start == end {
            return;
        }

        let enabled = !cells[start..end].iter().all(|(_, marks)| marks.has(mark));
        for (_, marks) in &mut cells[start..end] {
            *marks = marks.with(mark, enabled);
        }
        self.set_char_cells(cells);
    }
}

impl Block {
    /// The characters covered by a grapheme range.
    fn char_range(&self, range: Range<GraphemeOffset>) -> Range<usize> {
        let text = self.plain_text();
        let start = grapheme_to_char(&text, range.start);
        let end = grapheme_to_char(&text, range.end).max(start);
        start..end
    }

    /// Marks a caret landing at character offset `index` would inherit.
    fn marks_at_char(&self, index: usize) -> Marks {
        let cells = self.char_cells();
        if cells.is_empty() {
            return Marks::default();
        }
        let index = index.min(cells.len());
        let previous = index.saturating_sub(1);
        cells[previous].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Marks {
        Marks::default().with(Mark::Bold, true)
    }

    fn at(index: usize) -> GraphemeOffset {
        GraphemeOffset::new(index)
    }

    #[test]
    fn typing_inherits_the_marks_before_the_caret() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "abc");
        block.toggle_mark(at(0)..at(3), Mark::Bold);

        block.replace_text("abXc");

        assert_eq!(block.plain_text(), "abXc");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn typing_right_after_a_bold_run_stays_bold() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "bold plain");
        block.toggle_mark(at(0)..at(4), Mark::Bold);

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
        let mut block = Block::with_text(id, BlockType::paragraph(), "boldplain");
        block.toggle_mark(at(0)..at(4), Mark::Bold);

        block.replace_text("bolplain");

        assert_eq!(block.plain_text(), "bolplain");
        assert_eq!(block.runs()[0].text, "bol");
        assert_eq!(block.runs()[0].marks, bold());
        assert_eq!(block.runs()[1].text, "plain");
    }

    #[test]
    fn toggling_a_mark_twice_restores_the_original_runs() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "hello world");
        let original = block.clone();

        block.toggle_mark(at(6)..at(11), Mark::Italic);
        assert_ne!(block, original);

        block.toggle_mark(at(6)..at(11), Mark::Italic);
        assert_eq!(block, original);
    }

    #[test]
    fn toggling_over_a_partly_formatted_range_turns_the_mark_on_everywhere() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "abcdef");
        block.toggle_mark(at(0)..at(2), Mark::Bold);

        block.toggle_mark(at(1)..at(4), Mark::Bold);

        assert_eq!(block.runs().len(), 2);
        assert_eq!(block.runs()[0].text, "abcd");
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn common_marks_only_reports_marks_shared_by_the_whole_range() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "abcdef");
        block.toggle_mark(at(0)..at(3), Mark::Bold);

        assert_eq!(block.common_marks(at(0)..at(3)), bold());
        assert_eq!(block.common_marks(at(0)..at(4)), Marks::default());
        assert_eq!(block.common_marks(at(5)..at(5)), Marks::default());
        assert_eq!(block.common_marks(at(3)..at(3)), bold());
    }

    #[test]
    fn runs_never_end_up_adjacent_with_the_same_marks() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "abcdef");

        block.toggle_mark(at(0)..at(3), Mark::Bold);
        block.toggle_mark(at(3)..at(6), Mark::Bold);

        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].text, "abcdef");
    }

    #[test]
    fn replacing_the_whole_text_starts_unformatted() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "hello");
        block.toggle_mark(at(0)..at(5), Mark::Code);

        block.replace_text("brand new");

        assert_eq!(block.plain_text(), "brand new");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, Marks::default());
    }

    #[test]
    fn deleting_everything_leaves_an_empty_block() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "hello");

        block.replace_text("");

        assert!(block.is_empty());
        assert_eq!(block.plain_text(), "");
        assert_eq!(block.len_graphemes().get(), 0);
    }

    #[test]
    fn inserting_text_keeps_the_marks_around_it() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "hello");
        block.toggle_mark(at(0)..at(5), Mark::Bold);

        block.insert_text(at(2), "XY");

        assert_eq!(block.plain_text(), "heXYllo");
        assert_eq!(block.runs().len(), 1);
        assert_eq!(block.runs()[0].marks, bold());
    }

    #[test]
    fn removing_a_range_keeps_the_text_outside_it() {
        let id = BlockId::new(0);
        let mut block = Block::with_text(id, BlockType::paragraph(), "hello world");

        block.remove_range(at(5)..at(11));

        assert_eq!(block.plain_text(), "hello");
    }

    #[test]
    fn text_ranges_clamp_to_the_block() {
        let id = BlockId::new(0);
        let block = Block::with_text(id, BlockType::paragraph(), "hello");

        assert_eq!(block.text_range(at(1)..at(4)), "ell");
        assert_eq!(block.text_range(at(2)..at(99)), "llo");
        assert_eq!(block.text_range(at(4)..at(2)), "");
    }

    #[test]
    fn offsets_count_graphemes_not_code_points() {
        let family = "👨‍👩‍👧‍👦";
        let mut block = Block::with_text(BlockId::new(0), BlockType::paragraph(), "ab");

        let caret = block.insert_text(at(1), family);

        assert_eq!(caret, at(2));
        assert_eq!(block.len_graphemes().get(), 3);
        assert_eq!(block.text_range(at(1)..at(2)), family);
    }

    #[test]
    fn a_toggled_mark_covers_the_whole_grapheme() {
        let mut block = Block::with_text(BlockId::new(0), BlockType::paragraph(), "e\u{0302}x");

        block.toggle_mark(at(0)..at(1), Mark::Bold);

        assert_eq!(block.char_cells()[0].1, bold());
        assert_eq!(block.char_cells()[1].1, bold());
        assert!(!block.char_cells()[2].1.has(Mark::Bold));
    }

    #[test]
    fn removing_a_grapheme_takes_its_combining_marks_with_it() {
        let mut block = Block::with_text(BlockId::new(0), BlockType::paragraph(), "ae\u{0302}b");

        block.remove_range(at(1)..at(2));

        assert_eq!(block.plain_text(), "ab");
    }

    #[test]
    fn a_combining_mark_typed_after_a_letter_joins_its_grapheme() {
        let mut block = Block::with_text(BlockId::new(0), BlockType::paragraph(), "e");

        let caret = block.insert_text(at(1), "\u{0301}");

        assert_eq!(caret, at(1));
        assert_eq!(block.len_graphemes().get(), 1);
    }
}
