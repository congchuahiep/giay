//! A WYSIWYG rich-text editor built directly on GPUI.
//!
//! The crate owns the document model, the text element that measures and paints
//! one block, and the editor entity that turns input events into model edits.
//! Content and window setup belong to the application crate: the editor starts
//! from whatever [`Document`] the caller hands it.

mod editor;
mod model;
mod text_element;
mod theme;

pub use crate::editor::Editor;
pub use crate::model::{Block, Document};
