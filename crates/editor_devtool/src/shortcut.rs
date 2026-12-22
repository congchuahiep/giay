//! A global shortcut that opens and closes the devtool window.

use editor::Editor;
use freya::{
    prelude::*,
    winit::{
        platform::windows::{BackdropType, WindowExtWindows},
        window::WindowId,
    },
};

use crate::{DevtoolWindow, performance::PerformanceProbe};

/// Where the devtool window is in its open and close lifecycle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DevtoolSlot {
    Closed,
    Opening,
    Open(WindowId),
}

/// A handle that toggles the devtool window from a global shortcut.
#[derive(Clone)]
pub struct DevtoolWindowHandle {
    editor: State<Editor>,
    performance: PerformanceProbe,
    slot: State<DevtoolSlot>,
    key: Key,
    modifiers: Modifiers,
}

impl DevtoolWindowHandle {
    /// Returns a copy toggled by `key` with the required modifiers unchanged.
    pub fn with_toggle_key(mut self, key: impl Into<Key>) -> Self {
        self.key = key.into();
        self
    }

    /// Returns a copy that requires the event modifiers to equal `modifiers`.
    pub fn with_toggle_modifiers(mut self, modifiers: Modifiers) -> Self {
        self.modifiers = modifiers;
        self
    }
}

impl DevtoolWindowHandle {
    /// Returns a global key handler that toggles the devtool window when the
    /// shortcut matches.
    pub fn on_global_key_down(&self) -> impl Fn(Event<KeyboardEventData>) + 'static {
        let handle = self.clone();
        move |event: Event<KeyboardEventData>| {
            if !matches_shortcut(&event, &handle.key, handle.modifiers) {
                return;
            }
            event.prevent_default();
            event.stop_propagation();
            handle.toggle();
        }
    }
}

impl DevtoolWindowHandle {
    fn toggle(&self) {
        let mut slot = self.slot;
        let current = *slot.peek();
        match current {
            DevtoolSlot::Closed => {
                slot.set(DevtoolSlot::Opening);
                let editor = self.editor;
                let performance = self.performance.clone();
                spawn(async move {
                    let mut slot = slot;
                    let platform = Platform::get();
                    let window_id = platform
                        .launch_window(devtool_window_config(editor, slot, performance))
                        .await;
                    let opening = matches!(*slot.peek(), DevtoolSlot::Opening);
                    if opening {
                        slot.set(DevtoolSlot::Open(window_id));
                    } else {
                        platform.close_window(window_id);
                    }
                });
            }
            DevtoolSlot::Open(window_id) => {
                slot.set(DevtoolSlot::Closed);
                Platform::get().close_window(window_id);
            }
            DevtoolSlot::Opening => {}
        }
    }
}

/// Opens and closes the devtool window for the current editor window.
///
/// The default shortcut is `F12` with no modifiers. The returned handle
/// exposes [`DevtoolWindowHandle::on_global_key_down`] for the window root.
pub fn use_devtool_window(
    editor: State<Editor>,
    performance: PerformanceProbe,
) -> DevtoolWindowHandle {
    let slot = use_state(|| DevtoolSlot::Closed);
    let tracking = performance.clone();
    use_hook(move || tracking.track_current_window());

    DevtoolWindowHandle {
        editor,
        performance,
        slot,
        key: Key::Named(NamedKey::F12),
        modifiers: Modifiers::empty(),
    }
}

fn matches_shortcut(event: &KeyboardEventData, key: &Key, modifiers: Modifiers) -> bool {
    event.key == *key && event.modifiers == modifiers
}

fn devtool_window_config(
    editor: State<Editor>,
    slot: State<DevtoolSlot>,
    performance: PerformanceProbe,
) -> WindowConfig {
    WindowConfig::new(move || DevtoolWindow::new(editor, performance.clone()))
        .with_title("Giấy Devtool")
        .with_size(480., 640.)
        .with_min_size(320., 460.)
        .with_transparency(true)
        .with_background(Color::TRANSPARENT)
        .with_window_handle(|window| {
            window.set_system_backdrop(BackdropType::MainWindow);
        })
        .with_on_close(move |_, window_id| {
            let mut slot = slot;
            let open = matches!(&*slot.peek(), DevtoolSlot::Open(open) if *open == window_id);
            if open {
                slot.set(DevtoolSlot::Closed);
            }
            CloseDecision::Close
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(key: Key, modifiers: Modifiers) -> KeyboardEventData {
        KeyboardEventData::new(key, Code::Unidentified, modifiers)
    }

    #[test]
    fn shortcut_matches_key_and_exact_modifiers() {
        let f12 = Key::Named(NamedKey::F12);
        assert!(matches_shortcut(
            &event(f12.clone(), Modifiers::empty()),
            &f12,
            Modifiers::empty()
        ));
        assert!(!matches_shortcut(
            &event(f12.clone(), Modifiers::CONTROL),
            &f12,
            Modifiers::empty()
        ));

        let chord = Modifiers::CONTROL | Modifiers::SHIFT;
        let key = Key::Character("p".into());
        assert!(matches_shortcut(&event(key.clone(), chord), &key, chord));
        assert!(!matches_shortcut(&event(key.clone(), Modifiers::CONTROL), &key, chord));
    }
}
