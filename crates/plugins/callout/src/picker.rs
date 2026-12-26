//! The icon picker a callout draws on the left.

use editor::{Block, BlockAttrs, BlockId, Editor};
use freya::prelude::*;
use ui::Select as Picker;

use crate::{ICON, ICONS, icon_of};

/// The icon picker: the icon the callout draws, and the icons it can choose.
pub(super) fn icon_picker(block: &Block, state: State<Editor>) -> Element {
    let active = icon_of(block);
    let attrs = block.attrs().clone();
    let id = block.id();
    let trigger = Element::from(label().font_size(18.).text(active.to_string()));
    let choices = rect().horizontal().spacing(2.).children(ICONS.iter().copied().map(|icon| {
        let next = attrs.clone().with_text(ICON, icon);

        Element::from(IconOption {
            icon,
            selected: icon == active,
            on_press: applies(state, id, next).into(),
        })
    }));

    Element::from(Picker::new(trigger).child(choices))
}

/// One icon in the picker panel.
#[derive(PartialEq)]
struct IconOption {
    icon: &'static str,
    selected: bool,
    on_press: EventHandler<Event<PressEventData>>,
}

impl Component for IconOption {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let mut hovering = use_state(|| false);

        let background = if self.selected {
            theme.color(ColorRole::Active)
        } else if hovering() {
            theme.color(ColorRole::SurfaceSecondary)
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
            .width(Size::px(30.))
            .height(Size::px(30.))
            .center()
            .corner_radius(6.)
            .background(background)
            .border(border)
            .on_pointer_enter(move |_| hovering.set_if_modified(true))
            .on_pointer_leave(move |_| hovering.set_if_modified(false))
            .on_press(move |event: Event<PressEventData>| on_press.call(event))
            .child(label().font_size(18.).text(self.icon.to_string()))
            .into_element()
    }
}

/// The press handler that stores `attrs` on `id` and puts the focus back in the
/// block.
fn applies(state: State<Editor>, id: BlockId, attrs: BlockAttrs) -> impl Fn(Event<PressEventData>) {
    move |_: Event<PressEventData>| {
        let mut state = state;
        let mut editor = state.write();
        {
            let mut tx = editor.transaction();
            tx.set_block_attrs(id, attrs.clone());
        }
        editor.refocus_at_selection();
    }
}
