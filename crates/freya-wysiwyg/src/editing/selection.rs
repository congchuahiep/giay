//! The caret and the selection, both owned by the document editor.

use crate::model::BlockId;

/// A position in the document: a block and a character offset inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub block: BlockId,
    pub index: usize,
}

/// Where a selection starts (`anchor`) and where the caret is (`focus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Point,
    pub focus: Point,
}

impl Selection {
    pub(crate) fn caret(point: Point) -> Self {
        Self {
            anchor: point,
            focus: point,
        }
    }

    pub fn collapsed(self) -> bool {
        self.anchor == self.focus
    }
}
