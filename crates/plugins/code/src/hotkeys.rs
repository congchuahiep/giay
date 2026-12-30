//! The code block's hotkey actions.

use freya::prelude::{Modifiers, NamedKey};
use keymap::{HotkeyAction, KeyChord};

/// Action that opens the code block language picker.
pub const OPEN_LANGUAGE_PICKER: HotkeyAction = HotkeyAction::new(
    "code.open_language_picker",
    "Open language picker",
    &[
        KeyChord::named(NamedKey::Enter, Modifiers::CONTROL),
        KeyChord::named(NamedKey::Enter, Modifiers::META),
    ],
);
