//! Turning input into editor calls: pointers become offsets, keys become commands.

mod keyboard;
mod pointer;

pub(crate) use keyboard::{CaretLayout, ClipboardHost, GoalColumn, KeyPlugin, handle_key};
pub(crate) use pointer::hit_test;
