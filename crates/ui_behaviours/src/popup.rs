//! A popup: its open state, the trigger and panel it measures, and the slot it
//! goes to inside the window.
//!
//! TODO: support controlled open state (`open`, `default_open`, `on_open_change`).
//! TODO: cap width and height, measure the natural content height, and scroll the
//! panel content.

use freya::prelude::*;

use crate::utils::attach::AttachBehavior;

/// The default space between the trigger and the panel, in pixels.
const DEFAULT_GAP: f32 = 6.;

/// The default space kept between the panel and every bounds edge, in pixels.
const DEFAULT_EDGE: f32 = 8.;

/// The overlay level of a popup backdrop and scroll lock, below its panel.
const UNDERLAY_LAYER: Layer = Layer::OverlayLevel(1);

/// The overlay level of a popup panel, above its backdrop.
const PANEL_LAYER: Layer = Layer::OverlayLevel(2);

/// The top-left corner of a panel, in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Distance from the window's left edge, in pixels.
    pub left: f32,
    /// Distance from the window's top edge, in pixels.
    pub top: f32,
}

/// How a panel lines up horizontally with its trigger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PopupAlign {
    /// The panel's left edge lines up with the trigger's left edge.
    #[default]
    Start,
    /// The panel is centered under the trigger.
    Center,
    /// The panel's right edge lines up with the trigger's right edge.
    End,
}

/// A floating panel opened against a trigger.
#[derive(Clone, Copy, PartialEq)]
pub struct Popup {
    open: State<bool>,
    trigger: State<Option<Area>>,
    panel: State<Option<Area>>,
    restore_target: State<Option<AccessibilityId>>,
    anchor: Option<Area>,
    dismiss_outside: bool,
    backdrop: Option<Color>,
    lock_scroll: bool,
    focus: bool,
    return_focus: Option<AccessibilityId>,
    align: PopupAlign,
    gap: f32,
    edge: f32,
}

impl Popup {
    /// Returns a copy whose panel lines up horizontally with `align`.
    pub fn with_align(mut self, align: PopupAlign) -> Self {
        self.align = align;
        self
    }

    /// Returns a copy anchored to `area` instead of a trigger element.
    ///
    /// The anchor is in window coordinates. An explicit anchor takes
    /// precedence over the area recorded by [`Popup::trigger`].
    pub fn with_anchor(mut self, area: Area) -> Self {
        self.anchor = Some(area);
        self
    }

    /// Returns a copy with the full-window backdrop set to `backdrop`.
    ///
    /// `None` removes the backdrop. A backdrop blocks pointer presses and
    /// wheel events while the popup is open.
    pub fn with_backdrop(mut self, backdrop: impl Into<Option<Color>>) -> Self {
        self.backdrop = backdrop.into();
        self
    }

    /// Returns a copy with outside-press dismissal set to `dismiss_outside`.
    pub fn with_dismiss_outside(mut self, dismiss_outside: bool) -> Self {
        self.dismiss_outside = dismiss_outside;
        self
    }

    /// Returns a copy with the bounds edge inset set to `edge` pixels.
    pub fn with_edge(mut self, edge: f32) -> Self {
        self.edge = edge;
        self
    }

    /// Returns a copy that moves keyboard focus into its panel while open and
    /// returns focus to the node focused before opening when closed.
    pub fn with_focus(mut self) -> Self {
        self.focus = true;
        self
    }

    /// Returns a copy with the trigger-to-panel gap set to `gap` pixels.
    pub fn with_gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    /// Returns a copy with background scroll locking set to `lock_scroll`.
    pub fn with_lock_scroll(mut self, lock_scroll: bool) -> Self {
        self.lock_scroll = lock_scroll;
        self
    }

    /// Returns a copy that returns keyboard focus to `target` when closed,
    /// instead of the node focused before opening.
    ///
    /// `None` falls back to the node focused before opening. The target has no
    /// effect unless the popup takes focus.
    pub fn with_return_focus(mut self, target: impl Into<Option<AccessibilityId>>) -> Self {
        self.return_focus = target.into();
        self
    }
}

