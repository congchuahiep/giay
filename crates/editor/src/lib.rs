//! The editor: the document model, the editing state and the block view.
//!
//! The `app` crate owns the window and the sample document; this crate owns
//! everything the window shows, so the editor can be tested without a GUI.

mod editing;
mod model;
mod ui;

pub use editing::DocumentEditor;
pub use model::{BlockKind, Document};
pub use ui::Editor;
