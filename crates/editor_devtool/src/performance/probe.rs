//! Shared handle between the Freya plugin and the Performance tab.

use std::{cell::RefCell, fmt, rc::Rc};

use freya::{
    prelude::{Platform, WinitPlatformExt},
    winit::window::WindowId,
};

use super::metrics::{PerformanceSnapshot, TypingMetrics};

/// Shared handle the plugin writes and the devtool reads.
///
/// The probe holds single-threaded shared state because the winit plugin and
/// the devtool window live on the same UI thread.
#[derive(Clone)]
pub struct PerformanceProbe {
    state: Rc<RefCell<ProbeState>>,
}

impl fmt::Debug for PerformanceProbe {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PerformanceProbe").finish_non_exhaustive()
    }
}

impl PartialEq for PerformanceProbe {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.state, &other.state)
    }
}

impl Default for PerformanceProbe {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Default)]
struct ProbeState {
    editor_window: Option<WindowId>,
    recording: bool,
    metrics: TypingMetrics,
}

impl PerformanceProbe {
    /// A probe whose recording is stopped.
    pub fn new() -> Self {
        Self { state: Rc::new(RefCell::new(ProbeState::default())) }
    }
}

impl PerformanceProbe {
    /// Records the current window id as the editor window to measure.
    pub fn track_current_window(&self) {
        self.set_editor_window(Platform::window_id());
    }
}

impl PerformanceProbe {
    pub(crate) fn is_recording(&self) -> bool {
        self.state.borrow().recording
    }

    pub(crate) fn set_editor_window(&self, window: WindowId) {
        self.state.borrow_mut().editor_window = Some(window);
    }

    pub(crate) fn snapshot(&self) -> PerformanceSnapshot {
        self.state.borrow().metrics.snapshot()
    }

    pub(crate) fn start_recording(&self) {
        let mut state = self.state.borrow_mut();
        state.metrics.clear();
        state.recording = true;
    }

    pub(crate) fn stop_recording(&self) {
        let mut state = self.state.borrow_mut();
        state.recording = false;
        state.metrics.clear();
    }

    pub(crate) fn update_active_metrics(
        &self,
        window: WindowId,
        update: impl FnOnce(&mut TypingMetrics),
    ) {
        let mut state = self.state.borrow_mut();
        if state.recording && state.editor_window == Some(window) {
            update(&mut state.metrics);
        }
    }
}

impl PerformanceProbe {
    pub(super) fn window_closed(&self, window: WindowId) {
        let mut state = self.state.borrow_mut();
        if state.editor_window == Some(window) {
            state.editor_window = None;
            state.recording = false;
            state.metrics.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    const EDITOR: WindowId = WindowId::from_raw(1);

    fn other_window() -> WindowId {
        WindowId::from_raw(2)
    }

    fn at(base: Instant, ms: u64) -> Instant {
        base + Duration::from_millis(ms)
    }

    fn recording_probe() -> PerformanceProbe {
        let probe = PerformanceProbe::new();
        probe.set_editor_window(EDITOR);
        probe.start_recording();
        probe
    }

    #[test]
    fn active_metrics_only_accept_the_editor_window_while_recording() {
        let base = Instant::now();
        let probe = recording_probe();
        probe.update_active_metrics(EDITOR, |metrics| {
            metrics.record_interaction(at(base, 0));
            metrics.frame().before_render(at(base, 2));
            metrics.after_presenting(at(base, 8));
        });
        probe.update_active_metrics(other_window(), |_| {
            panic!("the devtool window must not feed metrics");
        });

        let inp = probe.snapshot().inp.expect("accepted interaction");
        assert_eq!(inp.count, 1);
        assert_eq!(inp.latest_ms, 8.0);
    }

    #[test]
    fn recording_starts_empty_and_stops_clearing_state() {
        let base = Instant::now();
        let probe = PerformanceProbe::new();
        probe.set_editor_window(EDITOR);
        probe.update_active_metrics(EDITOR, |metrics| metrics.record_interaction(at(base, 0)));
        assert_eq!(probe.snapshot().inp, None);

        probe.start_recording();
        probe.update_active_metrics(EDITOR, |metrics| {
            metrics.record_interaction(at(base, 0));
            metrics.frame().before_render(at(base, 1));
            metrics.after_presenting(at(base, 5));
        });
        assert!(probe.snapshot().inp.is_some());

        probe.stop_recording();
        assert_eq!(probe.snapshot().inp, None);
        probe.update_active_metrics(EDITOR, |metrics| metrics.record_interaction(at(base, 20)));
        assert_eq!(probe.snapshot().inp, None);
    }

    #[test]
    fn closing_the_editor_window_clears_and_stops_recording() {
        let base = Instant::now();
        let probe = recording_probe();
        probe.update_active_metrics(EDITOR, |metrics| {
            metrics.record_interaction(at(base, 0));
            metrics.frame().before_render(at(base, 1));
            metrics.after_presenting(at(base, 5));
        });
        probe.window_closed(EDITOR);

        assert!(!probe.is_recording());
        assert_eq!(probe.snapshot().inp, None);
        probe.update_active_metrics(EDITOR, |_| panic!("closed window must not record"));
    }
}
