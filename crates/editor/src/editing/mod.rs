//! Caret, selection and key handling over a whole document.

mod editor;
mod inline;
mod normalize;
mod selection;
mod transaction;

pub use editor::*;
pub use selection::*;
pub use transaction::Transaction;
