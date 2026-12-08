//! The pieces a block is made of: text sharing marks, and inline atoms.
//!
//! Offsets count in graphemes: a text inline by the graphemes of its text, an atom
//! as one, because an atom has no characters of its own.

use super::text::len_graphemes;
use super::{BlockAttrs, Marks};

/// The character an atom stands for in the text offsets are counted on.
///
/// It is the object replacement character: one code point, one UTF-16 unit, which
/// is what the text layout uses for an inline child.
pub const ATOM_PLACEHOLDER: char = '\u{FFFC}';

/// One piece of a block's content: text sharing marks, or an atom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text(InlineText),
    Atom(InlineAtom),
}

impl Inline {
    /// How many grapheme offsets this piece takes: one for an atom, the length of
    /// its text for a text inline.
    pub fn len(&self) -> usize {
        match self {
            Self::Text(inline) => len_graphemes(&inline.text),
            Self::Atom(_) => 1,
        }
    }

    /// The text a reader sees for this piece.
    pub fn text(&self) -> &str {
        match self {
            Self::Text(inline) => &inline.text,
            Self::Atom(atom) => atom.text(),
        }
    }
}

/// A stretch of characters sharing the same marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineText {
    pub text: String,
    pub marks: Marks,
}

impl InlineText {
    pub fn new(text: impl Into<String>, marks: Marks) -> Self {
        Self { text: text.into(), marks }
    }
}

/// The kind of an inline atom, kept as a name so that a kind can be added without
/// changing the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AtomType(&'static str);

impl AtomType {
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

impl AtomType {
    /// The name a document stores the kind as.
    pub fn name(self) -> &'static str {
        self.0
    }
}

/// Inline content with no characters of its own.
///
/// An atom takes one grapheme offset and carries the text a reader sees in its
/// place, so its width on screen and the text it stores never affect offsets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineAtom {
    kind: AtomType,
    attrs: BlockAttrs,
    text: String,
}

impl InlineAtom {
    /// An atom of `kind`, with the attributes its kind reads and the text it
    /// stands for.
    pub fn new(kind: AtomType, attrs: BlockAttrs, text: impl Into<String>) -> Self {
        Self { kind, attrs, text: text.into() }
    }
}

impl InlineAtom {
    pub fn attrs(&self) -> &BlockAttrs {
        &self.attrs
    }

    pub fn kind(&self) -> AtomType {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}
