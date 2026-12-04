//! The caret and the selection, both owned by the document editor.

use crate::model::{BlockId, GraphemeOffset};

/// A position in the document: a block and an offset inside it.
///
/// `index` is a [`GraphemeOffset`], not a plain number, so a byte, character or
/// UTF-16 offset cannot reach it by accident. It never exceeds the length of the
/// block: a point that comes from outside the editor (a click, a key handler, a
/// future clipboard paste) is clamped by `DocumentEditor::place_caret` before it
/// can reach a selection, so the rest of the editor may assume the invariant
/// holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub block: BlockId,
    pub index: GraphemeOffset,
}

/// Where a selection starts (`anchor`) and where the caret is (`focus`).
///
/// The order of the two points carries no meaning: `anchor` may come after
/// `focus` when the user drags upwards. Asking for document order is the job of
/// `DocumentEditor::ordered`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Point,
    pub focus: Point,
}

impl Selection {
    /// A selection holding only the caret at `point`.
    pub(crate) fn caret(point: Point) -> Self {
        Self {
            anchor: point,
            focus: point,
        }
    }

    /// Whether the selection holds no text, which means it is only the caret.
    pub fn is_collapsed(self) -> bool {
        self.anchor == self.focus
    }
}
