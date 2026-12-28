//! Freya elements: the root editor, the blocks it renders, and the overlays the
//! plugins draw.

mod block;
mod editor;
mod hit;
mod overlays;
mod selection;
mod span;

pub use editor::EditorView;
pub use overlays::PluginOverlays;
pub use selection::{block_selection_fill, focus_ring};
