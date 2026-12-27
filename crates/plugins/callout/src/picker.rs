//! The icon picker a callout draws on the left.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use editor::{BlockAttrs, BlockId, Editor, Key, Modifiers, NamedKey};
use freya::prelude::*;
use ui_behaviours::{Gridbox, Popup, use_gridbox, use_popup};

use crate::{DEFAULT_ICON, ICON, ICONS, icon_of};

/// The number of equal columns in the icon grid.
const COLUMNS: usize = 6;

/// The width and height of one square icon cell, in pixels.
const CELL_SIZE: f32 = 32.;

/// The space between two icon cells, in pixels.
const CELL_GAP: f32 = 2.;

/// The padding inside the picker panel, in pixels.
const PANEL_PADDING: f32 = 6.;

/// The width and height of the icon box, in pixels.
const ICON_BOX_SIZE: f32 = 24.;

/// The width of the picker panel, in pixels: six 32px cells, five 2px gaps
/// and 6px padding on each side.
const PANEL_WIDTH: f32 = 214.;

/// The picker handles of the mounted callout blocks.
pub(super) type Pickers = Rc<RefCell<HashMap<BlockId, Controls>>>;

/// The gridbox and popup handles of one mounted picker.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Controls {
    gridbox: Gridbox,
    popup: Popup,
}

/// An empty map of callout picker handles.
pub(super) fn new_pickers() -> Pickers {
    Rc::new(RefCell::new(HashMap::new()))
}

/// The icon picker: the icon the callout draws, and the icons it can choose.
pub(super) fn icon_picker(block_id: BlockId, state: State<Editor>, pickers: Pickers) -> Element {
    Element::from(IconPicker { block_id, state, pickers })
}

/// The key handler that opens the picker or moves and chooses inside it.
pub(super) fn icon_picker_on_key(
    pickers: &Pickers,
    editor: &mut Editor,
    key: &Key,
    modifiers: Modifiers,
) -> bool {
    let block_id = editor.caret().block_id;
    let controls = pickers.borrow().get(&block_id).copied();
    let Some(controls) = controls else {
        return false;
    };

    if controls.popup.is_open() {
        if controls.popup.on_key(key) {
            return true;
        }
        if controls.gridbox.on_key(key, &modifiers) {
            return true;
        }
        if *key == Key::Named(NamedKey::Enter) && modifiers.is_empty() {
            return choose(editor, block_id, controls);
        }
        return false;
    }

    if !is_shortcut(key, modifiers) {
        return false;
    }
    let active = editor.document().block(block_id).map_or(DEFAULT_ICON, icon_of);
    let index = ICONS.iter().position(|icon| *icon == active);
    controls.gridbox.focus(index);
    controls.popup.open();
    true
}

/// The icon picker component for one callout block.
struct IconPicker {
    block_id: BlockId,
    state: State<Editor>,
    pickers: Pickers,
}

impl PartialEq for IconPicker {
    fn eq(&self, other: &Self) -> bool {
        self.block_id == other.block_id
            && self.state == other.state
            && Rc::ptr_eq(&self.pickers, &other.pickers)
    }
}

impl Component for IconPicker {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let (active, attrs) = {
            let state = self.state.read();
            let block = state.document().block(self.block_id);
            let active = block.map_or(DEFAULT_ICON, icon_of);
            let attrs = block.map_or_else(BlockAttrs::default, |block| block.attrs().clone());
            (active, attrs)
        };
        let popup = use_popup();
        let gridbox = use_gridbox(ICONS.len(), COLUMNS);
        let controls = Controls { gridbox, popup };
        let pickers = self.pickers.clone();
        let block_id = self.block_id;
        use_side_effect_with_deps(&controls, move |controls| {
            pickers.borrow_mut().insert(block_id, *controls);
        });
        let pickers = self.pickers.clone();
        use_drop(move || {
            pickers.borrow_mut().remove(&block_id);
        });

