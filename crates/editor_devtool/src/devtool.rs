//! The devtool window: a read-only view of the editor state beside the editor.

use editor::Editor;
use freya::{code_editor::CodeEditorThemeExt, prelude::*};
use theme::theme_for;

use crate::{
    editor_tab::EditorTab, performance::PerformanceProbe, performance_tab::PerformanceTab,
    ui::TabButton,
};

/// The devtool window theme, with the code editor theme keys registered.
fn devtool_theme(preferred: PreferredTheme) -> Theme {
    let theme = theme_for(preferred);
    match preferred {
        PreferredTheme::Dark => theme.with_dark_code_editor(),
        PreferredTheme::Light => theme.with_light_code_editor(),
    }
}

/// Provide the devtool window theme and follow the platform preference.
fn use_load_theme() -> State<Theme> {
    let preferred = Platform::get().current_window().preferred_theme;
    let mut theme = use_init_theme(|| devtool_theme(*preferred.peek()));

    use_side_effect(move || {
        let next = devtool_theme(*preferred.read());
        if theme.peek().name != next.name {
            *theme.write() = next;
        }
    });

    theme
}

/// The tab selected in the devtool window.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DevtoolTab {
    Editor,
    Performance,
}

impl DevtoolTab {
    fn label(self) -> &'static str {
        match self {
            Self::Editor => "Editor",
            Self::Performance => "Performance",
        }
    }
}

/// The standalone window showing the editor state.
#[derive(PartialEq)]
pub struct DevtoolWindow {
    editor: State<Editor>,
    performance: PerformanceProbe,
    key: DiffKey,
}

impl DevtoolWindow {
    /// The devtool window observing `editor` and `performance`.
    pub fn new(editor: State<Editor>, performance: PerformanceProbe) -> Self {
        Self { editor, performance, key: DiffKey::None }
    }
}

impl KeyExt for DevtoolWindow {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for DevtoolWindow {
    fn render(&self) -> impl IntoElement {
        let theme = use_load_theme();
        let theme = theme.read();
        let tab = use_state(|| DevtoolTab::Editor);

        let recording_probe = self.performance.clone();
        use_hook(move || recording_probe.start_recording());
        let stopping_probe = self.performance.clone();
        use_drop(move || stopping_probe.stop_recording());

        let active = *tab.read();

        let on_editor_tab = {
            let mut tab = tab;
            EventHandler::new(move |()| tab.set(DevtoolTab::Editor))
        };
        let on_performance_tab = {
            let mut tab = tab;
            EventHandler::new(move |()| tab.set(DevtoolTab::Performance))
        };

        let content = match active {
            DevtoolTab::Editor => EditorTab::new(self.editor).into_element(),
            DevtoolTab::Performance => PerformanceTab::new(self.performance.clone()).into_element(),
        };

        rect()
            .expanded()
            .vertical()
            .padding(16.)
            .spacing(10.)
            .font_size(12.)
            .color(theme.color(ColorRole::TextPrimary))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .spacing(6.)
                    .child(
                        TabButton::new(
                            DevtoolTab::Editor.label(),
                            active == DevtoolTab::Editor,
                            on_editor_tab,
                        )
                        .key(DevtoolTab::Editor.label()),
                    )
                    .child(
                        TabButton::new(
                            DevtoolTab::Performance.label(),
                            active == DevtoolTab::Performance,
                            on_performance_tab,
                        )
                        .key(DevtoolTab::Performance.label()),
                    ),
            )
            .child(rect().width(Size::fill()).height(Size::flex(1.)).child(content))
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

#[cfg(test)]
mod tests;
