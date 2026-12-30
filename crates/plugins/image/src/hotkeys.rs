//! The image block's hotkey actions.

use freya::prelude::{Modifiers, NamedKey};
use keymap::{HotkeyAction, KeyChord};

/// Action that shows and focuses the image caption.
pub const SHOW_CAPTION: HotkeyAction = HotkeyAction::new(
    "image.show_caption",
    "Show caption",
    &[KeyChord::named(NamedKey::Enter, Modifiers::SHIFT)],
);

/// Action that opens the image URL dialog.
pub const OPEN_URL_DIALOG: HotkeyAction = HotkeyAction::new(
    "image.open_url_dialog",
    "Open image URL dialog",
    &[
        KeyChord::named(NamedKey::Enter, Modifiers::CONTROL),
        KeyChord::named(NamedKey::Enter, Modifiers::META),
    ],
);

/// Action that opens the image alignment menu.
pub const OPEN_ALIGN_MENU: HotkeyAction = HotkeyAction::new(
    "image.open_align_menu",
    "Open alignment menu",
    &[KeyChord::named(NamedKey::Enter, Modifiers::ALT)],
);
