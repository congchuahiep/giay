//! Inline formatting that lives on the runs of a block.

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
