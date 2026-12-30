//! Effective key bindings shared by the hotkey areas of the app.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use freya::prelude::{Key, Modifiers};

use crate::action::{HotkeyAction, KeyChord};

/// The per-action key overrides shared by the hotkey areas of the app.
#[derive(Clone)]
pub struct HotkeyConfig {
    overrides: Rc<RefCell<HashMap<String, Vec<KeyChord>>>>,
}

impl HotkeyConfig {
    /// An empty config with no overrides.
    pub fn new() -> Self {
        Self { overrides: Rc::new(RefCell::new(HashMap::new())) }
    }
}

impl HotkeyConfig {
    /// Removes the override of `id`, restoring its default chords.
    pub fn clear_override(&self, id: impl AsRef<str>) {
        self.overrides.borrow_mut().remove(id.as_ref());
    }

    /// Replaces the chords of `id` with `chords`.
    pub fn set_override(&self, id: impl AsRef<str>, chords: Vec<KeyChord>) {
        self.overrides.borrow_mut().insert(id.as_ref().to_string(), chords);
    }
}

impl HotkeyConfig {
    pub(crate) fn matches(&self, action: &HotkeyAction, key: &Key, modifiers: Modifiers) -> bool {
        let overrides = self.overrides.borrow();
        let chords = overrides
            .get(action.id().as_str())
            .map(Vec::as_slice)
            .unwrap_or_else(|| action.defaults());
        chords.iter().any(|chord| chord.matches(key, modifiers))
    }
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya::prelude::NamedKey;

    const ACTION: HotkeyAction = HotkeyAction::new(
        "test.toggle",
        "Test toggle",
        &[KeyChord::named(NamedKey::F12, Modifiers::empty())],
    );

    #[test]
    fn an_action_uses_its_default_chords_until_overridden() {
        let config = HotkeyConfig::new();
        let key = Key::Named(NamedKey::F12);

        assert!(config.matches(&ACTION, &key, Modifiers::empty()));
        assert!(!config.matches(&ACTION, &key, Modifiers::CONTROL));

        config.set_override(ACTION.id(), vec![KeyChord::named(NamedKey::F11, Modifiers::CONTROL)]);
        assert_eq!(ACTION.id().as_str(), "test.toggle");
        assert_eq!(ACTION.title(), "Test toggle");
        assert!(!config.matches(&ACTION, &key, Modifiers::empty()));
        assert!(config.matches(&ACTION, &Key::Named(NamedKey::F11), Modifiers::CONTROL));

        config.clear_override(ACTION.id());
        assert!(config.matches(&ACTION, &key, Modifiers::empty()));
    }

    #[test]
    fn an_empty_override_unbinds_the_action() {
        let config = HotkeyConfig::new();

        config.set_override(ACTION.id(), Vec::new());

        assert!(!config.matches(&ACTION, &Key::Named(NamedKey::F12), Modifiers::empty()));
    }
}
