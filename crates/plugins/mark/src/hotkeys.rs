//! The built-in mark keymap actions.

use freya::prelude::Modifiers;
use keymap::{HotkeyAction, KeyChord};

/// Action that toggles bold over the selection.
pub const TOGGLE_BOLD: HotkeyAction = HotkeyAction::new(
    "editor.mark_bold",
    "Toggle bold",
    &[KeyChord::character('b', Modifiers::CONTROL), KeyChord::character('b', Modifiers::META)],
);

/// Action that toggles italic over the selection.
pub const TOGGLE_ITALIC: HotkeyAction = HotkeyAction::new(
    "editor.mark_italic",
    "Toggle italic",
    &[KeyChord::character('i', Modifiers::CONTROL), KeyChord::character('i', Modifiers::META)],
);

/// Action that toggles code over the selection.
pub const TOGGLE_CODE: HotkeyAction = HotkeyAction::new(
    "editor.mark_code",
    "Toggle code",
    &[KeyChord::character('e', Modifiers::CONTROL), KeyChord::character('e', Modifiers::META)],
);

/// Action that toggles strikethrough over the selection.
pub const TOGGLE_STRIKETHROUGH: HotkeyAction = HotkeyAction::new(
    "editor.mark_strikethrough",
    "Toggle strikethrough",
    &[
        KeyChord::character('s', Modifiers::CONTROL.union(Modifiers::SHIFT)),
        KeyChord::character('s', Modifiers::META.union(Modifiers::SHIFT)),
    ],
);
