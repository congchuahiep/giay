//! A vertical scroll viewport: its offset, built-in scrollbar, wheel handling,
//! and reveal.
//!
//! A viewport with vertical overflow consumes the vertical wheel at its ends,
//! keeping outer viewports still while the cursor is inside it. Components
//! decide when an area should come into view, through the reveal hooks or by
//! calling `reveal`.
//!
//! TODO: horizontal scrolling, keyboard scrolling, and touch drag.

use freya::prelude::*;

use crate::scrollbar::GUTTER_WIDTH;

/// Default idle time before the built-in scrollbar hides, in seconds.
const DEFAULT_AUTO_HIDE: f32 = 0.8;

/// Touchpad speed that cancels the 2x pixel scaling added by Freya's winit layer.
const DEFAULT_TOUCHPAD_SPEED: f32 = 0.5;

/// Space kept clear of the top and bottom edges when revealing an area.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollPadding {
    /// Space kept clear of the top edge, in pixels.
    pub top: f32,
    /// Space kept clear of the bottom edge, in pixels.
    pub bottom: f32,
}

impl ScrollPadding {
    /// Space kept clear on the top and bottom edges, in pixels.
    pub const fn new(top: f32, bottom: f32) -> Self {
        Self { top, bottom }
    }
}

impl ScrollPadding {
    /// The same space kept clear of both edges, in pixels.
    pub const fn all(padding: f32) -> Self {
        Self::new(padding, padding)
    }
}

impl From<f32> for ScrollPadding {
    fn from(padding: f32) -> Self {
        Self::all(padding)
    }
}

/// How `Scroll::reveal` places a target rect inside its viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RevealOptions {
    /// Clearance kept between the target and each viewport edge when the
    /// target fits inside the usable viewport.
    pub padding: ScrollPadding,
    /// Which edge stays inside the usable viewport when the target is taller
    /// than the usable viewport.
    pub oversize: Oversize,
    /// Where the target is placed inside the usable viewport.
    pub align: RevealAlign,
}

impl RevealOptions {
    /// Options with `padding`, [`Oversize::AlignEnd`] and
    /// [`RevealAlign::Nearest`].
    pub const fn new(padding: ScrollPadding) -> Self {
        Self { padding, oversize: Oversize::AlignEnd, align: RevealAlign::Nearest }
    }

    /// Options with the same padding and alignment.
    pub const fn with_align(self, align: RevealAlign) -> Self {
        Self { align, ..self }
    }

    /// Options with the same padding and oversize policy.
    pub const fn with_oversize(self, oversize: Oversize) -> Self {
        Self { oversize, ..self }
    }
}

impl From<ScrollPadding> for RevealOptions {
    fn from(padding: ScrollPadding) -> Self {
        Self::new(padding)
    }
}

impl From<f32> for RevealOptions {
    fn from(padding: f32) -> Self {
        Self::new(ScrollPadding::all(padding))
    }
}

/// How `Scroll::reveal` positions the target when it fits inside the usable
/// viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RevealAlign {
    /// Scrolls the least distance that brings the target inside the usable
    /// viewport.
    #[default]
    Nearest,

    /// Scrolls so the target's top edge sits at the top of the usable
    /// viewport, or as close as the scrollable range allows.
    Start,
}

/// Which edge of a target taller than the usable viewport stays inside it.
///
/// The usable viewport spans from the viewport top plus the top padding to
/// the viewport bottom minus the bottom padding. A target whose height fits
/// in that span is placed entirely inside it, so this choice only applies
/// when the target is taller than the span.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Oversize {
    /// Scrolls so the target's bottom edge sits at the bottom of the usable
    /// viewport. The target's top edge may lie above the viewport.
    #[default]
    AlignEnd,

    /// Scrolls so the target's top edge sits at the top of the usable
    /// viewport. The target's bottom edge may lie below the viewport.
    KeepStart,
}

