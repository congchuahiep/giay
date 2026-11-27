//! Document model for milestone 2.
//!
//! The model knows nothing about GPUI. It owns blocks, rich text, selection
//! positions and the structural edits (split, merge, delete across blocks).
//! The editor entity only turns input events into calls on this model.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

use unicode_segmentation::UnicodeSegmentation;

static NEXT_BLOCK_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u64);

impl BlockId {
    pub fn new() -> Self {
        BlockId(NEXT_BLOCK_ID.fetch_add(1, Ordering::Relaxed))
    }
}

/// Inline formatting for one run of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Marks {
    pub fn has(self, mark: Mark) -> bool {
        match mark {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Underline => self.underline,
        }
    }

    pub fn set(&mut self, mark: Mark, value: bool) {
        match mark {
            Mark::Bold => self.bold = value,
            Mark::Italic => self.italic = value,
            Mark::Underline => self.underline = value,
        }
    }

    pub fn toggle(&mut self, mark: Mark) {
        let value = !self.has(mark);
        self.set(mark, value);
    }
}

/// The three marks milestone 2 exposes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Underline,
}

/// A run-length formatting span. `len` is UTF-8 bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub len: usize,
    pub marks: Marks,
}

/// Plain text plus a run-length list of marks.
///
/// `runs` must cover `text` exactly: the lengths add up to `text.len()`, there
/// are no empty runs, and adjacent runs have different marks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RichText {
    pub text: String,
    pub runs: Vec<Run>,
}

impl RichText {
    pub fn plain(text: impl Into<String>) -> Self {
        let text = text.into();
        let runs = if text.is_empty() {
            Vec::new()
        } else {
            vec![Run {
                len: text.len(),
                marks: Marks::default(),
            }]
        };
        Self { text, runs }
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Iterate `(byte range, marks)` for every run.
    pub fn spans(&self) -> impl Iterator<Item = (Range<usize>, &Marks)> {
        let mut offset = 0;
        self.runs.iter().map(move |run| {
            let range = offset..offset + run.len;
            offset += run.len;
            (range, &run.marks)
        })
    }

    /// Append a string with the given marks, merging with the previous run when
    /// the marks are identical.
    pub fn push(&mut self, text: &str, marks: Marks) {
        if text.is_empty() {
            return;
        }
        self.text.push_str(text);
        match self.runs.last_mut() {
            Some(last) if last.marks == marks => last.len += text.len(),
            _ => self.runs.push(Run {
                len: text.len(),
                marks,
            }),
        }
    }

    /// Clamp a byte range to the text and move both ends onto UTF-8 boundaries.
    fn clamp(&self, range: Range<usize>) -> Range<usize> {
        let end = self.clamp_offset(range.end);
        let start = self.clamp_offset(range.start).min(end);
        start..end
    }

    /// Clamp one byte offset to a valid UTF-8 boundary.
    pub fn clamp_offset(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.text.len());
        while !self.text.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    pub fn slice(&self, range: Range<usize>) -> Self {
        let range = self.clamp(range);
        let mut out = Self::default();
        for (span, marks) in self.spans() {
            let start = span.start.max(range.start);
            let end = span.end.min(range.end);
            if start < end {
                out.push(&self.text[start..end], *marks);
            }
        }
        out
    }

    pub fn append(&mut self, other: &Self) {
        for (span, marks) in other.spans() {
            self.push(&other.text[span], *marks);
        }
    }

    pub fn replace(&mut self, range: Range<usize>, insert: &Self) {
        let range = self.clamp(range);
        let mut out = self.slice(0..range.start);
        out.append(insert);
        out.append(&self.slice(range.end..self.len()));
        *self = out;
    }

    #[allow(dead_code)]
    pub fn insert_plain(&mut self, offset: usize, text: &str, marks: Marks) {
        let mut insert = Self::default();
        insert.push(text, marks);
        self.replace(offset..offset, &insert);
    }

    /// Split the text at `offset`, leaving the head in `self` and returning the
    /// tail. This is what Enter uses to create the next block.
    pub fn split_off(&mut self, offset: usize) -> Self {
        let offset = self.clamp_offset(offset);
        let tail = self.slice(offset..self.len());
        *self = self.slice(0..offset);
        tail
    }

    /// Marks that typing at `offset` should inherit.
    ///
    /// At a boundary, the left side wins, matching how most editors behave:
    /// typing at the end of a bold word stays bold, and typing at the start of
    /// a normal word does not become bold.
    pub fn marks_at(&self, offset: usize) -> Marks {
        let mut last = Marks::default();
        for (span, marks) in self.spans() {
            if offset == span.start && offset > 0 {
                return last;
            }
            if span.start <= offset && offset < span.end {
                return *marks;
            }
            last = *marks;
        }
        last
    }

    /// Apply `f` to the marks of every run overlapping `range`.
    pub fn update_marks(&mut self, range: Range<usize>, mut f: impl FnMut(&mut Marks)) {
        let range = self.clamp(range);
        if range.is_empty() {
            return;
        }
        let old = std::mem::take(self);
        let mut out = Self::default();
        for (span, marks) in old.spans() {
            let inside_start = span.start.max(range.start).min(span.end);
            let inside_end = span.end.min(range.end).max(inside_start);
            out.push(&old.text[span.start..inside_start], *marks);
            let mut apply = *marks;
            f(&mut apply);
            out.push(&old.text[inside_start..inside_end], apply);
            out.push(&old.text[inside_end..span.end], *marks);
        }
        *self = out;
    }

    /// True when every run overlapping `range` satisfies `f`.
    pub fn all_marks(&self, range: Range<usize>, f: impl Fn(&Marks) -> bool) -> bool {
        let range = self.clamp(range);
        if range.is_empty() {
            return f(&self.marks_at(range.start));
        }
        self.spans()
            .filter(|(span, _)| span.start < range.end && span.end > range.start)
            .all(|(_, marks)| f(marks))
    }

    /// Toggle one mark across `range`: remove it if every run has it, add it
    /// otherwise.
    #[allow(dead_code)]
    pub fn toggle_mark(&mut self, range: Range<usize>, mark: Mark) {
        if range.is_empty() {
            return;
        }
        let all = self.all_marks(range.clone(), |marks| marks.has(mark));
        self.update_marks(range, |marks| marks.set(mark, !all));
    }
}

/// One block in the document. Milestone 2 supports paragraphs, headings and
/// the two list kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Paragraph,
    Heading { level: u8 },
    Bullet,
    Ordered,
}