        let active_index = ICONS.iter().position(|icon| *icon == active).unwrap_or(0);
        let trigger = popup.trigger(
            rect()
                .width(Size::px(ICON_BOX_SIZE))
                .height(Size::px(ICON_BOX_SIZE))
                .center()
                .cursor(CursorIcon::Pointer)
                .corner_radius(6.)
                .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    let opening = !popup.is_open();
                    popup.toggle();
                    if opening {
                        gridbox.focus(Some(active_index));
                    }
                })
                .child(label().font_size(18.).text(active)),
        );
        let highlighted = gridbox.highlighted();
        let rows = ICONS.chunks(COLUMNS).enumerate().map(|(row_index, icons)| {
            rect().horizontal().spacing(CELL_GAP).children(icons.iter().enumerate().map(
                |(column, icon)| {
                    let index = row_index * COLUMNS + column;
                    let next = attrs.clone().with_text(ICON, *icon);
                    let on_press = applies(self.state, self.block_id, next, popup);

                    Element::from(IconOption {
                        icon,
                        selected: *icon == active,
                        highlighted: highlighted == Some(index),
                        on_press: on_press.into(),
                    })
                },
            ))
        });
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
        let panel = popup.panel(
            rect()
                .width(Size::px(PANEL_WIDTH))
                .padding(Gaps::new_all(PANEL_PADDING))
                .vertical()
                .spacing(CELL_GAP)
                .cursor(CursorIcon::Pointer)
                .background(theme.color(ColorRole::SurfaceSecondary))
                .corner_radius(10.)
                .border(Border::new().fill(theme.color(ColorRole::Border)).width(1.))
                .color(theme.color(ColorRole::TextPrimary))
                .on_mouse_down(|event: Event<MouseEventData>| event.stop_propagation())
                .on_press(|event: Event<PressEventData>| event.stop_propagation())
                .children(rows),
            bounds,
        );

        rect().child(trigger).maybe_child(panel)
    }
}

/// One icon in the picker panel.
#[derive(PartialEq)]
struct IconOption {
    icon: &'static str,
    selected: bool,
    highlighted: bool,
    on_press: EventHandler<Event<PressEventData>>,
}

impl Component for IconOption {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let mut hovering = use_state(|| false);

        let background = if self.highlighted || self.selected {
            theme.color(ColorRole::TextHighlight)
        } else if hovering() {
            theme.color(ColorRole::SurfacePrimary)
        } else {
            Color::TRANSPARENT
        };
        let border = if self.selected {
            Border::new().fill(theme.color(ColorRole::Primary)).width(1.)
        } else {
            Border::new().width(0.)
        };
        let on_press = self.on_press.clone();

        rect()
            .width(Size::px(CELL_SIZE))
            .height(Size::px(CELL_SIZE))
            .center()
            .corner_radius(6.)
            .cursor(CursorIcon::Pointer)
            .background(background)
            .border(border)
            .on_pointer_enter(move |_| hovering.set_if_modified(true))
            .on_pointer_leave(move |_| hovering.set_if_modified(false))
            .on_press(move |event: Event<PressEventData>| on_press.call(event))
            .child(label().font_size(18.).text(self.icon.to_string()))
            .into_element()
    }
}

/// Whether `key` and `modifiers` are the shortcut that opens the picker.
fn is_shortcut(key: &Key, modifiers: Modifiers) -> bool {
    *key == Key::Named(NamedKey::Enter)
        && (modifiers.contains(Modifiers::CONTROL) || modifiers.contains(Modifiers::META))
}

/// Applies the icon at the highlighted cell of `controls` to `block_id`.
fn choose(editor: &mut Editor, block_id: BlockId, controls: Controls) -> bool {
    let Some(index) = controls.gridbox.highlighted() else {
        return false;
    };
    let Some(icon) = ICONS.get(index) else {
        return false;
    };
    let Some(attrs) =
        editor.document().block(block_id).map(|block| block.attrs().clone().with_text(ICON, *icon))
    else {
        return false;
    };
    {
        let mut tx = editor.transaction();
        tx.set_block_attrs(block_id, attrs);
    }
    controls.popup.close();
    editor.refocus_at_selection();
    true
}

/// The press handler that stores `attrs` on `id`, closes the picker and puts
/// focus back in the block.
fn applies(
    state: State<Editor>,
    id: BlockId,
    attrs: BlockAttrs,
    popup: Popup,
) -> impl Fn(Event<PressEventData>) {
    move |event: Event<PressEventData>| {
        event.stop_propagation();
        let mut state = state;
        let mut editor = state.write();
        {
            let mut tx = editor.transaction();
            tx.set_block_attrs(id, attrs.clone());
        }
        editor.refocus_at_selection();
        drop(editor);
        popup.close();
    }
}
