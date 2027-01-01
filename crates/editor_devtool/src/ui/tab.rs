//! A tab button for switching between sections.

use freya::prelude::*;
use theme::{ThemeColor, use_theme};

/// A tab button showing selected styling and reporting when it is pressed.
#[derive(PartialEq)]
pub(crate) struct TabButton {
    label: String,
    selected: bool,
    on_press: EventHandler<()>,
    key: DiffKey,
}

impl TabButton {
    /// A tab button labelled `label` with its selected state and press
    /// callback.
    pub(crate) fn new(
        label: impl Into<String>,
        selected: bool,
        on_press: impl Into<EventHandler<()>>,
    ) -> Self {
        Self { label: label.into(), selected, on_press: on_press.into(), key: DiffKey::None }
    }
}

impl KeyExt for TabButton {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for TabButton {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let selected = self.selected;
        let (surface, active_surface, border, text, muted) = {
            let theme = theme.read();
            (
                theme.color(ThemeColor::BgHover),
                theme.color(ThemeColor::BgSelected),
                theme.color(ThemeColor::Border),
                theme.color(ThemeColor::Text),
                theme.color(ThemeColor::TextSecondary),
            )
        };
        let on_press = self.on_press.clone();
        let on_press = move |_: Event<PressEventData>| on_press.call(());

        rect()
            .padding(Gaps::new(5., 12., 5., 12.))
            .corner_radius(6.)
            .background(if selected { active_surface } else { surface })
            .border(Border::new().fill(border).width(1.))
            .on_press(on_press)
            .child(
                label()
                    .font_weight(if selected { FontWeight::BOLD } else { FontWeight::NORMAL })
                    .color(if selected { text } else { muted })
                    .text(self.label.clone()),
            )
            .into_element()
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
