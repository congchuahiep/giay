//! Freya plugin adapter that feeds the performance probe.

use std::time::Instant;

use freya::{
    prelude::NamedKey,
    winit::{
        event::{ElementState, Ime, MouseButton, WindowEvent},
        window::WindowId,
    },
};
use freya_winit::plugins::{FreyaPlugin, Key, PluginEvent, PluginHandle};

use super::probe::PerformanceProbe;
/// The Freya plugin that feeds the probe from the renderer event loop.
#[derive(Debug)]
pub struct PerformancePlugin {
    probe: PerformanceProbe,
}

impl PerformancePlugin {
    /// The plugin recording into `probe`.
    pub fn new(probe: PerformanceProbe) -> Self {
        Self { probe }
    }
}

impl FreyaPlugin for PerformancePlugin {
    fn plugin_id(&self) -> &'static str {
        "giay-typing-performance"
    }

    fn on_event(&mut self, event: &mut PluginEvent, _handle: PluginHandle) {
        if !self.probe.is_recording() {
            return;
        }

        let now = Instant::now();
        match event {
            PluginEvent::KeyboardInput { window, key, is_pressed: true, .. }
                if !is_modifier_key(key) =>
            {
                self.record_interaction(window.id(), now);
            }
            PluginEvent::WindowEvent { window, raw, .. } => match raw {
                WindowEvent::Ime(Ime::Preedit(text, _)) if !text.is_empty() => {
                    self.record_interaction(window.id(), now);
                }
                WindowEvent::Ime(Ime::Commit(_)) => {
                    self.record_interaction(window.id(), now);
                }
                _ => {
                    if is_left_pointer_press(raw) {
                        self.record_interaction(window.id(), now);
                    }
                }
            },
            PluginEvent::StartedMeasuringEvents { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().begin_events(now));
            }
            PluginEvent::FinishedMeasuringEvents { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().finish_events(now));
            }
            PluginEvent::StartedPollingTasks { window } => {
                self.update_frame(window.id(), |metrics| metrics.frame().begin_tasks(now));
            }
            PluginEvent::FinishedPollingTasks { window } => {
                self.update_frame(window.id(), |metrics| metrics.frame().finish_tasks(now));
            }
            PluginEvent::StartedUpdatingTree { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().begin_tree(now));
            }
            PluginEvent::FinishedUpdatingTree { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().finish_tree(now));
            }
            PluginEvent::StartedMeasuringLayout { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().begin_layout(now));
            }
            PluginEvent::FinishedMeasuringLayout { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().finish_layout(now));
            }
            PluginEvent::BeforeRender { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().before_render(now));
            }
            PluginEvent::AfterRender { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().finish_render(now));
            }
            PluginEvent::BeforePresenting { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.frame().before_presenting(now));
            }
            PluginEvent::AfterPresenting { window, .. } => {
                self.update_frame(window.id(), |metrics| metrics.after_presenting(now));
            }
            PluginEvent::WindowClosed { window, .. } => {
                self.probe.window_closed(window.id());
            }
            _ => {}
        }
    }
}

impl PerformancePlugin {
    fn record_interaction(&self, window: WindowId, at: Instant) {
        self.update_frame(window, |metrics| metrics.record_interaction(at));
    }

    fn update_frame(
        &self,
        window: WindowId,
        update: impl FnOnce(&mut super::metrics::TypingMetrics),
    ) {
        self.probe.update_active_metrics(window, update);
    }
}

fn is_left_pointer_press(raw: &WindowEvent) -> bool {
    matches!(
        raw,
        WindowEvent::PointerButton {
            state: ElementState::Pressed,
            button,
            ..
        } if button.clone().mouse_button() == Some(MouseButton::Left)
    )
}

/// Whether `key` is a modifier that does not start a text interaction.
fn is_modifier_key(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            NamedKey::Alt
                | NamedKey::AltGraph
                | NamedKey::CapsLock
                | NamedKey::Control
                | NamedKey::Fn
                | NamedKey::FnLock
                | NamedKey::Meta
                | NamedKey::NumLock
                | NamedKey::ScrollLock
                | NamedKey::Shift
                | NamedKey::Symbol
                | NamedKey::SymbolLock
        )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_keys_are_rejected() {
        for key in [
            Key::Named(NamedKey::Shift),
            Key::Named(NamedKey::Control),
            Key::Named(NamedKey::Alt),
            Key::Named(NamedKey::Meta),
        ] {
            assert!(is_modifier_key(&key), "{key:?}");
        }
        assert!(!is_modifier_key(&Key::Character("a".into())));
        assert!(!is_modifier_key(&Key::Named(NamedKey::Backspace)));
    }
}