impl Popup {
    /// Closes the popup and returns keyboard focus when it took focus.
    pub fn close(&self) {
        if !*self.open.peek() {
            return;
        }
        let mut open = self.open;
        open.set_if_modified(false);
        self.restore_focus();
    }

    /// Whether the popup is open.
    pub fn is_open(&self) -> bool {
        *self.open.read()
    }

    /// Closes an open popup on Escape, and reports whether the key was handled.
    pub fn on_key(&self, key: &Key) -> bool {
        if *key != Key::Named(NamedKey::Escape) || !*self.open.peek() {
            return false;
        }
        self.close();
        true
    }

    /// Opens the popup and records the focus target for closing.
    pub fn open(&self) {
        if *self.open.peek() {
            return;
        }
        self.remember_focus();
        let mut open = self.open;
        open.set_if_modified(true);
    }

    /// Makes `element` the popup panel: measures it, positions it in
    /// `bounds`, hides it until the slot is known, puts it above the backdrop,
    /// blocks background scroll when scroll locking or a backdrop is set, and
    /// closes the popup on an outside press when dismissal is enabled.
    /// Returns `None` while the popup is closed.
    pub fn panel<T>(&self, element: T, bounds: Area) -> Option<T>
    where
        T: AccessibilityExt
            + ChildrenExt
            + ContainerPositionExt
            + EffectExt
            + EventHandlersExt
            + LayerExt,
    {
        if !self.is_open() {
            return None;
        }
        let popup = *self;
        let slot = popup.position(bounds);
        let panel = element
            .position(
                Position::new_global()
                    .left(slot.map_or(0., |slot| slot.left))
                    .top(slot.map_or(0., |slot| slot.top)),
            )
            .opacity(if slot.is_some() { 1. } else { 0. })
            .layer(PANEL_LAYER)
            .on_sized(
                EventHandler::new(move |event: Event<SizedEventData>| {
                    popup.remember_panel(event.area);
                })
                .stacked(),
            );
        let panel = if self.focus {
            let popup = *self;
            panel.a11y_focusable(true).a11y_auto_focus(true).on_key_down(
                EventHandler::new(move |event: Event<KeyboardEventData>| {
                    if popup.on_key(&event.key) {
                        event.prevent_default();
                    }
                    event.stop_propagation();
                })
                .stacked(),
            )
        } else {
            panel
        };
        let panel = if self.lock_scroll || self.backdrop.is_some() {
            panel.on_wheel(
                EventHandler::new(|event: Event<WheelEventData>| {
                    event.stop_propagation();
                })
                .stacked(),
            )
        } else {
            panel
        };
        let panel = match self.backdrop {
            Some(color) => panel.maybe_child(Some(backdrop(color))),
            None => panel,
        };
        let panel = if self.lock_scroll && self.backdrop.is_none() {
            panel.maybe_child(Some(scroll_lock()))
        } else {
            panel
        };
        if !self.dismiss_outside {
            return Some(panel);
        }
        Some(panel.on_global_pointer_up(move |event: Event<PointerEventData>| {
            let point = event.global_location();
            let x = point.x as f32;
            let y = point.y as f32;
            let inside = [popup.anchor, *popup.trigger.peek(), *popup.panel.peek()]
                .into_iter()
                .flatten()
                .any(|area| contains(area, x, y));
            if !inside {
                popup.close();
            }
        }))
    }

    /// The slot the measured panel goes to, or `None` until both the anchor
    /// and the panel have been measured.
    pub fn position(&self, bounds: Area) -> Option<Slot> {
        let trigger = self.anchor.or_else(|| *self.trigger.read())?;
        let panel = (*self.panel.read())?;
        Some(place(trigger, panel.size, bounds, self.gap, self.edge, self.align))
    }

