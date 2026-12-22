//! What a plugin adds to the editor: block kinds, inline atom kinds, and the
//! input and UI that go with them.

mod caret_selection;
mod clipboard;
mod core;
mod registry;

pub use caret_selection::CaretSelection;
pub use clipboard::{document_json, document_json_pretty};
pub use core::*;
pub use registry::*;
