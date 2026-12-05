//! Offsets, and the unit each one counts.
//!
//! Three units meet in this editor, and confusing them is how editors lose
//! carets:
//!
//! - a **byte** indexes the UTF-8 encoding Rust strings are stored in;
//! - a **char** is a Unicode scalar value, what `str::chars` yields;
//! - a **grapheme** is what a reader sees as one character: a letter plus its
//!   combining accents, an emoji built from several code points, a flag.
//!
//! Every offset above [`Block`](super::Block) is a grapheme offset, because a
//! caret only stops between visible characters. Bytes appear only inside the
//! string operations themselves, and chars only where marks are attached, since
//! a mark belongs to a code point rather than to a whole grapheme. Freya
//! measures text in **UTF-16 code units**, so the view converts at the boundary
//! and nothing else does.

use std::ops::{Add, Sub};

use unicode_segmentation::UnicodeSegmentation;

/// An offset in graphemes, the unit every caret, selection and public block
/// offset counts in.
///
/// The point of the newtype is that the compiler, not the reader, answers "which
/// unit is this": a number that came from a byte index, a character index or a
/// UTF-16 offset cannot be passed where a grapheme offset is expected. Lengths
/// are offsets too, since the length of a block is the offset just past its last
/// grapheme, so [`Self::ZERO`] and a block's own length are always valid points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphemeOffset(usize);

impl GraphemeOffset {
    pub const fn new(index: usize) -> Self {
        Self(index)
    }
}

impl GraphemeOffset {
    /// Past the last grapheme of any text, for ranges that run to the end.
    pub const END: Self = Self(usize::MAX);

    /// The start of any text.
    pub const ZERO: Self = Self(0);

    pub const fn get(self) -> usize {
        self.0
    }

    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }
}

impl Add<usize> for GraphemeOffset {
    type Output = Self;

    fn add(self, rhs: usize) -> Self {
        Self(self.0 + rhs)
    }
}

impl Sub<usize> for GraphemeOffset {
    type Output = Self;

    fn sub(self, rhs: usize) -> Self {
        Self(self.0 - rhs)
    }
}

impl From<usize> for GraphemeOffset {
    fn from(v: usize) -> Self {
        Self(v)
    }
}

impl From<GraphemeOffset> for usize {
    fn from(v: GraphemeOffset) -> Self {
        v.0
    }
}

/// Number of graphemes in `text`.
pub fn len_graphemes(text: &str) -> usize {
    text.graphemes(true).count()
}