/// How a viewport places its built-in scrollbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarPlacement {
    /// Draws the scrollbar over the viewport content.
    #[default]
    Overlay,

    /// Reserves a fixed gutter at the right edge of the viewport content,
    /// whether or not the scrollbar is currently shown.
    Reserved,
}

/// A vertical scroll viewport and the offset of its content, with a built-in
/// vertical scrollbar.
#[derive(Clone, Copy, PartialEq)]
pub struct Scroll {
    offset: State<f32>,
    viewport: State<Area>,
    content_height: State<f32>,
    activity: State<u64>,
    hovering: State<bool>,
    speed: f32,
    touchpad_speed: f32,
    auto_hide: f32,
    scrollbar_placement: ScrollbarPlacement,
    scrollbar_track: bool,
    scrollbar_flush: bool,
}

impl Scroll {
    /// Returns a copy with the scrollbar idle time set to `seconds`.
    ///
    /// The default is `0.8`: the scrollbar hides after `0.8` seconds without a
    /// scroll, pointer movement over the viewport, or interaction with the
    /// scrollbar. `0` or a negative value disables auto-hide, keeping the
    /// scrollbar visible while the content overflows. Non-finite values leave
    /// the setting unchanged.
    pub fn with_auto_hide(mut self, seconds: f32) -> Self {
        if seconds.is_finite() {
            self.auto_hide = seconds.max(0.);
        }
        self
    }

    /// Returns a copy with the scrollbar drawn flush against the right edge
    /// when `flush` is true.
    ///
    /// The default is `false`: the scrollbar keeps a small right inset.
    pub fn with_scrollbar_flush(mut self, flush: bool) -> Self {
        self.scrollbar_flush = flush;
        self
    }

    /// Returns a copy with the scrollbar placement set to `placement`.
    ///
    /// The default is [`ScrollbarPlacement::Overlay`].
    /// [`ScrollbarPlacement::Reserved`] always reserves a right gutter for
    /// the scrollbar, even while the scrollbar is hidden or the content fits.
    pub fn with_scrollbar_placement(mut self, placement: ScrollbarPlacement) -> Self {
        self.scrollbar_placement = placement;
        self
    }

    /// Returns a copy that draws the scrollbar track when `track` is true.
    ///
    /// The default is `true`.
    pub fn with_scrollbar_track(mut self, track: bool) -> Self {
        self.scrollbar_track = track;
        self
    }

    /// Returns a copy with every wheel delta multiplied by `speed`.
    ///
    /// Non-finite values leave the speed unchanged; negative values clamp to
    /// `0`.
    pub fn with_speed(mut self, speed: f32) -> Self {
        if speed.is_finite() {
            self.speed = speed.max(0.);
        }
        self
    }

    /// Returns a copy with touchpad pixel deltas multiplied by `speed` after
    /// [`Scroll::with_speed`].
    ///
    /// Defaults to `0.5`, which cancels the 2x pixel scaling added by Freya's
    /// winit layer. Non-finite values leave the factor unchanged; negative
    /// values clamp to `0`.
    pub fn with_touchpad_speed(mut self, speed: f32) -> Self {
        if speed.is_finite() {
            self.touchpad_speed = speed.max(0.);
        }
        self
    }
}

impl Scroll {
    /// Makes `element` the scrolled content: shifts it by the current offset and
    /// records its natural height.
    pub fn content<T>(&self, element: T) -> T
    where
        T: ContainerWithContentExt + EventHandlersExt,
    {
        let mut content_height = self.content_height;
        let offset = self.offset();
        element.offset_y(-offset).on_sized(
            EventHandler::new(move |event: Event<SizedEventData>| {
                content_height.set_if_modified(event.area.size.height);
            })
            .stacked(),
        )
    }

    /// The current vertical offset of the content, in pixels.
    pub fn offset(&self) -> f32 {
        *self.offset.read()
    }

