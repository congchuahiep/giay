//! Built-in vertical scrollbar for a [`Scroll`] viewport.
//!
//! Geometry follows Freya's built-in scrollbar: a margin is kept at both ends
//! of the track, the thumb length is proportional to the visible part of the
//! content with a minimum length, and the offset is normalized over the
//! thumb's travel range.

use std::time::{Duration, Instant};

use freya::prelude::*;
use theme::{Theme, ThemeColor};

use crate::scroll::{Scroll, ScrollbarPlacement};

/// Width of the scrollbar hit area, in pixels.
const BAR_WIDTH: f32 = 12.;

/// Space between the hit area and the right viewport edge, in pixels.
const BAR_RIGHT: f32 = 2.;

/// Width of the right gutter reserved by the reserved placement, in pixels.
pub(crate) const GUTTER_WIDTH: f32 = BAR_WIDTH + BAR_RIGHT * 2.;

/// Width of the track line, in pixels.
const TRACK_WIDTH: f32 = 2.;

/// Width of the thumb when idle, in pixels.
const THUMB_WIDTH: f32 = 4.;

/// Width of the thumb while active, in pixels.
const ACTIVE_THUMB_WIDTH: f32 = 6.;

/// Corner radius of the track and thumb, in pixels.
const THUMB_RADIUS: f32 = 3.;

/// Space kept clear at both ends of the track, in pixels.
const MARGIN: f32 = 3.;

/// Minimum viewport height that shows a scrollbar, in pixels.
const MIN_VIEWPORT: f32 = 50.;

/// Minimum thumb length, in pixels, when the track is longer than this.
const MIN_THUMB: f32 = 50.;

/// Colors of the built-in scrollbar.
#[derive(Clone, Copy, PartialEq)]
struct Style {
    track: Color,
    thumb: Color,
    active_thumb: Color,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            track: Color::from_argb(45, 128, 128, 128),
            thumb: Color::from_argb(120, 128, 128, 128),
            active_thumb: Color::from_argb(190, 110, 110, 110),
        }
    }
}

impl Style {
    fn current() -> Self {
        let Some(theme) = try_consume_context::<State<Theme>>() else {
            return Self::default();
        };
        let color = theme.read().color(ThemeColor::TextSecondary);
        Self { track: color.with_a(45), thumb: color.with_a(120), active_thumb: color.with_a(190) }
    }
}

/// Interaction state of the built-in scrollbar.
#[derive(Clone, Copy)]
struct Scrollbar {
    scroll: Scroll,
    dragging: State<Option<Drag>>,
    idle: Option<Idle>,
}

#[derive(Clone, Copy, PartialEq)]
struct Drag {
    pointer_y: f32,
    offset: f32,
}

#[derive(Clone, Copy)]
struct Geometry {
    thumb_length: f32,
    thumb_offset: f32,
    travel: f32,
    range: f32,
    viewport_height: f32,
}

impl Scrollbar {
    fn drag(&self, event: &Event<PointerEventData>) {
        let Some(drag) = *self.dragging.peek() else {
            return;
        };
        let Some(geometry) = self.geometry() else {
            return;
        };
        if geometry.travel <= 0. || geometry.range <= 0. {
            return;
        }

        let pointer_y = event.global_location().y as f32;
        let offset = (drag.offset
            + (pointer_y - drag.pointer_y) * geometry.range / geometry.travel)
            .clamp(0., geometry.range);
        self.scroll.scroll_to(offset);
        event.prevent_default();
        self.reset_idle();
    }

    fn geometry(&self) -> Option<Geometry> {
        geometry(self.scroll.content_height(), self.scroll.viewport_height(), self.scroll.offset())
    }

    fn is_active(&self) -> bool {
        self.scroll.is_hovered() || self.dragging.read().is_some()
    }

    fn is_hidden(&self) -> bool {
        self.scroll.auto_hide() > 0.
            && self.geometry().is_some()
            && self.idle.is_some_and(|idle| idle.elapsed())
            && !self.is_active()
    }

    fn press_thumb(&self, event: &Event<PointerEventData>) {
        if !event.data().is_primary() || self.geometry().is_none() {
            return;
        }

        event.stop_propagation();
        event.prevent_default();
        self.start_thumb_drag(event.global_location().y as f32);
    }

    fn press_thumb_mouse(&self, event: &Event<MouseEventData>) {
        if event.button != Some(MouseButton::Left) || self.geometry().is_none() {
            return;
        }

        event.stop_propagation();
        event.prevent_default();
        self.start_thumb_drag(event.global_location.y as f32);
    }

