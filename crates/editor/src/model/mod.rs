//! The document model: blocks, the runs inside them, and the edits on them.
//!
//! Nothing in this module touches the GUI, so every rule here is unit tested.

mod block;
mod document;
mod inline;
mod marks;
mod path;
mod schema;
mod text;

pub use block::*;
pub use document::*;
pub use inline::*;
pub use marks::*;
pub use path::*;
pub use schema::*;
pub use text::*;