    /// Scrolls the least distance that brings `area` inside the viewport
    /// according to `options`. `area` is in window coordinates from a sized
    /// report.
    pub fn reveal(&self, area: Area, options: impl Into<RevealOptions>) {
        let viewport = *self.viewport.peek();
        let height = viewport.size.height;
        let content = *self.content_height.peek();
        let max = (content - height).max(0.);
        if height <= 0. || max == 0. {
            return;
        }
        let current = *self.offset.peek();
        let start = area.origin.y - viewport.origin.y + current;
        let options = options.into();
        let next = scroll_to_show(
            current,
            height,
            start,
            area.size.height,
            options.padding.top,
            options.padding.bottom,
            options.oversize,
            options.align,
        )
        .clamp(0., max);
        if next != current {
            let mut offset = self.offset;
            offset.set_if_modified(next);
        }
    }

    /// Scrolls by `delta` pixels, clamped to the scrollable range.
    pub fn scroll_by(&self, delta: f32) {
        let current = *self.offset.peek();
        self.scroll_to(current + delta);
    }

    /// Scrolls to `offset`, clamped to the scrollable range.
    pub fn scroll_to(&self, offset: f32) {
        let next = self.clamp(offset);
        let mut state = self.offset;
        state.set_if_modified(next);
    }

    /// Makes `element` the viewport: clips overflowing content, measures its
    /// area, reports its offset to accessibility, scrolls the content on the
    /// mouse wheel, appends the built-in vertical scrollbar, and reserves a
    /// right gutter when the placement is [`ScrollbarPlacement::Reserved`].
    /// The viewport is not marked as scrollable so Freya's accessibility focus
    /// scrolling does not compete with `reveal`.
    pub fn viewport<T>(&self, element: T) -> T
    where
        T: AccessibilityExt + ChildrenExt + EffectExt + EventHandlersExt + LayoutExt,
    {
        let scroll = *self;
        let offset = self.offset();
        let mut element = element
            .overflow(Overflow::Clip)
            .a11y_role(AccessibilityRole::ScrollView)
            .a11y_builder(move |node| {
                node.set_scroll_y(offset as f64);
            })
            .on_sized(
                EventHandler::new(move |event: Event<SizedEventData>| {
                    let mut viewport = scroll.viewport;
                    viewport.set_if_modified(event.area);
                })
                .stacked(),
            )
            .on_wheel(
                EventHandler::new(move |event: Event<WheelEventData>| {
                    let viewport = scroll.viewport.peek().size.height;
                    let content = *scroll.content_height.peek();
                    let max = (content - viewport).max(0.);
                    if event.delta_y == 0. || max == 0. {
                        return;
                    }
                    scroll.touch();
                    let current = *scroll.offset.peek();
                    let device_speed = match event.delta {
                        WheelDelta::Pixel => scroll.touchpad_speed,
                        WheelDelta::Line | WheelDelta::Custom => 1.,
                    };
                    let delta = event.delta_y as f32 * scroll.speed * device_speed;
                    let next = (current - delta).clamp(0., max);
                    if next != current {
                        let mut offset = scroll.offset;
                        offset.set_if_modified(next);
                    }
                    event.stop_propagation();
                })
                .stacked(),
            )
            .on_pointer_move(
                EventHandler::new(move |event: Event<PointerEventData>| {
                    scroll.update_hover(&event);
                })
                .stacked(),
            )
            .on_pointer_leave(
                EventHandler::new(move |_event: Event<PointerEventData>| {
                    scroll.set_hovered(false);
                })
                .stacked(),
            );
        if self.scrollbar_placement == ScrollbarPlacement::Reserved {
            let padding = element.layout_mut().padding;
            element.layout_mut().padding = Gaps::new(
                padding.top(),
                padding.right() + GUTTER_WIDTH,
                padding.bottom(),
                padding.left(),
            );
        }
        element.child(crate::scrollbar::view(scroll))
    }
}

