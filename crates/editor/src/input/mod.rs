//! Turning input into editor calls: pointers become offsets, keys become commands.

mod context;
mod keyboard;

pub(crate) use context::{CaretInputContext, ClipboardHost, KeyPlugin, TextPlugin};
pub(crate) use keyboard::handle_key;
