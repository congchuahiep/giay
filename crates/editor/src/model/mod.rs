//! The document model: blocks, the runs inside them, and the edits on them.
//!
//! Nothing in this module touches the GUI, so every rule here is unit tested.

mod block;
mod document;
mod marks;
mod schema;
mod text;

pub use block::*;
pub use document::*;
pub use marks::*;
pub use schema::*;
pub use text::*;
