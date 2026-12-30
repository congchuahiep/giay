//! The editor's hotkey actions.

use freya::prelude::Modifiers;
use keymap::{HotkeyAction, KeyChord};

/// Action that toggles bold over the selection.
pub const MARK_BOLD: HotkeyAction = HotkeyAction::new(
    "editor.mark_bold",
    "Toggle bold",
    &[KeyChord::character('b', Modifiers::CONTROL), KeyChord::character('b', Modifiers::META)],
);

/// Action that toggles code over the selection.
pub const MARK_CODE: HotkeyAction = HotkeyAction::new(
    "editor.mark_code",
    "Toggle code",
    &[KeyChord::character('e', Modifiers::CONTROL), KeyChord::character('e', Modifiers::META)],
);

/// Action that toggles italic over the selection.
pub const MARK_ITALIC: HotkeyAction = HotkeyAction::new(
    "editor.mark_italic",
    "Toggle italic",
    &[KeyChord::character('i', Modifiers::CONTROL), KeyChord::character('i', Modifiers::META)],
);