    fn press_track(&self, event: &Event<PointerEventData>) {
        event.stop_propagation();
        if !event.data().is_primary() {
            return;
        }
        let Some(geometry) = self.geometry() else {
            return;
        };
        if geometry.travel <= 0. {
            return;
        }

        event.prevent_default();
        self.start_track_press(
            geometry,
            event.element_location().y as f32,
            event.global_location().y as f32,
        );
    }

    fn press_track_mouse(&self, event: &Event<MouseEventData>) {
        event.stop_propagation();
        if event.button != Some(MouseButton::Left) {
            return;
        }
        let Some(geometry) = self.geometry() else {
            return;
        };
        if geometry.travel <= 0. {
            return;
        }

        event.prevent_default();
        self.start_track_press(
            geometry,
            event.element_location.y as f32,
            event.global_location.y as f32,
        );
    }

    fn release(&self, event: &Event<PointerEventData>) {
        if self.dragging.peek().is_none() {
            return;
        }
        let mut dragging = self.dragging;
        dragging.set_if_modified(None);
        event.prevent_default();
        self.reset_idle();
    }

    fn reset_idle(&self) {
        if let Some(idle) = self.idle {
            idle.reset();
        }
    }

    fn start_thumb_drag(&self, pointer_y: f32) {
        let Some(geometry) = self.geometry() else {
            return;
        };

        self.scroll.set_hovered(true);
        let mut dragging = self.dragging;
        dragging.set_if_modified(Some(Drag {
            pointer_y,
            offset: self.scroll.offset().clamp(0., geometry.range),
        }));
        self.reset_idle();
    }

    fn start_track_press(&self, geometry: Geometry, element_y: f32, pointer_y: f32) {
        self.scroll.set_hovered(true);
        let thumb_top = (element_y - MARGIN).clamp(0., geometry.travel);
        let offset = thumb_top / geometry.travel * geometry.range;
        self.scroll.scroll_to(offset);
        let mut dragging = self.dragging;
        dragging.set_if_modified(Some(Drag { pointer_y, offset }));
        self.reset_idle();
    }
}

#[derive(PartialEq)]
struct ScrollbarView {
    scroll: Scroll,
}

