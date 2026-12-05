//! The editor: the document model, the editing state, the input mapping, the
//! plugin contract and the view.
//!
//! The `app` crate owns the window, the sample document and the registry of
//! plugins; this crate owns everything the window shows, so the editor can be
//! tested without a GUI.

mod editing;
mod input;
mod model;
mod plugin;
mod view;

pub use editing::DocumentEditor;
pub use freya::prelude::{Key, Modifiers, NamedKey};
pub use model::{Block, BlockAttrs, BlockId, BlockRule, BlockType, Document, Mark, Marks, Schema};
pub use plugin::{BlockChrome, BlockPlugin, Registry};
pub use view::Editor;
