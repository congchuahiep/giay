//! The devtool's hotkey actions.

use freya::prelude::{Modifiers, NamedKey};
use keymap::{HotkeyAction, KeyChord};

/// Action that opens or closes the devtool window.
pub const TOGGLE: HotkeyAction = HotkeyAction::new(
    "devtool.toggle",
    "Toggle devtools",
    &[KeyChord::named(NamedKey::F12, Modifiers::empty())],
);
