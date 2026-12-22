//! Typing interaction and editor frame metrics for the Performance tab.

mod metrics;
mod plugin;
mod probe;

pub(crate) use metrics::{FRAME_CAPACITY, INTERACTION_CAPACITY, PerformanceSnapshot};
pub use plugin::PerformancePlugin;
pub use probe::PerformanceProbe;
