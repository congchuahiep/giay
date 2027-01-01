//! The devtool window: a read-only view of the editor state beside the editor.

mod devtool;
mod editor_tab;
pub mod hotkeys;
mod json_viewer;
mod performance;
mod performance_tab;
mod shortcut;
mod ui;

pub use devtool::{DevtoolWindow, ThemePalette};
pub use performance::{PerformancePlugin, PerformanceProbe};
pub use shortcut::{DevtoolWindowHandle, use_devtool_window};
