//! The callout's hotkey actions.

use freya::prelude::{Modifiers, NamedKey};
use keymap::{HotkeyAction, KeyChord};

/// Action that opens the callout icon picker.
pub const OPEN_ICON_PICKER: HotkeyAction = HotkeyAction::new(
    "callout.open_icon_picker",
    "Open icon picker",
    &[
        KeyChord::named(NamedKey::Enter, Modifiers::CONTROL),
        KeyChord::named(NamedKey::Enter, Modifiers::META),
    ],
);
