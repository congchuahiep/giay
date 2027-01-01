//! The overlay that lists the slash items matching the current query.

use std::{cell::RefCell, rc::Rc};

use editor::Editor;
use freya::prelude::*;
use plugin_utils::QueryAtCaret;
use theme::{ThemeColor, use_theme};
use ui_behaviours::{
    AttachExt, Popup, Scroll, ScrollPadding, use_hover, use_listbox, use_popup, use_scroll,
    use_scroll_reveal,
};

use super::{Controls, SlashAction, SlashItem, choose, matching};

/// Number of rows PageUp and PageDown move by in the menu.
const PAGE_ROWS: usize = 8;

/// The monospace family the platform is most likely to have.
pub(crate) const MONO_FAMILY: &str = if cfg!(target_os = "windows") {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

/// The overlay list of slash commands drawn at the caret.
pub struct SlashMenu {
    editor: State<Editor>,
    items: Rc<Vec<SlashItem>>,
    query: QueryAtCaret,
    anchor: Area,
    controls: Rc<RefCell<Option<Controls>>>,
}

impl SlashMenu {
    pub(super) fn new(
        editor: State<Editor>,
        items: Rc<Vec<SlashItem>>,
        query: QueryAtCaret,
        anchor: Area,
        controls: Rc<RefCell<Option<Controls>>>,
    ) -> Self {
        Self { editor, items, query, anchor, controls }
    }
}

impl PartialEq for SlashMenu {
    fn eq(&self, other: &Self) -> bool {
        self.editor == other.editor
            && Rc::ptr_eq(&self.items, &other.items)
            && self.query == other.query
            && self.anchor == other.anchor
            && Rc::ptr_eq(&self.controls, &other.controls)
    }
}

impl Component for SlashMenu {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let popup = use_popup().with_anchor(self.anchor);
        let items = &*self.items;
        let matches = matching(items, &self.query.text);
        let listbox = use_listbox(matches.len()).with_page_size(PAGE_ROWS);
        let scroll =
            use_scroll().with_auto_hide(0.).with_scrollbar_track(false).with_scrollbar_flush(true);
        let controls = Controls { listbox, popup };
        let slot = self.controls.clone();
        use_side_effect_with_deps(&controls, move |controls| {
            *slot.borrow_mut() = Some(*controls);
        });
        let slot = self.controls.clone();
        use_drop(move || {
            slot.borrow_mut().take();
        });

        let query_key = (self.query.block, self.query.text.clone());
        use_side_effect_with_deps(&query_key, move |_| {
            popup.open();
            listbox.focus(Some(0));
        });

        let active = listbox.highlighted();
        let rows = matches
            .iter()
            .enumerate()
            .map(|(position, index)| {
                let item = &items[*index];
                SlashRow {
                    editor: self.editor,
                    query: self.query.clone(),
                    title: item.title,
                    shortcut: item.shortcut,
                    icon: item.icon.clone(),
                    action: item.action.clone(),
                    highlighted: active == Some(position),
                    scroll,
                    key: DiffKey::None,
                }
                .key(item.title)
            })
            .collect::<Vec<_>>();

        rect().width(Size::px(0.)).height(Size::px(0.)).maybe_child(
            popup.panel(
                rect()
                    .width(Size::px(300.))
                    .padding(6.)
                    .corner_radius(10.)
                    .background(theme.color(ThemeColor::BgPopup))
                    .border(Border::new().fill(theme.color(ThemeColor::Border)).width(1.))
                    .color(theme.color(ThemeColor::Text))
                    .child(
                        scroll.viewport(
                            rect().width(Size::fill()).max_height(Size::px(260.)).child(
                                scroll.content(
                                    rect()
                                        .width(Size::fill())
                                        .vertical()
                                        .spacing(2.)
                                        .children(rows)
                                        .maybe_child(matches.is_empty().then(|| {
                                            rect()
                                                .padding(Gaps::new(6., 8., 6., 8.))
                                                .color(theme.color(ThemeColor::TextSecondary))
                                                .child("Không có lệnh phù hợp")
                                        })),
                                ),
                            ),
                        ),
                    ),
                Popup::window_bounds(*Platform::get().current_window().root_size.read()),
            ),
        )
    }
}

/// One command row in the slash menu.
#[derive(PartialEq)]
struct SlashRow {
    editor: State<Editor>,
    query: QueryAtCaret,
    title: &'static str,
    shortcut: Option<&'static str>,
    icon: Element,
    action: SlashAction,
    highlighted: bool,
    scroll: Scroll,
    key: DiffKey,
}

impl KeyExt for SlashRow {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for SlashRow {
    fn render(&self) -> impl IntoElement {
        let hover = use_hover();
        let theme = use_theme();
        let theme = theme.read();
        let reveal = use_scroll_reveal(self.scroll, self.highlighted, ScrollPadding::all(8.));
        let on_press = {
            let mut editor = self.editor;
            let query = self.query.clone();
            let action = self.action.clone();
            EventHandler::new(move |event: Event<PressEventData>| {
                event.stop_propagation();
                let mut state = editor.write();
                choose(&mut state, &query, action.clone());
            })
        };
        let background = if self.highlighted {
            theme.color(ThemeColor::BgSelected)
        } else if hover.is_hovered() {
            theme.color(ThemeColor::BgHover)
        } else {
            Color::TRANSPARENT
        };
        let text_color = theme.color(ThemeColor::Text);
        let muted_color = theme.color(ThemeColor::TextMuted);

        rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(8.)
            .padding(Gaps::new(6., 8., 6., 8.))
            .corner_radius(6.)
            .cursor(CursorIcon::Pointer)
            .background(background)
            .on_press(move |event| on_press.call(event))
            .child(self.icon.clone())
            .child(label().text(self.title).font_size(14.).color(text_color))
            .child(rect().width(Size::flex(1.)))
            .maybe_child(self.shortcut.map(|shortcut| {
                label().font_family(MONO_FAMILY).font_size(12.).color(muted_color).text(shortcut)
            }))
            .attach(hover)
            .attach(reveal)
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