    /// Records the panel area reported by its layout.
    pub fn remember_panel(&self, area: Area) {
        let mut panel = self.panel;
        panel.set_if_modified(Some(area));
    }

    /// Records the trigger area reported by its layout.
    pub fn remember_trigger(&self, area: Area) {
        let mut trigger = self.trigger;
        trigger.set_if_modified(Some(area));
    }

    /// Opens a closed popup and closes an open one.
    pub fn toggle(&self) {
        if *self.open.peek() {
            self.close();
        } else {
            self.open();
        }
    }

    /// Makes `element` the popup trigger by recording its area whenever layout
    /// reports it.
    pub fn trigger<T>(&self, element: T) -> T
    where
        T: EventHandlersExt + LayoutExt,
    {
        self.attach_to(element)
    }

    /// The area of a whole window of `size`, starting at `(0, 0)`.
    pub fn window_bounds(size: Size2D) -> Area {
        Area::new((0., 0.).into(), size)
    }
}

impl<T> AttachBehavior<T> for Popup
where
    T: EventHandlersExt + LayoutExt,
{
    fn attach_to(&self, element: T) -> T {
        let popup = *self;
        element.on_sized(
            EventHandler::new(move |event: Event<SizedEventData>| {
                popup.remember_trigger(event.area);
            })
            .stacked(),
        )
    }
}

impl Popup {
    fn remember_focus(&self) {
        if !self.focus {
            return;
        }
        let current = *Platform::get().current_window().focused_accessibility_id.peek();
        let target = self.return_focus.unwrap_or(current);
        let mut restore_target = self.restore_target;
        restore_target.set_if_modified(Some(target));
    }

    fn restore_focus(&self) {
        let mut restore_target = self.restore_target;
        let target = *restore_target.peek();
        restore_target.set_if_modified(None);
        if let Some(target) = target {
            target.request_focus();
        }
    }
}

/// A popup that starts closed, with no measured trigger or panel, outside
/// dismissal enabled, no backdrop, scroll lock or focus capture, and a
/// 6-pixel gap with an 8-pixel bounds edge inset.
pub fn use_popup() -> Popup {
    Popup {
        open: use_state(|| false),
        trigger: use_state(|| None),
        panel: use_state(|| None),
        restore_target: use_state(|| None),
        anchor: None,
        dismiss_outside: true,
        backdrop: None,
        lock_scroll: false,
        focus: false,
        return_focus: None,
        align: PopupAlign::Start,
        gap: DEFAULT_GAP,
        edge: DEFAULT_EDGE,
    }
}

/// The slot for `panel` against `anchor`, flipped above the anchor when the
/// below side has no room, aligned horizontally with `align`, and clamped
/// inside `bounds` with `gap` from the anchor and `edge` from the bounds.
fn place(
    anchor: Area,
    panel: Size2D,
    bounds: Area,
    gap: f32,
    edge: f32,
    align: PopupAlign,
) -> Slot {
    let top_edge = bounds.origin.y + edge;
    let bottom_edge = bounds.origin.y + bounds.size.height - edge;
    let below = anchor.origin.y + anchor.size.height + gap;
    let above = anchor.origin.y - gap - panel.height;
    let room_below = bottom_edge - below;
    let room_above = anchor.origin.y - gap - top_edge;

    let top = if room_below >= panel.height {
        below
    } else if room_above >= panel.height {
        above
    } else if room_below >= room_above {
        below
    } else {
        above
    };
    let left = match align {
        PopupAlign::Start => anchor.origin.x,
        PopupAlign::Center => anchor.origin.x + (anchor.size.width - panel.width) / 2.,
        PopupAlign::End => anchor.origin.x + anchor.size.width - panel.width,
    };

    Slot {
        left: keep_inside(left, bounds.origin.x, bounds.size.width, panel.width, edge),
        top: keep_inside(top, bounds.origin.y, bounds.size.height, panel.height, edge),
    }
}

