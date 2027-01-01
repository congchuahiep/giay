//! The handle that opens and closes the devtool window.

use editor::Editor;
use freya::{
    prelude::*,
    winit::{
        platform::windows::{BackdropType, WindowExtWindows},
        window::WindowId,
    },
};
use keymap::use_hotkey;

use crate::{DevtoolWindow, ThemePalette, hotkeys, performance::PerformanceProbe};

/// Where the devtool window is in its open and close lifecycle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DevtoolSlot {
    Closed,
    Opening,
    Open(WindowId),
}

/// A handle that opens or closes the devtool window.
#[derive(Clone)]
pub struct DevtoolWindowHandle {
    editor: State<Editor>,
    performance: PerformanceProbe,
    theme_for: ThemePalette,
    slot: State<DevtoolSlot>,
}

impl DevtoolWindowHandle {
    /// Open the devtool window when it is closed, or close it when it is open.
    pub fn toggle(&self) {
        let mut slot = self.slot;
        let current = *slot.peek();
        match current {
            DevtoolSlot::Closed => {
                slot.set(DevtoolSlot::Opening);
                let editor = self.editor;
                let performance = self.performance.clone();
                let theme_for = self.theme_for;
                spawn(async move {
                    let mut slot = slot;
                    let platform = Platform::get();
                    let window_id = platform
                        .launch_window(devtool_window_config(editor, slot, performance, theme_for))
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
pub fn use_devtool_window(
    editor: State<Editor>,
    performance: PerformanceProbe,
    theme_for: ThemePalette,
) -> DevtoolWindowHandle {
    let slot = use_state(|| DevtoolSlot::Closed);
    let tracking = performance.clone();
    use_hook(move || tracking.track_current_window());

    let handle = DevtoolWindowHandle { editor, performance, theme_for, slot };
    let hotkey_handle = handle.clone();
    use_hotkey(&hotkeys::TOGGLE, move || hotkey_handle.toggle(), true);
    handle
}

fn devtool_window_config(
    editor: State<Editor>,
    slot: State<DevtoolSlot>,
    performance: PerformanceProbe,
    theme_for: ThemePalette,
) -> WindowConfig {
    WindowConfig::new(move || DevtoolWindow::new(editor, performance.clone(), theme_for))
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
