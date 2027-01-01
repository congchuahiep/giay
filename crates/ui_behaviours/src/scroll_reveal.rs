//! Revealing a target inside a scroll viewport when a trigger changes.
//!
//! `Scroll` owns the offset and reveal calculation; these hooks own when to
//! reveal, tracking triggers and waiting for measured target areas.

use std::{cell::RefCell, rc::Rc};

use freya::prelude::*;

use crate::scroll::{RevealOptions, Scroll};
use crate::utils::attach::AttachBehavior;

/// A handle that reveals a target when its trigger changes, or when a
/// measured area arrives while a reveal is waiting.
#[derive(Clone)]
pub struct ScrollReveal {
    scroll: Scroll,
    state: Rc<RefCell<RevealState>>,
}

struct RevealState {
    area: Option<Area>,
    options: RevealOptions,
    pending: bool,
    resolver: Option<Rc<dyn Fn() -> Option<Area>>>,
}

impl ScrollReveal {
    /// Attaches an `on_sized` handler to `element` so its measured area is
    /// used as the reveal target.
    pub fn attach<T>(&self, element: T) -> T
    where
        T: EventHandlersExt + LayoutExt,
    {
        self.attach_to(element)
    }

    /// Evaluates the target area resolver and reveals it when a trigger is
    /// waiting.
    pub fn refresh(&self) {
        let Some(resolver) = self.state.borrow().resolver.clone() else {
            return;
        };
        if let Some(area) = resolver() {
            self.area_ready(area);
        }
    }
}

impl<T> AttachBehavior<T> for ScrollReveal
where
    T: EventHandlersExt + LayoutExt,
{
    fn attach_to(&self, element: T) -> T {
        let reveal = self.clone();
        element.on_sized(
            EventHandler::new(move |event: Event<SizedEventData>| {
                reveal.area_ready(event.area);
            })
            .stacked(),
        )
    }
}

impl ScrollReveal {
    fn area_ready(&self, area: Area) {
        let options = {
            let mut state = self.state.borrow_mut();
            state.area = Some(area);
            if !state.pending {
                return;
            }
            state.pending = false;
            state.options
        };
        self.scroll.reveal(area, options);
    }

    fn trigger(&self, active: bool) {
        let (resolver, area) = {
            let mut state = self.state.borrow_mut();
            if !active {
                state.pending = false;
                return;
            }
            state.pending = true;
            (state.resolver.clone(), state.area)
        };
        let area = match resolver {
            Some(resolver) => resolver(),
            None => area,
        };
        if let Some(area) = area {
            self.area_ready(area);
        }
    }
}

/// Reveals an attached element when `active` is true on mount or changes
/// from false to true.
///
/// Attach the returned handle to the element with [`ScrollReveal::attach`].
/// The element's laid-out area is the reveal target. Staying active does not
/// reveal again until it becomes inactive and active again.
pub fn use_scroll_reveal(
    scroll: Scroll,
    active: bool,
    options: impl Into<RevealOptions>,
) -> ScrollReveal {
    use_scroll_reveal_with(
        scroll,
        active.then_some(()),
        None::<fn() -> Option<Area>>,
        options.into(),
    )
}

/// Reveals the area returned by `area` when `trigger` is `Some` on mount or
/// changes to a different key.
///
/// `area` is evaluated after layout, so it can read the latest measured
/// paragraph or element area. Call [`ScrollReveal::refresh`] when that area
/// changes outside a trigger change. Trigger `None` cancels a pending reveal.
pub fn use_scroll_reveal_when<K>(
    scroll: Scroll,
    trigger: Option<K>,
    area: impl Fn() -> Option<Area> + 'static,
    options: impl Into<RevealOptions>,
) -> ScrollReveal
where
    K: Clone + PartialEq + 'static,
{
    use_scroll_reveal_with(scroll, trigger, Some(area), options.into())
}

fn use_scroll_reveal_with<K, F>(
    scroll: Scroll,
    trigger: Option<K>,
    area: Option<F>,
    options: RevealOptions,
) -> ScrollReveal
where
    K: Clone + PartialEq + 'static,
    F: Fn() -> Option<Area> + 'static,
{
    let state = use_hook(|| {
        Rc::new(RefCell::new(RevealState { area: None, options, pending: false, resolver: None }))
    });
    let reveal = ScrollReveal { scroll, state };
    {
        let mut state = reveal.state.borrow_mut();
        state.options = options;
        state.resolver = area.map(|resolver| Rc::new(resolver) as Rc<dyn Fn() -> Option<Area>>);
    }
    let effect = reveal.clone();
    use_side_effect_with_deps(&trigger, move |trigger| {
        effect.trigger(trigger.is_some());
    });
    reveal
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scroll::{ScrollPadding, use_scroll};
    use freya_testing::prelude::*;

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| node.layout().area)
        })
    }

    fn reveal_hook_app() -> impl IntoElement {
        let scroll = use_scroll();
        let reveal = use_scroll_reveal(scroll, true, ScrollPadding::all(10.));
        let content = scroll.content(
            rect()
                .width(Size::fill())
                .height(Size::px(350.))
                .vertical()
                .child(rect().height(Size::px(250.)))
                .child(
                    reveal
                        .attach(rect().height(Size::px(30.)).width(Size::fill()))
                        .child(label().text("Target")),
                )
                .child(rect().height(Size::px(70.))),
        );
        scroll.viewport(rect().width(Size::px(200.)).height(Size::px(100.)).child(content))
    }

    #[test]
    fn an_active_element_reveals_when_it_mounts() {
        let mut runner = TestingRunner::new(reveal_hook_app, (200., 200.).into(), |_| {}, 1.).0;
        for _ in 0..4 {
            runner.sync_and_update();
        }

        let target = label_area(&runner, "Target").expect("target label");
        assert_eq!(target.origin.y, 60.);
    }
}