/// `value`, moved so a panel of `size` stays `edge` pixels inside `bounds`.
fn keep_inside(value: f32, origin: f32, extent: f32, size: f32, edge: f32) -> f32 {
    let edge = origin + edge;
    let latest = (origin + extent - size - edge).max(edge);
    value.clamp(edge, latest)
}

/// The full-window blocking backdrop in `color`.
fn backdrop(color: Color) -> Element {
    rect()
        .position(Position::new_global().left(0.).top(0.))
        .width(Size::window_percent(100.))
        .height(Size::window_percent(100.))
        .layer(UNDERLAY_LAYER)
        .background(color)
        .on_press(|event: Event<PressEventData>| {
            event.stop_propagation();
        })
        .on_wheel(|event: Event<WheelEventData>| {
            event.stop_propagation();
        })
        .into_element()
}

/// The full-window transparent wheel blocker mounted while a popup locks scroll.
/// Pointers pass through because it has no pointer handler and no background.
fn scroll_lock() -> Element {
    rect()
        .position(Position::new_global().left(0.).top(0.))
        .width(Size::window_percent(100.))
        .height(Size::window_percent(100.))
        .layer(UNDERLAY_LAYER)
        .on_wheel(|event: Event<WheelEventData>| {
            event.stop_propagation();
        })
        .into_element()
}

