//! The editor: the document model, the editing state, the input mapping and the
//! view.
//!
//! The `app` crate owns the window and the sample document; this crate owns
//! everything the window shows, so the editor can be tested without a GUI.

mod editing;
mod input;
mod model;
mod view;

pub use editing::DocumentEditor;
pub use model::{BlockAttrs, BlockType, Document, HEADING_LEVEL, LIST_ORDERED};
pub use view::Editor;
