//! Action IDs, key chords and hotkey action declarations.

use std::fmt;

use freya::prelude::{Key, Modifiers, NamedKey};

/// Stable identifier of a hotkey action, with dot-separated snake_case segments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActionId(&'static str);

impl ActionId {
    /// The ID named `id`.
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }
}

impl ActionId {
    /// The readable name of this ID.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ActionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

impl AsRef<str> for ActionId {
    fn as_ref(&self) -> &str {
        self.0
    }
}

impl From<&'static str> for ActionId {
    fn from(id: &'static str) -> Self {
        Self::new(id)
    }
}

/// A key named by a hotkey binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyKey {
    /// A named key such as `Enter` or `F12`.
    Named(NamedKey),
    /// A single character key, matched without ASCII case.
    Character(char),
}

impl HotkeyKey {
    fn matches(self, key: &Key) -> bool {
        match (self, key) {
            (Self::Named(bound), Key::Named(pressed)) => bound == *pressed,
            (Self::Character(bound), Key::Character(pressed)) => {
                let mut chars = pressed.chars();
                let Some(pressed) = chars.next() else {
                    return false;
                };
                chars.next().is_none()
                    && (bound == pressed
                        || (bound.is_ascii()
                            && pressed.is_ascii()
                            && bound.eq_ignore_ascii_case(&pressed)))
            }
            _ => false,
        }
    }
}

/// A key and the modifiers that must match exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyChord {
    /// The key of the chord.
    pub key: HotkeyKey,
    /// The modifiers that must match exactly.
    pub modifiers: Modifiers,
}

impl KeyChord {
    /// A chord for `key` and `modifiers`.
    pub const fn new(key: HotkeyKey, modifiers: Modifiers) -> Self {
        Self { key, modifiers }
    }
}

impl KeyChord {
    /// A chord for the single character `key` with `modifiers`.
    pub const fn character(key: char, modifiers: Modifiers) -> Self {
        Self::new(HotkeyKey::Character(key), modifiers)
    }

    /// A chord for the named key `key` with `modifiers`.
    pub const fn named(key: NamedKey, modifiers: Modifiers) -> Self {
        Self::new(HotkeyKey::Named(key), modifiers)
    }
}

impl KeyChord {
    pub(crate) fn matches(&self, key: &Key, modifiers: Modifiers) -> bool {
        self.modifiers == modifiers && self.key.matches(key)
    }
}

/// A hotkey action with its display title and default key chords.
#[derive(Clone, Copy, Debug)]
pub struct HotkeyAction {
    id: ActionId,
    title: &'static str,
    defaults: &'static [KeyChord],
}

impl HotkeyAction {
    /// An action named `id` with `title` and default `chords`.
    pub const fn new(id: &'static str, title: &'static str, chords: &'static [KeyChord]) -> Self {
        Self { id: ActionId::new(id), title, defaults: chords }
    }
}

impl HotkeyAction {
    /// The default chords of this action.
    pub const fn defaults(self) -> &'static [KeyChord] {
        self.defaults
    }

    /// The stable ID of this action.
    pub const fn id(self) -> ActionId {
        self.id
    }

    /// The display title of this action.
    pub const fn title(self) -> &'static str {
        self.title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_chords_match_ignoring_ascii_case() {
        let chord = KeyChord::character('b', Modifiers::CONTROL);
        assert!(chord.matches(&Key::Character("b".into()), Modifiers::CONTROL));
        assert!(chord.matches(&Key::Character("B".into()), Modifiers::CONTROL));
        assert!(!chord.matches(&Key::Character("b".into()), Modifiers::SHIFT));
        assert!(!chord.matches(&Key::Character("x".into()), Modifiers::CONTROL));
    }

    #[test]
    fn named_chords_match_the_named_key() {
        let chord = KeyChord::named(NamedKey::F12, Modifiers::empty());
        assert!(chord.matches(&Key::Named(NamedKey::F12), Modifiers::empty()));
        assert!(!chord.matches(&Key::Named(NamedKey::F11), Modifiers::empty()));
    }

    #[test]
    fn an_action_carries_its_id_title_and_defaults() {
        const CHORDS: &[KeyChord] = &[KeyChord::named(NamedKey::F12, Modifiers::empty())];
        let action = HotkeyAction::new("test.action", "Test action", CHORDS);

        assert_eq!(action.id().as_str(), "test.action");
        assert_eq!(action.title(), "Test action");
        assert_eq!(action.defaults().len(), 1);
    }
}
