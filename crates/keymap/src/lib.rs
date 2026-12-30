//! Hotkey action declarations, shared configuration and component hotkey areas.

mod action;
mod area;
mod config;

pub use action::{ActionId, HotkeyAction, HotkeyKey, KeyChord};
pub use area::{HotkeyArea, use_hotkey, use_hotkey_area};
pub use config::HotkeyConfig;
