//! The devtool window: a read-only view of the editor state beside the editor.

use editor::Editor;
use freya::{
    code_editor::CodeEditorThemeExt,
    components::{
        Theme as FreyaTheme, dark_theme as freya_dark_theme, light_theme as freya_light_theme,
        use_init_theme as use_init_freya_theme,
    },
    prelude::*,
};
use theme::{Theme, ThemeColor, use_init_theme};

use crate::{
    editor_tab::EditorTab, performance::PerformanceProbe, performance_tab::PerformanceTab,
    ui::TabButton,
};

/// Builds the theme a devtool window uses for `preferred`.
pub type ThemePalette = fn(PreferredTheme) -> Theme;

/// The Freya theme the built-in code editor reads, with its theme keys registered.
fn freya_theme_for(preferred: PreferredTheme) -> FreyaTheme {
    match preferred {
        PreferredTheme::Dark => freya_dark_theme().with_dark_code_editor(),
        PreferredTheme::Light => freya_light_theme().with_light_code_editor(),
    }
}

/// Provides the devtool window theme and follows the platform preference.
fn use_load_theme(theme_for: ThemePalette) -> State<Theme> {
    let preferred = Platform::get().current_window().preferred_theme;
    let mut theme = use_init_theme(|| theme_for(*preferred.peek()));
    let mut freya_theme = use_init_freya_theme(|| freya_theme_for(*preferred.peek()));

    use_side_effect(move || {
        let preference = *preferred.read();
        let next = theme_for(preference);
        if theme.peek().mode() != next.mode() {
            *theme.write() = next;
            *freya_theme.write() = freya_theme_for(preference);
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
pub struct DevtoolWindow {
    editor: State<Editor>,
    performance: PerformanceProbe,
    theme_for: ThemePalette,
    key: DiffKey,
}

impl DevtoolWindow {
    /// The devtool window observing `editor` and `performance`.
    pub fn new(
        editor: State<Editor>,
        performance: PerformanceProbe,
        theme_for: ThemePalette,
    ) -> Self {
        Self { editor, performance, theme_for, key: DiffKey::None }
    }
}

impl KeyExt for DevtoolWindow {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl PartialEq for DevtoolWindow {
    fn eq(&self, other: &Self) -> bool {
        self.editor == other.editor
            && self.performance == other.performance
            && std::ptr::fn_addr_eq(self.theme_for, other.theme_for)
            && self.key == other.key
    }
}

impl Component for DevtoolWindow {
    fn render(&self) -> impl IntoElement {
        let theme = use_load_theme(self.theme_for);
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
            .color(theme.color(ThemeColor::Text))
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