impl Component for ScrollbarView {
    fn render(&self) -> impl IntoElement {
        let scroll = self.scroll;
        let seconds = scroll.auto_hide();
        let delay = Duration::try_from_secs_f32(seconds).ok().filter(|delay| !delay.is_zero());
        let dragging = use_state(|| None::<Drag>);
        let idle = use_hook(|| delay.map(Idle::new));
        let scrollbar = Scrollbar { scroll, dragging, idle };
        let geometry = scrollbar.geometry();
        let has_bar = geometry.is_some();
        let geometry = geometry.unwrap_or(Geometry {
            thumb_length: 0.,
            thumb_offset: 0.,
            travel: 0.,
            range: 0.,
            viewport_height: 0.,
        });
        let visible = has_bar && !scrollbar.is_hidden();
        let offset = scroll.offset();
        let activity = scroll.activity();
        use_side_effect_with_deps(&(offset, has_bar, activity), move |(_, has_bar, _)| {
            if *has_bar {
                scrollbar.reset_idle();
            }
        });

        let active = scrollbar.is_active();
        let style = Style::current();
        let reserved = scroll.scrollbar_placement() == ScrollbarPlacement::Reserved;
        let flush = scroll.scrollbar_flush();
        let right = if reserved {
            BAR_RIGHT - GUTTER_WIDTH
        } else if flush {
            0.
        } else {
            BAR_RIGHT
        };
        let (thumb_width, thumb_right) = if flush {
            (if active { ACTIVE_THUMB_WIDTH } else { THUMB_WIDTH }, 0.)
        } else if active {
            (ACTIVE_THUMB_WIDTH, 3.)
        } else {
            (THUMB_WIDTH, 4.)
        };
        let track_length = (geometry.viewport_height - MARGIN * 2.).max(0.);
        // Scrollbar hit areas sit on the overlay layer and claim mouse presses,
        // so a block hit shell cannot swallow the press that starts a drag.
        let thumb = rect()
            .layer(Layer::Overlay)
            .position(Position::new_absolute().top(MARGIN + geometry.thumb_offset).left(0.))
            .width(Size::px(BAR_WIDTH))
            .height(Size::px(geometry.thumb_length))
            .on_pointer_down(
                EventHandler::new(move |event: Event<PointerEventData>| {
                    scrollbar.press_thumb(&event);
                })
                .stacked(),
            )
            .on_mouse_down(
                EventHandler::new(move |event: Event<MouseEventData>| {
                    scrollbar.press_thumb_mouse(&event);
                })
                .stacked(),
            )
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).right(thumb_right))
                    .width(Size::px(thumb_width))
                    .height(Size::px(geometry.thumb_length))
                    .corner_radius(THUMB_RADIUS)
                    .background(if active { style.active_thumb } else { style.thumb }),
            );
        rect()
            .layer(Layer::Overlay)
            .position(Position::new_absolute().top(0.).right(right))
            .width(Size::px(if visible { BAR_WIDTH } else { 0. }))
            .height(Size::px(if visible { geometry.viewport_height } else { 0. }))
            .on_pointer_down(
                EventHandler::new(move |event: Event<PointerEventData>| {
                    scrollbar.press_track(&event);
                })
                .stacked(),
            )
            .on_mouse_down(
                EventHandler::new(move |event: Event<MouseEventData>| {
                    scrollbar.press_track_mouse(&event);
                })
                .stacked(),
            )
            .on_capture_global_pointer_move(
                EventHandler::new(move |event: Event<PointerEventData>| {
                    scrollbar.drag(&event);
                })
                .stacked(),
            )
            .on_capture_global_pointer_up(
                EventHandler::new(move |event: Event<PointerEventData>| {
                    scrollbar.release(&event);
                })
                .stacked(),
            )
            .maybe_child((visible && scroll.scrollbar_track()).then(|| {
                rect()
                    .position(Position::new_absolute().top(MARGIN).right(5.))
                    .width(Size::px(TRACK_WIDTH))
                    .height(Size::px(track_length))
                    .corner_radius(1.)
                    .background(style.track)
            }))
            .maybe_child(visible.then_some(thumb))
    }

    fn render_key(&self) -> DiffKey {
        DiffKey::U64(u64::from(self.scroll.auto_hide().to_bits()))
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Idle {
    since: State<Instant>,
    elapsed: State<bool>,
}

impl Idle {
    fn new(delay: Duration) -> Self {
        let since = State::create(Instant::now());
        let elapsed = State::create(false);
        let mut hidden = elapsed;
        let started = since;
        spawn(async move {
            loop {
                let waited = started.peek().elapsed();
                if waited >= delay {
                    if !*hidden.peek() {
                        hidden.set(true);
                    }
                    timer(delay).await;
                } else {
                    timer(delay - waited).await;
                }
            }
        });
        Self { since, elapsed }
    }
}

impl Idle {
    fn elapsed(&self) -> bool {
        *self.elapsed.read()
    }

    fn reset(&self) {
        let mut since = self.since;
        since.set(Instant::now());
        let mut elapsed = self.elapsed;
        elapsed.set_if_modified(false);
    }
}

/// The built-in scrollbar element appended to a viewport.
pub(crate) fn view(scroll: Scroll) -> impl IntoElement {
    ScrollbarView { scroll }
}

fn geometry(content: f32, viewport: f32, offset: f32) -> Option<Geometry> {
    let track = viewport - MARGIN * 2.;
    if viewport <= MIN_VIEWPORT || content <= viewport || track <= 0. {
        return None;
    }

    let minimum = if track > MIN_THUMB { MIN_THUMB } else { 0. };
    let thumb_length = (track * (viewport / content)).max(minimum).min(track);
    let range = content - viewport;
    let travel = track - thumb_length;
    let offset = offset.clamp(0., range);
    let thumb_offset = if travel > 0. { offset / range * travel } else { 0. };

    Some(Geometry { thumb_length, thumb_offset, travel, range, viewport_height: viewport })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scroll::{ScrollbarPlacement, use_scroll};
    use freya_testing::prelude::*;

    const VIEWPORT_WIDTH: f32 = 200.;
    const CONTENT: Color = Color::from_rgb(17, 88, 143);

    #[derive(Clone, Copy)]
    struct Fixture {
        viewport_height: f32,
        content_height: f32,
        auto_hide: f32,
        placement: ScrollbarPlacement,
        track: bool,
        flush: bool,
    }

    fn fixture(viewport_height: f32, content_height: f32) -> Fixture {
        Fixture {
            viewport_height,
            content_height,
            auto_hide: 0.,
            placement: ScrollbarPlacement::Overlay,
            track: true,
            flush: false,
        }
    }

    fn app(fixture: Fixture) -> impl IntoElement {
        let scroll = use_scroll()
            .with_auto_hide(fixture.auto_hide)
            .with_scrollbar_placement(fixture.placement)
            .with_scrollbar_track(fixture.track)
            .with_scrollbar_flush(fixture.flush);
        let content = scroll.content(
            rect()
                .width(Size::fill())
                .height(Size::px(fixture.content_height))
                .background(CONTENT)
                .child(label().text("Content")),
        );
        scroll.viewport(
            rect()
                .width(Size::px(VIEWPORT_WIDTH))
                .height(Size::px(fixture.viewport_height))
                .child(content),
        )
    }

    fn launch(fixture: Fixture) -> TestingRunner {
        TestingRunner::new(move || app(fixture), (300., 300.).into(), |_| {}, 1.).0
    }

    fn rect_with_color(runner: &TestingRunner, color: Color) -> Option<Area> {
        runner.find(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| {
                    matches!(&rect.style.background, Fill::Color(background) if *background == color)
                })
                .map(|_| node.layout().area)
        })
    }

    fn label_area(runner: &TestingRunner) -> Area {
        runner
            .find(|node, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == "Content")
                    .map(|_| node.layout().area)
            })
            .expect("content label")
    }

    fn content_width(runner: &TestingRunner) -> f32 {
        rect_with_color(runner, CONTENT).expect("content rect").size.width
    }

    fn track_area(runner: &TestingRunner) -> Option<Area> {
        rect_with_color(runner, Style::default().track)
    }

    fn thumb_area(runner: &TestingRunner) -> Option<Area> {
        rect_with_color(runner, Style::default().thumb)
    }

    #[test]
    fn geometry_follows_freya_scrollbar_rules() {
        let first = geometry(400., 100., 0.).expect("scrollbar with overflow");
        assert_eq!(first.thumb_length, 50.);
        assert_eq!(first.thumb_offset, 0.);
        assert_eq!(first.travel, 44.);

        let middle = geometry(400., 100., 75.).expect("scrollbar");
        assert_eq!(middle.thumb_offset, 11.);

        let bottom = geometry(400., 100., 9999.).expect("scrollbar");
        assert_eq!(bottom.thumb_offset, 44.);

        assert!(geometry(100., 100., 0.).is_none());
        assert!(geometry(400., 50., 0.).is_none());
        assert!(geometry(400., 51., 0.).is_some());
    }

    #[test]
    fn a_small_track_does_not_enforce_the_minimum_thumb() {
        for viewport in 51..=56 {
            let viewport = viewport as f32;
            let rules = geometry(viewport * 2., viewport, 0.).expect("scrollbar");
            assert!(rules.thumb_length < viewport - 6.);
            assert!(rules.travel > 0.);
        }
    }

    #[test]
    fn reserved_placement_always_reserves_the_scrollbar_gutter() {
        let mut overlay = launch(fixture(100., 300.));
        overlay.sync_and_update();
        assert_eq!(content_width(&overlay), VIEWPORT_WIDTH);
        assert!(track_area(&overlay).is_some());

        let mut reserved =
            launch(Fixture { placement: ScrollbarPlacement::Reserved, ..fixture(100., 300.) });
        reserved.sync_and_update();
        assert_eq!(content_width(&reserved), VIEWPORT_WIDTH - GUTTER_WIDTH);
        let track = track_area(&reserved).expect("track");
        assert!(track.origin.x >= VIEWPORT_WIDTH - GUTTER_WIDTH);

        let mut fitting =
            launch(Fixture { placement: ScrollbarPlacement::Reserved, ..fixture(100., 50.) });
        fitting.sync_and_update();
        assert_eq!(content_width(&fitting), VIEWPORT_WIDTH - GUTTER_WIDTH);
        assert!(track_area(&fitting).is_none());
    }

    #[test]
    fn trackless_flush_scrollbar_hugs_the_edge_and_hides_when_fitting() {
        let mut overflowing = launch(Fixture { track: false, flush: true, ..fixture(100., 300.) });
        overflowing.sync_and_update();
        assert!(track_area(&overflowing).is_none());
        let thumb = thumb_area(&overflowing).expect("thumb");
        let right = thumb.origin.x + thumb.size.width;
        assert!((right - VIEWPORT_WIDTH).abs() < 0.5, "thumb right was {right}");
        assert_eq!(content_width(&overflowing), VIEWPORT_WIDTH);

        let mut fitting = launch(Fixture { track: false, flush: true, ..fixture(100., 50.) });
        fitting.sync_and_update();
        assert!(thumb_area(&fitting).is_none());
        assert_eq!(content_width(&fitting), VIEWPORT_WIDTH);
    }

    #[test]
    fn dragging_the_thumb_scrolls_and_stops_after_release() {
        let mut runner = launch(fixture(100., 300.));
        runner.sync_and_update();

        let track = track_area(&runner).expect("track");
        let thumb = thumb_area(&runner).expect("thumb");
        assert_eq!(track.size.height, 94.);
        assert_eq!(thumb.size.height, 50.);
        let before = label_area(&runner).origin.y;
        let x = (thumb.origin.x + thumb.size.width / 2.) as f64;
        let press_y = (thumb.origin.y + 10.) as f64;

        runner.press_at((x, press_y));
        assert_eq!(label_area(&runner).origin.y, before);

        runner.move_cursor_to((x, press_y + 22.));
        let moved = label_area(&runner).origin.y;
        assert_eq!(before - moved, 100.);

        runner.move_cursor_to((x, press_y + 500.));
        let bottom = label_area(&runner).origin.y;
        assert_eq!(before - bottom, 200.);

        runner.move_cursor_to((x, press_y - 500.));
        let top = label_area(&runner).origin.y;
        assert_eq!(top, before);

        runner.move_cursor_to((x, press_y + 22.));
        let dragged = label_area(&runner).origin.y;
        assert_eq!(before - dragged, 100.);
        runner.release_at((x, press_y + 22.));
        runner.move_cursor_to((x, press_y + 200.));
        assert_eq!(label_area(&runner).origin.y, dragged);
    }

    #[test]
    fn pressing_the_track_places_the_thumb_and_starts_a_drag() {
        let mut runner = launch(fixture(300., 1000.));
        runner.sync_and_update();

        let track = track_area(&runner).expect("track");
        let thumb = thumb_area(&runner).expect("thumb");
        let before = label_area(&runner).origin.y;
        let x = (track.origin.x + track.size.width / 2.) as f64;
        let travel = track.size.height - thumb.size.height;
        let range = 1000. - 300.;
        let press = 200.;
        let expected = (press - MARGIN) / travel * range;

        runner.press_at((x, press as f64));
        let placed = label_area(&runner).origin.y;
        assert!((before - placed - expected).abs() < 0.01, "placed at {}", before - placed);

        runner.move_cursor_to((x, (press + 10.) as f64));
        let dragged = label_area(&runner).origin.y;
        assert!(before - dragged > expected + 20.);

        runner.release_at((x, (press + 10.) as f64));
        runner.move_cursor_to((x, (press + 30.) as f64));
        assert_eq!(label_area(&runner).origin.y, dragged);
    }

    #[test]
    fn auto_hide_hides_after_idle_and_wakes_on_activity() {
        let mut runner = launch(Fixture { auto_hide: 0.15, ..fixture(100., 300.) });
        runner.sync_and_update();
        assert!(track_area(&runner).is_some());

        runner.poll(Duration::from_millis(5), Duration::from_millis(25));
        assert!(track_area(&runner).is_some());

        runner.scroll_at((50., 50.), (0., -20.));
        runner.poll(Duration::from_millis(5), Duration::from_millis(200));
        assert!(track_area(&runner).is_none());

        runner.move_cursor_to((50., 50.));
        runner.poll(Duration::from_millis(5), Duration::from_millis(30));
        assert!(track_area(&runner).is_some());

        runner.move_cursor_to((195., 50.));
        runner.poll(Duration::from_millis(5), Duration::from_millis(220));
        assert!(track_area(&runner).is_some());

        runner.move_cursor_to((50., 50.));
        runner.poll(Duration::from_millis(5), Duration::from_millis(220));
        assert!(track_area(&runner).is_none());
    }

    #[test]
    fn auto_hide_hides_after_a_drag_released_outside_the_viewport() {
        let mut runner = launch(Fixture { auto_hide: 0.15, ..fixture(100., 300.) });
        runner.sync_and_update();
        let thumb = thumb_area(&runner).expect("thumb");
        let x = (thumb.origin.x + thumb.size.width / 2.) as f64;
        let y = (thumb.origin.y + 10.) as f64;

        runner.press_at((x, y));
        runner.move_cursor_to((250., 250.));
        runner.release_at((250., 250.));
        runner.poll(Duration::from_millis(5), Duration::from_millis(200));
        assert!(track_area(&runner).is_none());
    }

    #[test]
    fn auto_hide_is_disabled_for_zero_or_negative_seconds() {
        for auto_hide in [0., -1.] {
            let mut runner = launch(Fixture { auto_hide, ..fixture(100., 300.) });
            runner.sync_and_update();
            runner.poll(Duration::from_millis(5), Duration::from_millis(80));
            assert!(track_area(&runner).is_some());
        }
    }
}
