//! The editor: the document model, the editing state, the input mapping, the
//! plugin contract and the view.
//!
//! The `app` crate owns the window, the sample document and the registry of
//! plugins; this crate owns everything the window shows, so the editor can be
//! tested without a GUI.

mod editing;
pub mod hotkeys;
mod input;
mod layout;
mod model;
mod plugin;
mod view;

pub use editing::{Editor, Point, Transaction};
pub use freya::prelude::{Key, Modifiers, NamedKey};
pub use model::{
    AtomType, Block, BlockAttrs, BlockData, BlockId, BlockRule, BlockType, ChildrenRule, Document,
    GraphemeOffset, Inline, InlineAtom, InlineText, Mark, Marks, Path, Schema, len_graphemes,
    slice_graphemes,
};
pub use plugin::{
    AtomPlugin, BODY_LINE_HEIGHT, BlockParts, BlockPlugin, CaretSelection, HtmlElement, Plugin,
    Registry, document_json, document_json_pretty,
};
pub use view::{EditorView, PluginOverlays, block_selection_fill, focus_ring};
