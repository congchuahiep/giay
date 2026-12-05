//! One step of caret movement.
//!
//! Shift is deliberately not a variant here: `Left` and `Shift+Left` move the
//! caret to the same place and differ only in whether the selection follows.
//! Keeping that flag out of the enum lets `DocumentEditor::move_caret` compute
//! one target and apply it two ways, instead of every variant spelling out both
//! cases.

/// One step of caret movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaretMove {
    /// One grapheme left, or the end of the block above.
    Left,
    /// One grapheme right, or the start of the block below.
    Right,
    /// The start of the word before the caret, or the end of the block above.
    WordLeft,
    /// The end of the word after the caret, or the start of the block below.
    WordRight,
    /// The same offset in the block above, clamped to its length.
    Up,
    /// The same offset in the block below, clamped to its length.
    Down,
    /// The start of the block.
    Home,
    /// The end of the block.
    End,
}
