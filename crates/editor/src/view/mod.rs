//! Freya elements: the root editor, the blocks it renders, and the overlays the
//! plugins draw.

mod block;
mod editor;
mod overlays;
mod span;

pub use editor::EditorView;
pub use overlays::PluginOverlays;