impl BlockKind {
    pub fn is_list(self) -> bool {
        matches!(self, BlockKind::Bullet | BlockKind::Ordered)
    }

    pub fn is_heading(self) -> bool {
        matches!(self, BlockKind::Heading { .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: BlockId,
    pub kind: BlockKind,
    pub text: RichText,
}

impl Block {
    pub fn new(kind: BlockKind, text: RichText) -> Self {
        Self {
            id: BlockId::new(),
            kind,
            text,
        }
    }

    pub fn paragraph(text: impl Into<String>) -> Self {
        Self::new(BlockKind::Paragraph, RichText::plain(text))
    }

    pub fn heading(level: u8, text: impl Into<String>) -> Self {
        Self::new(
            BlockKind::Heading {
                level: level.clamp(1, 3),
            },
            RichText::plain(text),
        )
    }

    pub fn bullet(text: impl Into<String>) -> Self {
        Self::new(BlockKind::Bullet, RichText::plain(text))
    }

    pub fn ordered(text: impl Into<String>) -> Self {
        Self::new(BlockKind::Ordered, RichText::plain(text))
    }
}

/// A caret or selection endpoint. `offset` is a UTF-8 byte offset in the block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub block: BlockId,
    pub offset: usize,
}

impl Position {
    pub fn new(block: BlockId, offset: usize) -> Self {
        Self { block, offset }
    }
}

/// Two endpoints. `anchor` is where the selection started, `head` is where the
/// caret currently is, so the selection can be reversed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Position,
    pub head: Position,
}

impl Selection {
    pub fn caret(position: Position) -> Self {
        Self {
            anchor: position,
            head: position,
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.head
    }
}

/// The document is a flat list of blocks in milestone 2. Nesting and
/// virtualization are deliberately left for a later milestone.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub blocks: Vec<Block>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self {
            blocks: vec![Block::paragraph("")],
        }
    }

    pub fn index_of(&self, id: BlockId) -> Option<usize> {
        self.blocks.iter().position(|block| block.id == id)
    }

    pub fn block(&self, id: BlockId) -> Option<&Block> {
        self.blocks.iter().find(|block| block.id == id)
    }

    pub fn block_mut(&mut self, id: BlockId) -> Option<&mut Block> {
        self.blocks.iter_mut().find(|block| block.id == id)
    }

    pub fn first_position(&self) -> Position {
        let block = &self.blocks[0];
        Position::new(block.id, 0)
    }

    pub fn last_position(&self) -> Position {
        let block = self.blocks.last().expect("document has a block");
        Position::new(block.id, block.text.len())
    }

    /// Return `(start, end)` in document order, regardless of how the user
    /// dragged the selection.
    pub fn normalize_selection(&self, selection: &Selection) -> (Position, Position) {
        let start = self.index_of(selection.anchor.block).unwrap_or(0);
        let end = self
            .index_of(selection.head.block)
            .unwrap_or(self.blocks.len().saturating_sub(1));
        if start < end || (start == end && selection.anchor.offset <= selection.head.offset) {
            (selection.anchor, selection.head)
        } else {
            (selection.head, selection.anchor)
        }
    }

    /// The part of the selection that lies inside one block, if any.
    pub fn selection_range_in_block(
        &self,
        id: BlockId,
        selection: &Selection,
    ) -> Option<Range<usize>> {
        let (start, end) = self.normalize_selection(selection);
        let block_index = self.index_of(id)?;
        let start_index = self.index_of(start.block)?;
        let end_index = self.index_of(end.block)?;
        if block_index < start_index || block_index > end_index {
            return None;
        }

        let block = self.block(id)?;
        let len = block.text.len();
        let from = if block_index == start_index {
            block.text.clamp_offset(start.offset)
        } else {
            0
        };
        let to = if block_index == end_index {
            block.text.clamp_offset(end.offset)
        } else {
            len
        };
        Some(from..to.max(from))
    }

    /// Text covered by a selection. Blocks are joined with `\n`, which is also
    /// what copy would put on the clipboard.
    pub fn selected_text(&self, selection: &Selection) -> String {
        let (start, end) = self.normalize_selection(selection);
        let start_index = self.index_of(start.block).unwrap_or(0);
        let end_index = self
            .index_of(end.block)
            .unwrap_or(self.blocks.len().saturating_sub(1));
        let mut out = String::new();

        for index in start_index..=end_index {
            if index > start_index {
                out.push('\n');
            }
            let block = &self.blocks[index];
            let from = if index == start_index {
                block.text.clamp_offset(start.offset)
            } else {
                0
            };
            let to = if index == end_index {
                block.text.clamp_offset(end.offset)
            } else {
                block.text.len()
            };
            if from < to {
                out.push_str(&block.text.text[from..to]);
            }
        }

        out
    }

    /// Split `id` at `offset`; the new block is inserted right after it.
    pub fn split_block(
        &mut self,
        id: BlockId,
        offset: usize,
        new_kind: BlockKind,
    ) -> Option<BlockId> {
        let index = self.index_of(id)?;
        let offset = self.blocks[index].text.clamp_offset(offset);
        let tail = self.blocks[index].text.split_off(offset);
        let new_id = BlockId::new();
        self.blocks.insert(
            index + 1,
            Block {
                id: new_id,
                kind: new_kind,
                text: tail,
            },
        );
        Some(new_id)
    }

    /// Append `id` to the block before it and remove `id`.
    pub fn merge_with_previous(&mut self, id: BlockId) -> Option<Position> {
        let index = self.index_of(id)?;
        if index == 0 {
            return None;
        }
        let current = self.blocks.remove(index);
        let previous = &mut self.blocks[index - 1];
        let offset = previous.text.len();
        previous.text.append(&current.text);
        Some(Position::new(previous.id, offset))
    }

    /// Append the next block to `id` and remove the next block.
    pub fn merge_next(&mut self, id: BlockId) -> Option<Position> {
        let index = self.index_of(id)?;
        if index + 1 >= self.blocks.len() {
            return None;
        }
        let next = self.blocks.remove(index + 1);
        let block = &mut self.blocks[index];
        let offset = block.text.len();
        block.text.append(&next.text);
        Some(Position::new(block.id, offset))
    }

    /// Delete the selected range. Returns the caret position after deletion.
    pub fn delete_selection(&mut self, selection: &Selection) -> Position {
        let (start, end) = self.normalize_selection(selection);
        let start_index = self.index_of(start.block).unwrap_or(0);
        let end_index = self
            .index_of(end.block)
            .unwrap_or(self.blocks.len().saturating_sub(1));

        if start_index == end_index {
            let block = &mut self.blocks[start_index];
            let from = block.text.clamp_offset(start.offset);
            let to = block.text.clamp_offset(end.offset).max(from);
            block.text.replace(from..to, &RichText::default());
            return Position::new(block.id, from);
        }

        let start_id = self.blocks[start_index].id;
        let from = self.blocks[start_index].text.clamp_offset(start.offset);
        let to = self.blocks[end_index].text.clamp_offset(end.offset);

        let prefix = self.blocks[start_index].text.slice(0..from);
        let suffix = self.blocks[end_index]
            .text
            .slice(to..self.blocks[end_index].text.len());
        let mut merged = prefix;
        merged.append(&suffix);
        self.blocks[start_index].text = merged;
        self.blocks.drain(start_index + 1..=end_index);

        Position::new(start_id, from)
    }

    pub fn set_kind(&mut self, id: BlockId, kind: BlockKind) {
        if let Some(block) = self.block_mut(id) {
            block.kind = kind;
        }
    }

    /// Toggle a mark over every block the selection touches.
    pub fn toggle_mark_in_selection(&mut self, selection: &Selection, mark: Mark) {
        let (start, end) = self.normalize_selection(selection);
        let start_index = self.index_of(start.block).unwrap_or(0);
        let end_index = self
            .index_of(end.block)
            .unwrap_or(self.blocks.len().saturating_sub(1));

        let ranges: Vec<(usize, Range<usize>)> = (start_index..=end_index)
            .filter_map(|index| {
                let block = &self.blocks[index];
                let from = if index == start_index {
                    block.text.clamp_offset(start.offset)
                } else {
                    0
                };
                let to = if index == end_index {
                    block.text.clamp_offset(end.offset)
                } else {
                    block.text.len()
                };
                (from < to).then_some((index, from..to))
            })
            .collect();

        if ranges.is_empty() {
            return;
        }

        let all = ranges.iter().all(|(index, range)| {
            self.blocks[*index]
                .text
                .all_marks(range.clone(), |m| m.has(mark))
        });
        for (index, range) in ranges {
            self.blocks[index]
                .text
                .update_marks(range, |marks| marks.set(mark, !all));
        }
    }

    /// Turn any text block into a heading/list when the user types a
    /// Markdown-like prefix followed by a space. Returns true when the block
    /// changed.
    pub fn apply_input_rule(&mut self, id: BlockId, caret: usize) -> bool {
        let Some(block) = self.block_mut(id) else {
            return false;
        };

        let (prefix, kind) = if block.text.text.starts_with("### ") {
            ("### ", BlockKind::Heading { level: 3 })
        } else if block.text.text.starts_with("## ") {
            ("## ", BlockKind::Heading { level: 2 })
        } else if block.text.text.starts_with("# ") {
            ("# ", BlockKind::Heading { level: 1 })
        } else if block.text.text.starts_with("- ") || block.text.text.starts_with("* ") {
            ("- ", BlockKind::Bullet)
        } else if block.text.text.starts_with("1. ") {
            ("1. ", BlockKind::Ordered)
        } else {
            return false;
        };

        if caret != prefix.len() {
            return false;
        }

        block.text.replace(0..prefix.len(), &RichText::default());
        block.kind = kind;
        true
    }
}

