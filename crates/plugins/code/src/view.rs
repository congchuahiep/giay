//! The code block's view: its text, frame, language trigger and language
//! popup.

use editor::{BlockId, Editor};
use freya::prelude::*;
use keymap::use_hotkey;
use ui_behaviours::{Popup, PopupAlign, use_listbox, use_popup};

use crate::{CodeColor, LANGUAGE, hotkeys::OPEN_LANGUAGE_PICKER, lang, theme};

/// The code block component: the frame, the language trigger and the
/// language popup.
#[derive(PartialEq)]
pub(super) struct CodeView {
    id: BlockId,
    state: State<Editor>,
    language: String,
    text: Element,
    is_caret_focused: bool,
}

impl CodeView {
    pub(super) fn new(
        id: BlockId,
        state: State<Editor>,
        language: String,
        text: Element,
        is_caret_focused: bool,
    ) -> Self {
        Self { id, state, language, text, is_caret_focused }
    }
}

impl Component for CodeView {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let surface: Color = theme::color(&theme, CodeColor::Background)
            .unwrap_or_else(|| theme.color(ColorRole::SurfacePrimary));
        let chip = theme.color(ColorRole::SurfaceSecondary);
        let border = theme.color(ColorRole::Border);
        let text_color = theme.color(ColorRole::TextPrimary);
        let highlight = theme.color(ColorRole::TextHighlight);
        let primary = theme.color(ColorRole::Primary);
        let state = self.state;
        let block_id = self.id;
        let current = self.language.clone();
        let popup = use_popup().with_focus().with_align(PopupAlign::End);
        let listbox = use_listbox(lang::NAMES.len());
        let selected_index = lang::NAMES.iter().position(|name| *name == current).unwrap_or(0);
        let popup_open = popup.is_open();
        use_side_effect_with_deps(&popup_open, move |open| {
            if *open {
                listbox.focus(Some(selected_index));
            }
        });
        use_hotkey(&OPEN_LANGUAGE_PICKER, move || popup.open(), self.is_caret_focused);

        let on_confirm = move |event: Event<KeyboardEventData>| {
            if event.key != Key::Named(NamedKey::Enter) || !event.modifiers.is_empty() {
                return;
            }
            let Some(language) =
                listbox.highlighted().and_then(|index| lang::NAMES.get(index).copied())
            else {
                return;
            };
            event.prevent_default();
            apply_language(state, block_id, language, popup);
        };
        let highlighted = listbox.highlighted();
        let trigger = popup.trigger(
            rect()
                .cursor(CursorIcon::Pointer)
                .padding(Gaps::new(4., 8., 4., 8.))
                .corner_radius(6.)
                .background(chip)
                .border(Border::new().fill(border).width(1.))
                .color(text_color)
                .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                .on_pointer_down(|event: Event<PointerEventData>| event.stop_propagation())
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    popup.toggle();
                })
                .child(label().font_size(12.).text(current.clone())),
        );
        let rows = lang::NAMES.iter().enumerate().map(|(index, name)| {
            let language = *name;
            let selected = language == current.as_str();
            rect()
                .width(Size::fill())
                .padding(Gaps::new(6., 10., 6., 10.))
                .corner_radius(6.)
                .cursor(CursorIcon::Pointer)
                .background(if highlighted == Some(index) || selected {
                    highlight
                } else {
                    Color::TRANSPARENT
                })
                .border(if selected {
                    Border::new().fill(primary).width(1.)
                } else {
                    Border::new().width(0.)
                })
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    apply_language(state, block_id, language, popup);
                })
                .child(label().font_size(13.).text(language.to_string()))
        });
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
        let panel = popup.panel(
            listbox.attach(
                rect()
                    .width(Size::px(140.))
                    .padding(6.)
                    .vertical()
                    .spacing(2.)
                    .background(chip)
                    .corner_radius(10.)
                    .border(Border::new().fill(border).width(1.))
                    .color(text_color)
                    .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                    .on_pointer_down(|event: Event<PointerEventData>| event.stop_propagation())
                    .on_press(|event: Event<PressEventData>| event.stop_propagation())
                    .on_key_down(on_confirm)
                    .children(rows),
            ),
            bounds,
        );

        rect()
            .width(Size::fill())
            .padding(Gaps::new(32., 20., 32., 20.))
            .background(surface)
            .corner_radius(8.)
            .spacing(8.)
            .border(Border::new().fill(border).width(1.))
            .child(
                rect()
                    .position(Position::new_absolute().top(-28.).right(-16.))
                    .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                    .child(trigger),
            )
            .child(self.text.clone())
            .maybe_child(panel)
    }
}

/// Sets `language` on `block_id` and closes `popup`.
fn apply_language(state: State<Editor>, block_id: BlockId, language: &str, popup: Popup) {
    let attrs = {
        let state = state.read();
        state
            .document()
            .block(block_id)
            .map(|block| block.attrs().clone().with_text(LANGUAGE, language))
    };
    if let Some(attrs) = attrs {
        let mut state = state;
        let mut state = state.write();
        let mut tx = state.transaction();
        tx.set_block_attrs(block_id, attrs);
    }
    popup.close();
}
