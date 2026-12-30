//! Hotkey areas: the action tables owned by component instances.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use freya::prelude::*;

use crate::action::HotkeyAction;
use crate::config::HotkeyConfig;

type Callback = Rc<dyn Fn()>;

struct Entry {
    token: u64,
    action: &'static HotkeyAction,
    callback: Callback,
    enabled: bool,
}

struct AreaInner {
    config: HotkeyConfig,
    entries: RefCell<Vec<Entry>>,
    next_token: Cell<u64>,
}

/// The local hotkey table of one component instance.
#[derive(Clone)]
pub struct HotkeyArea {
    inner: Rc<AreaInner>,
}

impl HotkeyArea {
    fn new(config: HotkeyConfig) -> Self {
        Self {
            inner: Rc::new(AreaInner {
                config,
                entries: RefCell::new(Vec::new()),
                next_token: Cell::new(0),
            }),
        }
    }
}

impl HotkeyArea {
    /// Returns a key-down handler that dispatches through this area.
    pub fn on_global_key_down(&self) -> impl Fn(Event<KeyboardEventData>) + 'static {
        self.handler()
    }

    /// Returns a key-down handler that dispatches through this area.
    pub fn on_key_down(&self) -> impl Fn(Event<KeyboardEventData>) + 'static {
        self.handler()
    }
}

impl HotkeyArea {
    fn add(&self, action: &'static HotkeyAction) -> u64 {
        let token = self.inner.next_token.get();
        self.inner.next_token.set(token + 1);
        self.inner.entries.borrow_mut().push(Entry {
            token,
            action,
            callback: Rc::new(|| {}),
            enabled: false,
        });
        token
    }

    fn dispatch(&self, key: &Key, modifiers: Modifiers) -> bool {
        let callback = {
            let entries = self.inner.entries.borrow();
            entries
                .iter()
                .find(|entry| {
                    entry.enabled && self.inner.config.matches(entry.action, key, modifiers)
                })
                .map(|entry| entry.callback.clone())
        };
        let Some(callback) = callback else {
            return false;
        };
        callback();
        true
    }

    fn handler(&self) -> impl Fn(Event<KeyboardEventData>) + 'static {
        let area = self.clone();
        move |event: Event<KeyboardEventData>| {
            if area.dispatch(&event.key, event.modifiers) {
                event.stop_propagation();
                event.prevent_default();
            }
        }
    }

    fn remove(&self, token: u64) {
        self.inner.entries.borrow_mut().retain(|entry| entry.token != token);
    }

    fn update(&self, token: u64, callback: Callback, enabled: bool) {
        let mut entries = self.inner.entries.borrow_mut();
        let Some(entry) = entries.iter_mut().find(|entry| entry.token == token) else {
            return;
        };
        entry.callback = callback;
        entry.enabled = enabled;
    }
}

/// Creates the hotkey area of the current component and provides it to descendants.
#[must_use]
pub fn use_hotkey_area() -> HotkeyArea {
    let config = try_consume_context::<HotkeyConfig>().unwrap_or_default();
    let area = use_hook(|| HotkeyArea::new(config));
    use_provide_context(|| area.clone());
    area
}

/// Registers `handler` for `action` in the nearest hotkey area while the
/// calling component stays mounted.
pub fn use_hotkey(action: &'static HotkeyAction, handler: impl Fn() + 'static, enabled: bool) {
    let area = use_consume::<HotkeyArea>();
    let registration = use_hook(|| {
        let token = area.add(action);
        Rc::new(Registration { area: area.clone(), token })
    });
    area.update(registration.token, Rc::new(handler), enabled);
}

struct Registration {
    area: HotkeyArea,
    token: u64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.area.remove(self.token);
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use freya::prelude::NamedKey;
    use freya_testing::prelude::*;

    use super::*;
    use crate::action::KeyChord;

    const ACTION: HotkeyAction = HotkeyAction::new(
        "test.action",
        "Test action",
        &[KeyChord::named(NamedKey::F12, Modifiers::empty())],
    );
    const CHILD_ACTION: HotkeyAction = HotkeyAction::new(
        "test.child",
        "Test child",
        &[KeyChord::named(NamedKey::F11, Modifiers::empty())],
    );

    #[test]
    fn a_matching_enabled_handler_runs_and_consumes_the_key() {
        let area = HotkeyArea::new(HotkeyConfig::default());
        let calls = Rc::new(Cell::new(0));
        let token = area.add(&ACTION);
        let record = calls.clone();
        area.update(token, Rc::new(move || record.set(record.get() + 1)), true);

        assert!(area.dispatch(&Key::Named(NamedKey::F12), Modifiers::empty()));
        assert_eq!(calls.get(), 1);
        assert!(!area.dispatch(&Key::Character("x".into()), Modifiers::empty()));
    }

    #[test]
    fn a_disabled_handler_falls_through() {
        let area = HotkeyArea::new(HotkeyConfig::default());
        let calls = Rc::new(Cell::new(0));
        let token = area.add(&ACTION);
        let record = calls.clone();
        area.update(token, Rc::new(move || record.set(record.get() + 1)), false);

        assert!(!area.dispatch(&Key::Named(NamedKey::F12), Modifiers::empty()));
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn a_removed_registration_stops_handling() {
        let area = HotkeyArea::new(HotkeyConfig::default());
        let calls = Rc::new(Cell::new(0));
        let token = area.add(&ACTION);
        let record = calls.clone();
        area.update(token, Rc::new(move || record.set(record.get() + 1)), true);
        area.remove(token);

        assert!(!area.dispatch(&Key::Named(NamedKey::F12), Modifiers::empty()));
        assert_eq!(calls.get(), 0);
    }

    #[derive(PartialEq)]
    struct Child;

    impl Component for Child {
        fn render(&self) -> impl IntoElement {
            let calls = use_consume::<State<usize>>();
            let on_increment = move || {
                let mut calls = calls;
                *calls.write() += 1;
            };
            use_hotkey(&CHILD_ACTION, on_increment, true);

            rect()
                .a11y_focusable(true)
                .a11y_auto_focus(true)
                .on_key_down(|_: Event<KeyboardEventData>| {})
                .child("child")
        }
    }

    #[derive(PartialEq)]
    struct Parent;

    impl Component for Parent {
        fn render(&self) -> impl IntoElement {
            let area = use_hotkey_area();

            rect().expanded().on_key_down(area.on_key_down()).child(Child)
        }
    }

    #[test]
    fn a_child_component_registers_in_the_nearest_area() {
        let (mut runner, calls) = TestingRunner::new(
            || Element::from(Parent),
            (300., 200.).into(),
            |runner| runner.provide_root_context(|| State::create(0usize)),
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }

        runner.press_key(Key::Named(NamedKey::F11));
        for _ in 0..4 {
            runner.sync_and_update();
        }

        assert_eq!(*calls.peek(), 1);
    }
}
