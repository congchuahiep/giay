//! A binding: one value and the callback told whenever it becomes different.
//!
//! TODO: add callback cancellation, controlled state, and change details like
//! UI-SDK's `createChange`.

use std::{cell::RefCell, rc::Rc};

use freya::prelude::*;

type Notify<T> = Rc<RefCell<Rc<dyn Fn(T)>>>;

/// A value and the callback notified whenever it changes to a different value.
pub struct Binding<T> {
    value: State<T>,
    notify: Notify<T>,
}

impl<T> Clone for Binding<T> {
    fn clone(&self) -> Self {
        Self { value: self.value, notify: self.notify.clone() }
    }
}

impl<T: Clone + PartialEq + 'static> Binding<T> {
    /// Replaces the value when it differs, then calls the callback with it.
    pub fn set(&self, next: T) {
        let mut value = self.value;
        if *value.peek() == next {
            return;
        }
        value.set(next.clone());
        let notify = self.notify.borrow().clone();
        notify(next);
    }

    /// A clone of the current value.
    pub fn value(&self) -> T {
        self.value.read().clone()
    }
}

/// A binding that starts at `initial` and calls `on_change` on every different
/// value.
pub fn use_binding<T: Clone + PartialEq + 'static>(
    initial: T,
    on_change: impl Fn(T) + 'static,
) -> Binding<T> {
    let value = use_state(|| initial);
    let notify: Notify<T> = use_hook(|| {
        let none: Rc<dyn Fn(T)> = Rc::new(|_| {});
        Rc::new(RefCell::new(none))
    });
    *notify.borrow_mut() = Rc::new(on_change);
    Binding { value, notify }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya_testing::prelude::*;

    #[derive(PartialEq)]
    struct Probe {
        prefix: &'static str,
        key: DiffKey,
    }

    impl KeyExt for Probe {
        fn key_mut(&mut self) -> &mut DiffKey {
            &mut self.key
        }
    }

    impl Component for Probe {
        fn render(&self) -> impl IntoElement {
            let log = use_consume::<State<Vec<String>>>();
            let prefix = self.prefix;
            let binding = use_binding(0, move |value| {
                let mut log = log;
                log.write().push(format!("{prefix}:{value}"));
            });
            let on_press = move |_: Event<PressEventData>| binding.set(1);

            rect().on_press(on_press).child("press")
        }

        fn render_key(&self) -> DiffKey {
            self.key.clone().or(self.default_key())
        }
    }

    fn probe_app() -> impl IntoElement {
        let prefix = use_state(|| "first");

        let on_switch = {
            let mut prefix = prefix;
            move |_: Event<PressEventData>| prefix.set("second")
        };

        rect()
            .expanded()
            .child(Probe { prefix: *prefix.read(), key: DiffKey::None })
            .child(rect().on_press(on_switch).child("switch"))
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
        runner.click_cursor((x, y));
        runner.sync_and_update();
    }

    #[test]
    fn set_calls_the_latest_callback() {
        let (mut runner, log) = TestingRunner::new(
            probe_app,
            (300., 300.).into(),
            |runner| runner.provide_root_context(|| State::create(Vec::<String>::new())),
            1.,
        );
        runner.sync_and_update();

        click_label(&mut runner, "switch");
        click_label(&mut runner, "press");

        assert_eq!(*log.peek(), vec!["second:1".to_string()]);
    }
}
