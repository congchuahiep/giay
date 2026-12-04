//! Inline formatting that lives on the runs of a block.
//!
//! Marks are a flat set, never a tree: a run carries the whole combination it
//! needs (`bold + italic`), rather than one format nested inside another. Ranges
//! overlap in practice (bold over the first half of an italic phrase), and a
//! tree can only fake that by splitting itself into structure it did not have,
//! so the model splits into runs instead. `Marks::intersect` then answers "does
//! the whole range have this mark" without walking any ancestors, and the
//! invariant "two neighbouring runs never share marks" keeps the run list in one
//! canonical form.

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

    pub fn intersect(self, other: Self) -> Self {
        Marks {
            bold: self.bold && other.bold,
            italic: self.italic && other.italic,
            code: self.code && other.code,
            strikethrough: self.strikethrough && other.strikethrough,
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
}