impl Scroll {
    pub(crate) fn activity(&self) -> u64 {
        *self.activity.read()
    }

    pub(crate) fn auto_hide(&self) -> f32 {
        self.auto_hide
    }

    pub(crate) fn content_height(&self) -> f32 {
        *self.content_height.read()
    }

    pub(crate) fn is_hovered(&self) -> bool {
        *self.hovering.read()
    }

    pub(crate) fn scrollbar_flush(&self) -> bool {
        self.scrollbar_flush
    }

    pub(crate) fn scrollbar_placement(&self) -> ScrollbarPlacement {
        self.scrollbar_placement
    }

    pub(crate) fn scrollbar_track(&self) -> bool {
        self.scrollbar_track
    }

    pub(crate) fn set_hovered(&self, hovered: bool) {
        let mut hovering = self.hovering;
        hovering.set_if_modified(hovered);
    }

    pub(crate) fn touch(&self) {
        if self.auto_hide > 0. && *self.content_height.peek() > self.viewport.peek().size.height {
            let next = self.activity.peek().wrapping_add(1);
            let mut activity = self.activity;
            activity.set_if_modified(next);
        }
    }

    pub(crate) fn update_hover(&self, event: &Event<PointerEventData>) {
        let viewport = self.viewport.peek();
        let width = viewport.size.width as f64;
        let location = event.element_location();
        let hovered = *self.content_height.peek() > viewport.size.height
            && location.x >= width - GUTTER_WIDTH as f64
            && location.x <= width;
        self.set_hovered(hovered);
        self.touch();
    }

    pub(crate) fn viewport_height(&self) -> f32 {
        self.viewport.read().size.height
    }
}

impl Scroll {
    /// Clamps `offset` to the current scrollable range.
    fn clamp(&self, offset: f32) -> f32 {
        let viewport = self.viewport.peek().size.height;
        let content = *self.content_height.peek();
        offset.clamp(0., (content - viewport).max(0.))
    }
}

/// A vertical scroll viewport starting at offset zero, with a built-in
/// scrollbar that auto-hides after `0.8` seconds.
pub fn use_scroll() -> Scroll {
    Scroll {
        offset: use_state(|| 0.),
        viewport: use_state(Area::default),
        content_height: use_state(|| 0.),
        activity: use_state(|| 0u64),
        hovering: use_state(|| false),
        speed: 1.,
        touchpad_speed: DEFAULT_TOUCHPAD_SPEED,
        auto_hide: DEFAULT_AUTO_HIDE,
        scrollbar_placement: ScrollbarPlacement::Overlay,
        scrollbar_track: true,
        scrollbar_flush: false,
    }
}