pub fn prev_grapheme(text: &str, offset: usize) -> usize {
    text[..offset]
        .grapheme_indices(true)
        .next_back()
        .map(|(index, _)| index)
        .unwrap_or(0)
}

pub fn next_grapheme(text: &str, offset: usize) -> usize {
    text[offset..]
        .graphemes(true)
        .next()
        .map(|grapheme| offset + grapheme.len())
        .unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_has_one_run() {
        let text = RichText::plain("hello");
        assert_eq!(text.runs.len(), 1);
        assert_eq!(text.runs[0].len, 5);
    }

    #[test]
    fn insert_merges_same_marks() {
        let mut text = RichText::plain("hello");
        text.insert_plain(5, " world", Marks::default());
        assert_eq!(text.text, "hello world");
        assert_eq!(text.runs.len(), 1);
    }

    #[test]
    fn update_marks_splits_a_run() {
        let mut text = RichText::plain("hello");
        text.update_marks(1..4, |marks| marks.bold = true);
        assert_eq!(text.text, "hello");
        assert_eq!(text.runs.len(), 3);
        assert_eq!(text.marks_at(0), Marks::default());
        assert_eq!(
            text.marks_at(2),
            Marks {
                bold: true,
                ..Default::default()
            }
        );
        // The end of a run belongs to the left side, so typing at the end of
        // the bold range stays bold. The next byte starts the normal run.
        assert_eq!(
            text.marks_at(4),
            Marks {
                bold: true,
                ..Default::default()
            }
        );
        assert_eq!(text.marks_at(5), Marks::default());
    }

    #[test]
    fn marks_at_prefers_the_left_side_at_a_boundary() {
        let mut text = RichText::plain("hello");
        text.update_marks(0..2, |marks| marks.bold = true);
        assert_eq!(
            text.marks_at(2),
            Marks {
                bold: true,
                ..Default::default()
            }
        );
    }

    #[test]
    fn replace_across_runs_keeps_formatting() {
        let mut text = RichText::plain("abc");
        text.update_marks(1..2, |marks| marks.italic = true);
        text.replace(1..2, &RichText::plain("XY"));
        assert_eq!(text.text, "aXYc");
        assert_eq!(text.marks_at(1), Marks::default());
        assert_eq!(text.marks_at(3), Marks::default());
    }

    #[test]
    fn toggle_mark_removes_when_everything_is_marked() {
        let mut text = RichText::plain("hello");
        text.update_marks(0..5, |marks| marks.bold = true);
        text.toggle_mark(0..5, Mark::Bold);
        assert_eq!(text.marks_at(2), Marks::default());
    }

    #[test]
    fn toggle_mark_adds_when_part_is_unmarked() {
        let mut text = RichText::plain("hello");
        text.update_marks(0..2, |marks| marks.bold = true);
        text.toggle_mark(0..5, Mark::Bold);
        assert_eq!(
            text.marks_at(2),
            Marks {
                bold: true,
                ..Default::default()
            }
        );
    }

    #[test]
    fn grapheme_navigation_handles_vietnamese() {
        let text = "Tiếng Việt";
        assert_eq!(next_grapheme(text, 0), "T".len());
        assert_eq!(next_grapheme(text, "Tiế".len()), "Tiến".len());
        assert_eq!(prev_grapheme(text, "Tiếng".len()), "Tiếng".len() - 1);
    }

    #[test]
    fn split_off_keeps_the_two_halves() {
        let mut text = RichText::plain("hello");
        let tail = text.split_off(2);
        assert_eq!(text.text, "he");
        assert_eq!(tail.text, "llo");
    }

    #[test]
    fn document_starts_with_one_paragraph() {
        let doc = Document::new();
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks[0].kind, BlockKind::Paragraph);
    }

    #[test]
    fn split_block_inserts_after_the_current_block() {
        let mut doc = Document::new();
        let first = doc.blocks[0].id;
        doc.blocks[0].text = RichText::plain("hello");
        let new_id = doc.split_block(first, 2, BlockKind::Paragraph).unwrap();
        assert_eq!(doc.blocks.len(), 2);
        assert_eq!(doc.blocks[0].text.text, "he");
        assert_eq!(doc.blocks[1].id, new_id);
        assert_eq!(doc.blocks[1].text.text, "llo");
    }

    #[test]
    fn merge_with_previous_appends_and_removes() {
        let mut doc = Document::new();
        let first = doc.blocks[0].id;
        doc.blocks[0].text = RichText::plain("hello");
        let second = doc.split_block(first, 5, BlockKind::Paragraph).unwrap();
        doc.blocks[1].text = RichText::plain(" world");
        let position = doc.merge_with_previous(second).unwrap();
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks[0].text.text, "hello world");
        assert_eq!(position.offset, 5);
    }

    #[test]
    fn delete_selection_across_blocks_merges_the_ends() {
        let mut doc = Document::new();
        let first = doc.blocks[0].id;
        doc.blocks[0].text = RichText::plain("hello");
        let second = doc.split_block(first, 5, BlockKind::Paragraph).unwrap();
        doc.blocks[1].text = RichText::plain(" world");
        let third = doc.split_block(second, 3, BlockKind::Paragraph).unwrap();
        doc.blocks[2].text = RichText::plain("again");

        let selection = Selection {
            anchor: Position::new(first, 2),
            head: Position::new(third, 3),
        };
        let caret = doc.delete_selection(&selection);
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks[0].text.text, "hein");
        assert_eq!(caret.offset, 2);
    }

    #[test]
    fn selection_range_is_clipped_per_block() {
        let mut doc = Document::new();
        let first = doc.blocks[0].id;
        doc.blocks[0].text = RichText::plain("hello");
        let second = doc.split_block(first, 5, BlockKind::Paragraph).unwrap();
        doc.blocks[1].text = RichText::plain(" world");
        let selection = Selection {
            anchor: Position::new(first, 2),
            head: Position::new(second, 3),
        };
        assert_eq!(doc.selection_range_in_block(first, &selection), Some(2..5));
        assert_eq!(doc.selection_range_in_block(second, &selection), Some(0..3));
        assert_eq!(doc.selected_text(&selection), "llo\n wo");
    }

    #[test]
    fn input_rules_turn_a_paragraph_into_a_heading_or_list() {
        let mut doc = Document::new();
        let id = doc.blocks[0].id;
        doc.blocks[0].text = RichText::plain("# ");
        assert!(doc.apply_input_rule(id, 2));
        assert_eq!(doc.blocks[0].kind, BlockKind::Heading { level: 1 });
        assert_eq!(doc.blocks[0].text.text, "");

        let mut doc = Document::new();
        let id = doc.blocks[0].id;
        doc.blocks[0].text = RichText::plain("1. ");
        assert!(doc.apply_input_rule(id, 3));
        assert_eq!(doc.blocks[0].kind, BlockKind::Ordered);
    }

    #[test]
    fn input_rule_can_change_an_existing_list_block() {
        let mut doc = Document::new();
        let id = doc.blocks[0].id;
        doc.blocks[0].kind = BlockKind::Bullet;
        doc.blocks[0].text = RichText::plain("## ");
        assert!(doc.apply_input_rule(id, 3));
        assert_eq!(doc.blocks[0].kind, BlockKind::Heading { level: 2 });
    }

    #[test]
    fn toggling_a_mark_across_blocks_uses_one_target_state() {
        let mut doc = Document::new();
        let first = doc.blocks[0].id;
        doc.blocks[0].text = RichText::plain("hello");
        let second = doc.split_block(first, 5, BlockKind::Paragraph).unwrap();
        doc.blocks[1].text = RichText::plain(" world");
        doc.blocks[0]
            .text
            .update_marks(0..5, |marks| marks.bold = true);

        let selection = Selection {
            anchor: Position::new(first, 0),
            head: Position::new(second, 6),
        };
        doc.toggle_mark_in_selection(&selection, Mark::Bold);
        assert!(doc.blocks[0].text.all_marks(0..5, |marks| marks.bold));
        assert!(doc.blocks[1].text.all_marks(0..6, |marks| marks.bold));
    }
}