/// Whether the point `(x, y)` is inside `area`.
fn contains(area: Area, x: f32, y: f32) -> bool {
    x >= area.origin.x
        && x <= area.origin.x + area.size.width
        && y >= area.origin.y
        && y <= area.origin.y + area.size.height
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya_testing::prelude::*;

    use crate::{use_gridbox, use_listbox};

    fn area(left: f32, top: f32, width: f32, height: f32) -> Area {
        Area::new((left, top).into(), Size2D::new(width, height))
    }

    fn viewport() -> Area {
        Area::new((0., 0.).into(), Size2D::new(800., 600.))
    }

    fn editor() -> Area {
        Area::new((300., 30.).into(), Size2D::new(700., 570.))
    }

    #[test]
    fn opens_below_when_there_is_room() {
        let slot = place(
            area(100., 100., 260., 40.),
            Size2D::new(260., 180.),
            viewport(),
            DEFAULT_GAP,
            DEFAULT_EDGE,
            PopupAlign::Start,
        );

        assert_eq!(slot, Slot { left: 100., top: 146. });
    }

    #[test]
    fn flips_above_when_the_bottom_has_no_room() {
        let slot = place(
            area(100., 500., 260., 40.),
            Size2D::new(260., 180.),
            viewport(),
            DEFAULT_GAP,
            DEFAULT_EDGE,
            PopupAlign::Start,
        );

        assert_eq!(slot.top, 314.);
    }

    #[test]
    fn keeps_the_panel_inside_the_right_edge() {
        let slot = place(
            area(700., 100., 260., 40.),
            Size2D::new(260., 180.),
            viewport(),
            DEFAULT_GAP,
            DEFAULT_EDGE,
            PopupAlign::Start,
        );

        assert_eq!(slot.left, 532.);
    }

    #[test]
    fn clamps_a_panel_taller_than_the_viewport() {
        let slot = place(
            area(100., 100., 260., 40.),
            Size2D::new(260., 900.),
            viewport(),
            DEFAULT_GAP,
            DEFAULT_EDGE,
            PopupAlign::Start,
        );

        assert_eq!(slot.top, DEFAULT_EDGE);
    }

    #[test]
    fn respects_a_bounds_origin() {
        let slot = place(
            area(320., 200., 2., 20.),
            Size2D::new(260., 180.),
            editor(),
            DEFAULT_GAP,
            DEFAULT_EDGE,
            PopupAlign::Start,
        );
        assert_eq!(slot.top, 226.);

        let slot = place(
            area(10., 100., 2., 20.),
            Size2D::new(260., 180.),
            editor(),
            DEFAULT_GAP,
            DEFAULT_EDGE,
            PopupAlign::Start,
        );
        assert_eq!(slot.left, 308.);
    }

    #[test]
    fn uses_custom_gap_and_edge() {
        let slot = place(
            area(100., 100., 260., 40.),
            Size2D::new(260., 180.),
            viewport(),
            12.,
            20.,
            PopupAlign::Start,
        );
        assert_eq!(slot.top, 152.);

        let slot = place(
            area(700., 100., 260., 40.),
            Size2D::new(260., 180.),
            viewport(),
            12.,
            20.,
            PopupAlign::Start,
        );
        assert_eq!(slot.left, 520.);
    }

    #[test]
    fn aligns_the_panel_to_the_trigger_center_and_end() {
        let anchor = area(100., 100., 80., 40.);
        let panel = Size2D::new(120., 100.);

        let start = place(anchor, panel, viewport(), DEFAULT_GAP, DEFAULT_EDGE, PopupAlign::Start);
        let center =
            place(anchor, panel, viewport(), DEFAULT_GAP, DEFAULT_EDGE, PopupAlign::Center);
        let end = place(anchor, panel, viewport(), DEFAULT_GAP, DEFAULT_EDGE, PopupAlign::End);

        assert_eq!(start.left, 100.);
        assert_eq!(center.left, 80.);
        assert_eq!(end.left, 60.);
    }

    #[test]
    fn aligned_panels_are_clamped_inside_the_bounds() {
        let panel = Size2D::new(120., 100.);
        let left_anchor = area(10., 100., 80., 40.);
        let right_anchor = area(760., 100., 30., 40.);

        for align in [PopupAlign::Center, PopupAlign::End] {
            let slot = place(left_anchor, panel, viewport(), DEFAULT_GAP, DEFAULT_EDGE, align);
            assert_eq!(slot.left, DEFAULT_EDGE);
        }

        let center =
            place(right_anchor, panel, viewport(), DEFAULT_GAP, DEFAULT_EDGE, PopupAlign::Center);
        let end =
            place(right_anchor, panel, viewport(), DEFAULT_GAP, DEFAULT_EDGE, PopupAlign::End);
        assert_eq!(center.left, 672.);
        assert_eq!(end.left, 670.);
    }

    fn label_exists(runner: &TestingRunner, text: &str) -> bool {
        runner
            .find(|_, element| Label::try_downcast(element).filter(|label| label.text == text))
            .is_some()
    }

    fn click_label(runner: &mut TestingRunner, text: &str) {
        let area = runner
            .find(|node, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == text)
                    .map(|_| node.layout().area)
            })
            .expect("label exists");
        let x = (area.origin.x + area.size.width / 2.) as f64;
        let y = (area.origin.y + area.size.height / 2.) as f64;
        runner.click_at((x, y));
        runner.sync_and_update();
    }

    fn non_modal_app() -> impl IntoElement {
        let popup = use_popup();
        let clicks = use_consume::<State<usize>>();
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());

        let on_open = move |event: Event<PressEventData>| {
            event.stop_propagation();
            popup.open();
        };
        let on_behind = {
            let mut clicks = clicks;
            move |event: Event<PressEventData>| {
                event.stop_propagation();
                *clicks.write() += 1;
            }
        };

        let panel =
            popup.panel(rect().width(Size::px(100.)).height(Size::px(80.)).child("Panel"), bounds);

        rect()
            .expanded()
            .padding(Gaps::new_all(8.))
            .child(
                popup
                    .trigger(rect().on_press(on_open).child("Open"))
                    .width(Size::px(80.))
                    .height(Size::px(30.)),
            )
            .child(
                rect()
                    .position(Position::new_absolute().left(300.).top(8.))
                    .on_press(on_behind)
                    .child("Behind"),
            )
            .maybe_child(panel)
    }

    #[test]
    fn non_modal_outside_press_closes_and_reaches_the_target() {
        let (mut runner, clicks) = TestingRunner::new(
            non_modal_app,
            (400., 300.).into(),
            |runner| runner.provide_root_context(|| State::create(0usize)),
            1.,
        );
        runner.sync_and_update();
        assert!(!label_exists(&runner, "Panel"));

        click_label(&mut runner, "Open");
        runner.sync_and_update();
        assert!(label_exists(&runner, "Panel"));

        click_label(&mut runner, "Behind");
        runner.sync_and_update();
        assert!(!label_exists(&runner, "Panel"));
        assert_eq!(*clicks.peek(), 1);
    }

    fn settle(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn focused_listbox_app() -> impl IntoElement {
        let popup = use_popup().with_focus();
        let listbox = use_listbox(3);
        let start_id = use_a11y();
        let start_focus = use_focus(start_id);
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
        let highlighted = listbox.highlighted();

        let trigger = popup.trigger(
            rect()
                .a11y_id(start_id)
                .a11y_focusable(true)
                .a11y_auto_focus(true)
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    popup.toggle();
                })
                .child(label().text(if start_focus().is_focused() {
                    "Start focused"
                } else {
                    "Start blurred"
                })),
        );
        let items = (0..3).map(|index| {
            label().text(if highlighted == Some(index) {
                format!("Item {index} highlighted")
            } else {
                format!("Item {index}")
            })
        });
        let panel = popup.panel(
            listbox.attach(
                rect().width(Size::px(120.)).height(Size::px(120.)).vertical().children(items),
            ),
            bounds,
        );

        rect().expanded().child(trigger).maybe_child(panel)
    }

    #[test]
    fn a_focused_popup_navigates_a_listbox_and_returns_focus() {
        let mut runner = launch_test(focused_listbox_app);
        settle(&mut runner);
        assert!(label_exists(&runner, "Start focused"));

        click_label(&mut runner, "Start focused");
        settle(&mut runner);
        assert!(label_exists(&runner, "Item 0 highlighted"));
        assert!(label_exists(&runner, "Start blurred"));

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        settle(&mut runner);
        assert!(label_exists(&runner, "Item 1 highlighted"));

        runner.press_key(Key::Named(NamedKey::Escape));
        settle(&mut runner);
        assert!(!label_exists(&runner, "Item 1 highlighted"));
        assert!(label_exists(&runner, "Start focused"));
    }

    fn explicit_return_app() -> impl IntoElement {
        let start_id = use_a11y();
        let target_id = use_a11y();
        let popup = use_popup().with_focus().with_return_focus(target_id);
        let start_focus = use_focus(start_id);
        let target_focus = use_focus(target_id);
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());

        let trigger = popup.trigger(
            rect()
                .a11y_id(start_id)
                .a11y_focusable(true)
                .a11y_auto_focus(true)
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    popup.open();
                })
                .child(label().text(if start_focus().is_focused() {
                    "Start focused"
                } else {
                    "Start blurred"
                })),
        );
        let target =
            rect().a11y_id(target_id).a11y_focusable(true).child(label().text(
                if target_focus().is_focused() { "Target focused" } else { "Target blurred" },
            ));
        let panel = popup.panel(rect().child(label().text("Panel")), bounds);

        rect().expanded().child(trigger).child(target).maybe_child(panel)
    }

    #[test]
    fn an_explicit_return_focus_target_wins_over_the_previous_node() {
        let mut runner = launch_test(explicit_return_app);
        settle(&mut runner);
        click_label(&mut runner, "Start focused");
        settle(&mut runner);
        assert!(label_exists(&runner, "Panel"));
        assert!(label_exists(&runner, "Start blurred"));

        runner.press_key(Key::Named(NamedKey::Escape));
        settle(&mut runner);
        assert!(!label_exists(&runner, "Panel"));
        assert!(label_exists(&runner, "Target focused"));
        assert!(label_exists(&runner, "Start blurred"));
    }

    fn non_focusing_popup_app() -> impl IntoElement {
        let popup = use_popup();
        let start_id = use_a11y();
        let start_focus = use_focus(start_id);
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());

        let trigger = popup.trigger(
            rect()
                .a11y_id(start_id)
                .a11y_focusable(true)
                .a11y_auto_focus(true)
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    popup.open();
                })
                .child(label().text(if start_focus().is_focused() {
                    "Start focused"
                } else {
                    "Start blurred"
                })),
        );
        let panel = popup.panel(rect().child(label().text("Panel")), bounds);

        rect().expanded().child(trigger).maybe_child(panel)
    }

    #[test]
    fn a_popup_without_focus_leaves_focus_in_place() {
        let mut runner = launch_test(non_focusing_popup_app);
        settle(&mut runner);
        click_label(&mut runner, "Start focused");
        settle(&mut runner);
        assert!(label_exists(&runner, "Panel"));
        assert!(label_exists(&runner, "Start focused"));
    }

    fn focused_gridbox_app() -> impl IntoElement {
        let popup = use_popup().with_focus();
        let gridbox = use_gridbox(4, 2);
        let start_id = use_a11y();
        let _start_focus = use_focus(start_id);
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
        let highlighted = gridbox.highlighted();

        let trigger = popup.trigger(
            rect()
                .a11y_id(start_id)
                .a11y_focusable(true)
                .a11y_auto_focus(true)
                .on_press(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    popup.open();
                })
                .child(label().text("Open")),
        );
        let cells = (0..4).map(|index| {
            label().text(if highlighted == Some(index) {
                format!("Cell {index} highlighted")
            } else {
                format!("Cell {index}")
            })
        });
        let panel = popup.panel(
            gridbox.attach(
                rect().width(Size::px(120.)).height(Size::px(120.)).vertical().children(cells),
            ),
            bounds,
        );

        rect().expanded().child(trigger).maybe_child(panel)
    }

    #[test]
    fn a_focused_popup_navigates_a_gridbox() {
        let mut runner = launch_test(focused_gridbox_app);
        settle(&mut runner);
        click_label(&mut runner, "Open");
        settle(&mut runner);
        assert!(label_exists(&runner, "Cell 0 highlighted"));

        runner.press_key(Key::Named(NamedKey::ArrowRight));
        settle(&mut runner);
        assert!(label_exists(&runner, "Cell 1 highlighted"));

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        settle(&mut runner);
        assert!(label_exists(&runner, "Cell 3 highlighted"));
    }

    #[test]
    fn explicit_anchor_places_the_panel_without_a_trigger() {
        fn anchored_app() -> impl IntoElement {
            let popup = use_popup().with_anchor(area(100., 100., 0., 20.));
            let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
            use_side_effect(move || popup.open());

            rect().expanded().maybe_child(
                popup.panel(
                    rect().width(Size::px(100.)).height(Size::px(80.)).child("Panel"),
                    bounds,
                ),
            )
        }

        let mut runner = launch_test(anchored_app);
        for _ in 0..4 {
            runner.sync_and_update();
        }

        let panel = runner
            .find(|node, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == "Panel")
                    .map(|_| node.layout().area)
            })
            .expect("panel label");
        assert_eq!(panel.origin.x, 100.);
        assert_eq!(panel.origin.y, 126.);
    }

    fn non_dismissible_backdrop_app() -> impl IntoElement {
        let popup = use_popup().with_dismiss_outside(false).with_backdrop(Color::from_rgb(0, 0, 0));
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
        let on_open = move |event: Event<PressEventData>| {
            event.stop_propagation();
            popup.open();
        };

        rect()
            .expanded()
            .child(
                popup
                    .trigger(rect().on_press(on_open).child("Open"))
                    .width(Size::px(80.))
                    .height(Size::px(30.)),
            )
            .maybe_child(
                popup.panel(
                    rect().width(Size::px(100.)).height(Size::px(80.)).child("Panel"),
                    bounds,
                ),
            )
    }

    #[test]
    fn backdrop_blocks_without_closing_when_dismiss_outside_is_off() {
        let mut runner = launch_test(non_dismissible_backdrop_app);
        runner.sync_and_update();
        assert!(!label_exists(&runner, "Panel"));

        click_label(&mut runner, "Open");
        runner.sync_and_update();
        assert!(label_exists(&runner, "Panel"));

        runner.click_at((10., 10.));
        runner.sync_and_update();
        assert!(label_exists(&runner, "Panel"));
    }

    /// Counts wheel events on the background and presses on "Behind".
    fn wheel_app(lock_scroll: bool, backdrop: Option<Color>) -> impl IntoElement {
        let popup = use_popup().with_lock_scroll(lock_scroll).with_backdrop(backdrop);
        let counters = use_consume::<State<(usize, usize)>>();
        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());

        let on_open = move |event: Event<PressEventData>| {
            event.stop_propagation();
            popup.open();
        };
        let on_wheel = move |_: Event<WheelEventData>| {
            let mut counters = counters;
            counters.write().0 += 1;
        };
        let on_behind = move |event: Event<PressEventData>| {
            event.stop_propagation();
            let mut counters = counters;
            counters.write().1 += 1;
        };

        rect()
            .expanded()
            .padding(Gaps::new_all(8.))
            .on_wheel(on_wheel)
            .child(
                popup
                    .trigger(rect().on_press(on_open).child("Open"))
                    .width(Size::px(80.))
                    .height(Size::px(30.)),
            )
            .child(
                rect()
                    .position(Position::new_absolute().left(300.).top(8.))
                    .on_press(on_behind)
                    .child("Behind"),
            )
            .maybe_child(
                popup.panel(
                    rect().width(Size::px(100.)).height(Size::px(80.)).child("Panel"),
                    bounds,
                ),
            )
    }

    fn wheel_default_app() -> impl IntoElement {
        wheel_app(false, None)
    }

    fn wheel_locked_app() -> impl IntoElement {
        wheel_app(true, None)
    }

    fn wheel_backdrop_app() -> impl IntoElement {
        wheel_app(false, Some(Color::from_rgb(0, 0, 0)))
    }

    fn launch_wheel_app<E>(app: fn() -> E) -> (TestingRunner, State<(usize, usize)>)
    where
        E: IntoElement + 'static,
    {
        TestingRunner::new(
            app,
            (400., 300.).into(),
            |runner| runner.provide_root_context(|| State::create((0usize, 0usize))),
            1.,
        )
    }

    #[test]
    fn wheel_reaches_the_background_by_default() {
        let (mut runner, counters) = launch_wheel_app(wheel_default_app);
        runner.sync_and_update();
        click_label(&mut runner, "Open");
        runner.scroll_at((300., 200.), (0., -10.));
        assert_eq!(counters.peek().0, 1);
    }

    #[test]
    fn lock_scroll_blocks_wheel_but_lets_outside_presses_through() {
        let (mut runner, counters) = launch_wheel_app(wheel_locked_app);
        runner.sync_and_update();
        click_label(&mut runner, "Open");

        runner.scroll_at((300., 200.), (0., -10.));
        assert_eq!(counters.peek().0, 0);
        assert!(label_exists(&runner, "Panel"));

        click_label(&mut runner, "Behind");
        assert!(!label_exists(&runner, "Panel"));
        assert_eq!(counters.peek().1, 1);
    }

    #[test]
    fn backdrop_blocks_wheel_while_open() {
        let (mut runner, counters) = launch_wheel_app(wheel_backdrop_app);
        runner.sync_and_update();
        click_label(&mut runner, "Open");

        runner.scroll_at((300., 200.), (0., -10.));
        assert_eq!(counters.peek().0, 0);
    }
}