/// The scroll offset that reveals `start..start + size` in `viewport`.
///
/// [`RevealAlign::Start`] puts the target's top at `before`; [`RevealAlign::Nearest`]
/// keeps `before` and `after` clear of the edges with the least movement, using
/// `oversize` when the padded target does not fit.
fn scroll_to_show(
    scroll: f32,
    viewport: f32,
    start: f32,
    size: f32,
    before: f32,
    after: f32,
    oversize: Oversize,
    align: RevealAlign,
) -> f32 {
    match align {
        RevealAlign::Start => (start - before).max(0.),
        RevealAlign::Nearest => {
            if size + before + after > viewport {
                return match oversize {
                    Oversize::AlignEnd => (start + size + after - viewport).max(0.),
                    Oversize::KeepStart => (start - before).max(0.),
                };
            }
            if start - before < scroll {
                (start - before).max(0.)
            } else if start + size + after > scroll + viewport {
                (start + size + after - viewport).max(0.)
            } else {
                scroll
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya_testing::prelude::*;

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| node.layout().area)
        })
    }

    fn scroll_app() -> impl IntoElement {
        let scroll = use_scroll();
        let content = scroll.content(
            rect().width(Size::fill()).height(Size::px(300.)).child(label().text("Content")),
        );
        scroll.viewport(rect().width(Size::px(200.)).height(Size::px(100.)).child(content))
    }

    fn scroll_body(scroll: Scroll) -> impl IntoElement {
        let content = scroll.content(
            rect().width(Size::fill()).height(Size::px(300.)).child(label().text("Content")),
        );
        scroll.viewport(rect().width(Size::px(200.)).height(Size::px(100.)).child(content))
    }

    #[test]
    fn wheel_scrolls_and_clamps_the_content() {
        let mut runner = TestingRunner::new(scroll_app, (200., 200.).into(), |_| {}, 1.).0;
        runner.sync_and_update();
        let initial = label_area(&runner, "Content").expect("content label");

        runner.scroll_at((50., 50.), (0., -50.));
        let scrolled = label_area(&runner, "Content").expect("content label");
        assert_eq!(initial.origin.y - scrolled.origin.y, 50.);

        runner.scroll_at((50., 50.), (0., -1000.));
        let clamped = label_area(&runner, "Content").expect("content label");
        assert_eq!(initial.origin.y - clamped.origin.y, 200.);

        runner.scroll_at((50., 50.), (0., 1000.));
        let top = label_area(&runner, "Content").expect("content label");
        assert_eq!(top.origin.y, initial.origin.y);
    }

    fn speed_app() -> impl IntoElement {
        scroll_body(use_scroll().with_speed(2.))
    }

    #[test]
    fn with_speed_scales_wheel_scrolling() {
        let mut runner = TestingRunner::new(speed_app, (200., 200.).into(), |_| {}, 1.).0;
        runner.sync_and_update();
        let before = label_area(&runner, "Content").expect("content label");

        runner.scroll_at((50., 50.), (0., -50.));
        let after = label_area(&runner, "Content").expect("content label");
        assert_eq!(before.origin.y - after.origin.y, 100.);
    }

    fn touchpad_speed_app() -> impl IntoElement {
        scroll_body(use_scroll())
    }

    fn custom_touchpad_speed_app() -> impl IntoElement {
        scroll_body(use_scroll().with_touchpad_speed(1.))
    }

    fn send_touchpad_scroll(runner: &mut TestingRunner, delta_y: f64) {
        runner.send_event(PlatformEvent::Wheel {
            name: WheelEventName::Wheel,
            scroll: (0., delta_y).into(),
            cursor: (50., 50.).into(),
            delta: WheelDelta::Pixel,
            source: WheelSource::Finger,
            phase: TouchPhase::Moved,
        });
        for _ in 0..2 {
            runner.sync_and_update();
        }
    }

    #[test]
    fn touchpad_scroll_is_halved_by_default_and_tunable() {
        let mut runner = TestingRunner::new(touchpad_speed_app, (200., 200.).into(), |_| {}, 1.).0;
        runner.sync_and_update();
        let before = label_area(&runner, "Content").expect("content label");
        send_touchpad_scroll(&mut runner, -50.);
        let after = label_area(&runner, "Content").expect("content label");
        assert_eq!(before.origin.y - after.origin.y, 25.);

        let mut runner =
            TestingRunner::new(custom_touchpad_speed_app, (200., 200.).into(), |_| {}, 1.).0;
        runner.sync_and_update();
        let before = label_area(&runner, "Content").expect("content label");
        send_touchpad_scroll(&mut runner, -50.);
        let after = label_area(&runner, "Content").expect("content label");
        assert_eq!(before.origin.y - after.origin.y, 50.);
    }

    fn nested_scroll_app() -> impl IntoElement {
        let outer = use_scroll();
        let inner = use_scroll();

        let inner_content = inner.content(
            rect().width(Size::fill()).height(Size::px(300.)).child(label().text("Inner")),
        );
        let inner_viewport = inner
            .viewport(rect().width(Size::px(150.)).height(Size::px(100.)).child(inner_content));
        let outer_content = outer.content(
            rect()
                .width(Size::fill())
                .height(Size::px(700.))
                .vertical()
                .child(inner_viewport)
                .child(label().text("Outer marker")),
        );
        outer.viewport(rect().width(Size::px(200.)).height(Size::px(200.)).child(outer_content))
    }

    #[test]
    fn scrolling_past_inner_edges_keeps_the_outer_viewport_still() {
        let mut runner = TestingRunner::new(nested_scroll_app, (200., 200.).into(), |_| {}, 1.).0;
        runner.sync_and_update();
        let inner_before = label_area(&runner, "Inner").expect("inner label");
        let marker_before = label_area(&runner, "Outer marker").expect("outer marker");

        runner.scroll_at((50., 50.), (0., -1000.));
        let inner_after = label_area(&runner, "Inner").expect("inner label");
        assert_eq!(inner_before.origin.y - inner_after.origin.y, 200.);
        assert_eq!(
            label_area(&runner, "Outer marker").expect("outer marker").origin.y,
            marker_before.origin.y
        );

        runner.scroll_at((50., 50.), (0., -100.));
        assert_eq!(
            label_area(&runner, "Outer marker").expect("outer marker").origin.y,
            marker_before.origin.y
        );

        runner.scroll_at((50., 50.), (0., 1000.));
        runner.scroll_at((50., 50.), (0., 100.));
        assert_eq!(
            label_area(&runner, "Outer marker").expect("outer marker").origin.y,
            marker_before.origin.y
        );
    }

    #[test]
    fn scroll_to_show_keeps_the_padding_with_least_movement() {
        let fit = Oversize::AlignEnd;
        let nearest = RevealAlign::Nearest;
        assert_eq!(scroll_to_show(0., 600., 540., 60., 0., 0., fit, nearest), 0.);
        assert_eq!(scroll_to_show(0., 600., 600., 60., 0., 0., fit, nearest), 60.);
        assert_eq!(scroll_to_show(0., 600., 600., 60., 60., 60., fit, nearest), 120.);
        assert_eq!(scroll_to_show(600., 600., 540., 60., 0., 0., fit, nearest), 540.);
        assert_eq!(scroll_to_show(0., 600., 540., 60., 60., 60., fit, nearest), 60.);
        assert_eq!(scroll_to_show(60., 600., 600., 60., 60., 60., fit, nearest), 120.);
    }

    #[test]
    fn start_alignment_puts_the_target_at_the_top_padding() {
        let fit = Oversize::AlignEnd;
        let start = RevealAlign::Start;
        assert_eq!(scroll_to_show(0., 600., 100., 40., 24., 24., fit, start), 76.);
        assert_eq!(scroll_to_show(76., 600., 100., 40., 24., 24., fit, start), 76.);
        assert_eq!(scroll_to_show(300., 600., 100., 40., 24., 24., fit, start), 76.);
        assert_eq!(scroll_to_show(0., 600., 10., 40., 24., 24., fit, start), 0.);
        assert_eq!(scroll_to_show(500., 600., 600., 700., 60., 60., fit, start), 540.);
    }

    #[test]
    fn oversized_targets_keep_the_requested_edge() {
        let nearest = RevealAlign::Nearest;
        assert_eq!(
            scroll_to_show(0., 600., 600., 700., 60., 60., Oversize::KeepStart, nearest),
            540.
        );
        assert_eq!(
            scroll_to_show(0., 600., 600., 700., 60., 60., Oversize::AlignEnd, nearest),
            760.
        );
        assert_eq!(
            scroll_to_show(0., 600., 100., 700., 60., 60., Oversize::KeepStart, nearest),
            40.
        );
        assert_eq!(
            scroll_to_show(0., 600., 600., 480., 60., 60., Oversize::KeepStart, nearest),
            540.
        );
        assert_eq!(
            scroll_to_show(0., 600., 600., 480., 60., 60., Oversize::AlignEnd, nearest),
            540.
        );
        assert_eq!(
            scroll_to_show(0., 600., 600., 500., 60., 60., Oversize::KeepStart, nearest),
            540.
        );
        assert_eq!(
            scroll_to_show(0., 600., 600., 500., 60., 60., Oversize::AlignEnd, nearest),
            560.
        );
    }

    fn reveal_app() -> impl IntoElement {
        let scroll = use_scroll();
        let handle = use_consume::<State<Option<Scroll>>>();
        use_side_effect(move || {
            let mut handle = handle;
            handle.set_if_modified(Some(scroll));
        });

        let content = scroll.content(
            rect()
                .width(Size::fill())
                .height(Size::px(300.))
                .vertical()
                .child(rect().height(Size::px(250.)))
                .child(rect().height(Size::px(40.)).child(label().text("Target"))),
        );
        scroll.viewport(rect().width(Size::px(200.)).height(Size::px(100.)).child(content))
    }

    #[test]
    fn reveal_scrolls_minimally_with_padding() {
        let (mut runner, handle) = TestingRunner::new(
            reveal_app,
            (200., 200.).into(),
            |runner| runner.provide_root_context(|| State::create(None::<Scroll>)),
            1.,
        );
        runner.sync_and_update();
        runner.sync_and_update();

        let scroll = (*handle.peek()).expect("scroll handle");
        let before = label_area(&runner, "Target").expect("target label");
        let expected = before.origin.y + before.size.height + 10. - 100.;
        runner.run_in(|| scroll.reveal(before, ScrollPadding::all(10.)));
        runner.sync_and_update();

        let after = label_area(&runner, "Target").expect("target label");
        assert_eq!(before.origin.y - after.origin.y, expected);
        assert_eq!(after.origin.y + after.size.height, 90.);

        runner.run_in(|| scroll.reveal(after, ScrollPadding::all(10.)));
        runner.sync_and_update();
        let still = label_area(&runner, "Target").expect("target label");
        assert_eq!(still.origin.y, after.origin.y);

        runner.run_in(|| scroll.scroll_to(1000.));
        runner.sync_and_update();
        let bottom = label_area(&runner, "Target").expect("target label");
        assert_eq!(bottom.origin.y, before.origin.y - 200.);

        runner.run_in(|| scroll.scroll_by(-1000.));
        runner.sync_and_update();
        let top = label_area(&runner, "Target").expect("target label");
        assert_eq!(top.origin.y, before.origin.y);
    }

    fn focus_scroll_app() -> impl IntoElement {
        let scroll = use_scroll();
        let target_state = use_consume::<State<Option<AccessibilityId>>>();
        let target_id = use_a11y();
        use_side_effect(move || {
            let mut target_state = target_state;
            target_state.set_if_modified(Some(target_id));
        });

        let content = scroll.content(
            rect()
                .width(Size::fill())
                .height(Size::px(400.))
                .vertical()
                .child(rect().height(Size::px(250.)))
                .child(
                    rect()
                        .a11y_id(target_id)
                        .a11y_focusable(true)
                        .height(Size::px(40.))
                        .child(label().text("Target")),
                ),
        );
        scroll.viewport(rect().width(Size::px(200.)).height(Size::px(100.)).child(content))
    }

    #[test]
    fn accessibility_focus_does_not_scroll_without_reveal() {
        let (mut runner, target) = TestingRunner::new(
            focus_scroll_app,
            (200., 200.).into(),
            |runner| runner.provide_root_context(|| State::create(None::<AccessibilityId>)),
            1.,
        );
        runner.sync_and_update();
        runner.sync_and_update();

        let before = label_area(&runner, "Target").expect("target label");
        let target = target.peek().expect("target accessibility id");
        runner.run_in(|| target.request_focus());
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let after = label_area(&runner, "Target").expect("target label");

        assert_eq!(before.origin.y, after.origin.y);
    }
}