/// Byte offset where the grapheme at `offset` starts, or the end of the string
/// when the offset is past the last grapheme.
pub fn grapheme_to_byte(text: &str, offset: GraphemeOffset) -> usize {
    text.grapheme_indices(true)
        .nth(offset.get())
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

/// Character offset where the grapheme at `offset` starts, or the number of
/// characters in the string when the offset is past the last grapheme.
pub fn grapheme_to_char(text: &str, offset: GraphemeOffset) -> usize {
    text.graphemes(true)
        .take(offset.get())
        .map(|grapheme| grapheme.chars().count())
        .sum()
}

/// UTF-16 code unit offset of the grapheme at `offset`, for the paragraph API
/// Freya measures text with.
pub fn grapheme_to_utf16(text: &str, offset: GraphemeOffset) -> usize {
    text.graphemes(true)
        .take(offset.get())
        .map(|grapheme| grapheme.encode_utf16().count())
        .sum()
}

/// Grapheme offset of a UTF-16 code unit offset measured by Freya.
///
/// A UTF-16 offset can land inside a grapheme, in the middle of a surrogate
/// pair or between a letter and its accent; the caret then belongs to the
/// grapheme that offset started in.
pub fn utf16_to_grapheme(text: &str, utf16_index: usize) -> GraphemeOffset {
    let mut utf16 = 0;
    for (grapheme_index, grapheme) in text.graphemes(true).enumerate() {
        let end = utf16 + grapheme.encode_utf16().count();
        if utf16_index < end {
            return GraphemeOffset::new(grapheme_index);
        }
        utf16 = end;
    }
    GraphemeOffset::new(text.graphemes(true).count())
}

/// `text` cut at a grapheme offset: the part before the offset, and the part
/// from it.
pub fn split_at_grapheme(text: &str, offset: GraphemeOffset) -> (&str, &str) {
    text.split_at(grapheme_to_byte(text, offset))
}

/// Whether a grapheme holds nothing but whitespace, which is what separates
/// words here.
fn is_space(grapheme: &str) -> bool {
    grapheme.chars().all(char::is_whitespace)
}

/// The offset where the word before `offset` starts.
///
/// Whitespace is skipped first, so one step walks back over the word and the
/// next step walks back over the space before it. At the start of the text the
/// offset does not move.
pub fn word_start_before(text: &str, offset: GraphemeOffset) -> GraphemeOffset {
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    let mut index = offset.get().min(graphemes.len());
    while index > 0 && is_space(graphemes[index - 1]) {
        index -= 1;
    }
    while index > 0 && !is_space(graphemes[index - 1]) {
        index -= 1;
    }

    GraphemeOffset::new(index)
}

/// The offset where the word after `offset` ends, with the same whitespace rule
/// in the other direction.
pub fn word_end_after(text: &str, offset: GraphemeOffset) -> GraphemeOffset {
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    let mut index = offset.get().min(graphemes.len());
    while index < graphemes.len() && is_space(graphemes[index]) {
        index += 1;
    }
    while index < graphemes.len() && !is_space(graphemes[index]) {
        index += 1;
    }

    GraphemeOffset::new(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `e` plus the two combining marks that make a Vietnamese `ế`.
    const COMBINING: &str = "e\u{0302}\u{0301}";

    #[test]
    fn offsets_round_trip_through_every_unit() {
        let text = format!("a{COMBINING}👨‍👩‍👧‍👦é");
        let graphemes = len_graphemes(&text);

        assert_eq!(graphemes, 4);
        for grapheme_index in 0..=graphemes {
            let offset = GraphemeOffset::new(grapheme_index);
            let utf16 = grapheme_to_utf16(&text, offset);
            assert_eq!(utf16_to_grapheme(&text, utf16), offset);
        }
    }

    #[test]
    fn a_combining_accent_stays_one_grapheme() {
        assert_eq!(len_graphemes(COMBINING), 1);
        assert_eq!(COMBINING.chars().count(), 3);
        assert_eq!(grapheme_to_char(COMBINING, GraphemeOffset::new(1)), 3);
        assert_eq!(
            grapheme_to_byte(COMBINING, GraphemeOffset::new(1)),
            COMBINING.len()
        );
    }

    #[test]
    fn a_family_emoji_is_one_grapheme_and_several_code_points() {
        let family = "👨‍👩‍👧‍👦";

        assert_eq!(len_graphemes(family), 1);
        assert_eq!(family.chars().count(), 7);
        assert_eq!(family.encode_utf16().count(), 11);
        assert_eq!(grapheme_to_utf16(family, GraphemeOffset::new(1)), 11);
        assert_eq!(utf16_to_grapheme(family, 4), GraphemeOffset::ZERO);
    }

    #[test]
    fn a_flag_is_one_grapheme() {
        let flag = "🇻🇳";

        assert_eq!(len_graphemes(flag), 1);
        assert_eq!(flag.chars().count(), 2);
        assert_eq!(flag.encode_utf16().count(), 4);
        assert_eq!(flag.len(), 8);
    }

    #[test]
    fn offsets_past_the_end_report_the_end() {
        let text = "abc";

        assert_eq!(grapheme_to_utf16(text, GraphemeOffset::new(99)), 3);
        assert_eq!(grapheme_to_char(text, GraphemeOffset::new(99)), 3);
        assert_eq!(grapheme_to_byte(text, GraphemeOffset::new(99)), 3);
        assert_eq!(utf16_to_grapheme(text, 99), GraphemeOffset::new(3));
    }

    #[test]
    fn splitting_at_a_grapheme_keeps_it_whole() {
        let text = format!("👨‍👩‍👧‍👦{COMBINING}x");

        let (before, after) = split_at_grapheme(&text, GraphemeOffset::new(1));
        assert_eq!(before, "👨‍👩‍👧‍👦");
        assert_eq!(after, format!("{COMBINING}x"));

        let (before, after) = split_at_grapheme(&text, GraphemeOffset::new(2));
        assert_eq!(before, format!("👨‍👩‍👧‍👦{COMBINING}"));
        assert_eq!(after, "x");
    }

    #[test]
    fn words_are_runs_of_non_space_graphemes() {
        let text = "xin chào  bạn";

        assert_eq!(
            word_end_after(text, GraphemeOffset::ZERO),
            GraphemeOffset::new(3)
        );
        assert_eq!(
            word_end_after(text, GraphemeOffset::new(3)),
            GraphemeOffset::new(8)
        );
        assert_eq!(
            word_start_before(text, GraphemeOffset::new(13)),
            GraphemeOffset::new(10)
        );
        assert_eq!(
            word_start_before(text, GraphemeOffset::new(8)),
            GraphemeOffset::new(4)
        );
    }

    #[test]
    fn word_moves_stop_at_the_edges() {
        let text = "one";

        assert_eq!(
            word_start_before(text, GraphemeOffset::ZERO),
            GraphemeOffset::ZERO
        );
        assert_eq!(
            word_end_after(text, GraphemeOffset::new(3)),
            GraphemeOffset::new(3)
        );
    }
}
