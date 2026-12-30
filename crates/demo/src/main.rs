//! User pickers assembled from behaviors: popup, listbox, selection, binding,
//! and scroll, inside a fixed sidebar next to a scrollable page.

use freya::prelude::*;
use ui_behaviours::{
    Listbox, Popup, Scroll, ScrollPadding, Selection, use_binding, use_listbox, use_popup,
    use_scroll, use_scroll_reveal, use_selection,
};

const PAGE: Color = Color::from_rgb(245, 245, 243);
const SIDEBAR: Color = Color::from_rgb(250, 250, 248);
const CARD: Color = Color::from_rgb(234, 234, 230);
const TEXT: Color = Color::from_rgb(40, 40, 38);
const MUTED: Color = Color::from_rgb(115, 115, 110);
const SURFACE: Color = Color::from_rgb(255, 255, 255);
const BORDER: Color = Color::from_rgb(214, 214, 210);
const HIGHLIGHT: Color = Color::from_rgb(232, 240, 254);
const AVATAR: [Color; 4] = [
    Color::from_rgb(120, 160, 230),
    Color::from_rgb(240, 160, 120),
    Color::from_rgb(140, 200, 160),
    Color::from_rgb(190, 150, 230),
];

/// A person the picker can choose.
#[derive(Clone, Debug, PartialEq)]
struct Person {
    id: &'static str,
    name: &'static str,
}

const PEOPLE: &[Person] = &[
    Person { id: "u_alice", name: "Alice" },
    Person { id: "u_bao", name: "Bảo" },
    Person { id: "u_chi", name: "Chi" },
    Person { id: "u_dung", name: "Dũng" },
    Person { id: "u_en", name: "En" },
    Person { id: "u_giang", name: "Giang" },
    Person { id: "u_ha", name: "Hà" },
    Person { id: "u_minh", name: "Minh" },
    Person { id: "u_ngoc", name: "Ngọc" },
    Person { id: "u_phuong", name: "Phương" },
];

fn main() {
    launch(LaunchConfig::new().with_window(
        WindowConfig::new(app).with_title("User Picker - behavior pieces").with_size(1120., 640.),
    ));
}

fn app() -> impl IntoElement {
    let non_modal_chosen: State<Option<Person>> = use_state(|| None);
    let modal_chosen: State<Option<Person>> = use_state(|| None);
    let sidebar_non_modal_chosen: State<Option<Person>> = use_state(|| None);
    let sidebar_modal_chosen: State<Option<Person>> = use_state(|| None);
    let scroll = use_scroll();

    let on_non_modal = {
        let mut chosen = non_modal_chosen;
        EventHandler::new(move |value: Option<Person>| chosen.set(value))
    };
    let on_modal = {
        let mut chosen = modal_chosen;
        EventHandler::new(move |value: Option<Person>| chosen.set(value))
    };
    let on_sidebar_non_modal = {
        let mut chosen = sidebar_non_modal_chosen;
        EventHandler::new(move |value: Option<Person>| chosen.set(value))
    };
    let on_sidebar_modal = {
        let mut chosen = sidebar_modal_chosen;
        EventHandler::new(move |value: Option<Person>| chosen.set(value))
    };

    let non_modal_status = {
        let chosen = non_modal_chosen.read();
        status("non-modal", chosen.as_ref())
    };
    let modal_status = {
        let chosen = modal_chosen.read();
        status("modal", chosen.as_ref())
    };
    let sidebar_non_modal_status = {
        let chosen = sidebar_non_modal_chosen.read();
        status("sidebar non-modal", chosen.as_ref())
    };
    let sidebar_modal_status = {
        let chosen = sidebar_modal_chosen.read();
        status("sidebar modal", chosen.as_ref())
    };

    let content = scroll.content(
        rect()
            .width(Size::fill())
            .vertical()
            .cross_align(Alignment::Center)
            .padding(Gaps::new_all(32.))
            .spacing(24.)
            .child(label().font_size(26.).text("User Picker"))
            .child(
                label()
                    .font_size(13.)
                    .color(MUTED)
                    .text("Scroll this page, or scroll the ten-person list inside a picker."),
            )
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Start)
                    .spacing(24.)
                    .child(
                        rect()
                            .vertical()
                            .cross_align(Alignment::Center)
                            .spacing(10.)
                            .child(UserPicker::new("Non-modal", "k", false, on_non_modal))
                            .child(label().font_size(13.).color(MUTED).text(non_modal_status)),
                    )
                    .child(
                        rect()
                            .vertical()
                            .cross_align(Alignment::Center)
                            .spacing(10.)
                            .child(UserPicker::new("Modal", "m", true, on_modal))
                            .child(label().font_size(13.).color(MUTED).text(modal_status)),
                    ),
            )
            .children((1..=6).map(|index| {
                rect()
                    .key(index)
                    .width(Size::fill())
                    .height(Size::px(120.))
                    .vertical()
                    .spacing(6.)
                    .padding(Gaps::new_all(16.))
                    .corner_radius(10.)
                    .background(CARD)
                    .child(label().font_size(14.).text(format!("Scroll section {index}")))
                    .child(
                        label()
                            .font_size(12.)
                            .color(MUTED)
                            .text("Viewport content behind the sidebar."),
                    )
            }))
            .child(label().font_size(12.).color(MUTED).text("End of content")),
    );

    rect()
        .expanded()
        .background(PAGE)
        .color(TEXT)
        .horizontal()
        .content(Content::Flex)
        .child(
            scroll.viewport(
                rect().width(Size::flex(1.)).height(Size::fill()).child(content),
            ),
        )
        .child(
            rect()
                .width(Size::px(320.))
                .height(Size::fill())
                .vertical()
                .spacing(12.)
                .padding(Gaps::new_all(20.))
                .background(SIDEBAR)
                .border(Border::new().fill(BORDER).width(1.))
                .child(label().font_size(18.).text("Sidebar"))
                .child(
                    label()
                        .font_size(12.)
                        .color(MUTED)
                        .text("Fixed on the right."),
                )
                .child(
                    rect()
                        .width(Size::fill())
                        .vertical()
                        .cross_align(Alignment::Center)
                        .spacing(8.)
                        .child(UserPicker::new("Sidebar non-modal", "j", false, on_sidebar_non_modal))
                        .child(label().font_size(13.).color(MUTED).text(sidebar_non_modal_status)),
                )
                .child(
                    rect()
                        .width(Size::fill())
                        .vertical()
                        .cross_align(Alignment::Center)
                        .spacing(8.)
                        .child(UserPicker::new("Sidebar modal", "b", true, on_sidebar_modal))
                        .child(label().font_size(13.).color(MUTED).text(sidebar_modal_status)),
                )
                .child(
                    label()
                        .font_size(12.)
                        .color(MUTED)
                        .text(
                            "The non-modal picker lets the page scroll. The modal picker uses a backdrop that blocks it.",
                        ),
                ),
        )
}

fn status(name: &str, chosen: Option<&Person>) -> String {
    chosen.map_or_else(|| format!("{name}: chưa chọn"), |person| format!("{name}: {}", person.name))
}

/// The picker: a trigger, a scrollable list of people, and the chosen person.
#[derive(PartialEq)]
struct UserPicker {
    title: &'static str,
    open_key: &'static str,
    modal: bool,
    on_change: EventHandler<Option<Person>>,
    key: DiffKey,
}

impl UserPicker {
    fn new(
        title: &'static str,
        open_key: &'static str,
        modal: bool,
        on_change: EventHandler<Option<Person>>,
    ) -> Self {
        Self { title, open_key, modal, on_change, key: DiffKey::None }
    }
}

impl KeyExt for UserPicker {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for UserPicker {
    fn render(&self) -> impl IntoElement {
        let on_change = self.on_change.clone();
        let binding = use_binding(None::<Person>, move |value| on_change.call(value));
        let selection = use_selection(binding);
        let popup = use_popup().with_backdrop(self.modal.then_some(Color::from_argb(80, 0, 0, 0)));
        let listbox = use_listbox(PEOPLE.len());
        let scroll = use_scroll();
        let open_key = self.open_key;

        let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
        let highlighted = listbox.highlighted();
        let selected = selection.value();
        let trigger_text = selected
            .as_ref()
            .map_or_else(|| "Chọn người".to_string(), |person| person.name.to_string());
        let description = if self.modal {
            "click ra ngoài: backdrop chặn"
        } else {
            "click ngoài: đóng; scroll: cho phép"
        };
        let hint = format!("Ctrl+{} · ↑↓ · Enter · Esc", open_key.to_uppercase());

        let on_trigger_press = {
            let selection = selection.clone();
            move |event: Event<PressEventData>| {
                event.stop_propagation();
                if popup.is_open() {
                    popup.close();
                } else {
                    open_picker(&selection, &listbox, &popup);
                }
            }
        };
        let on_window_key_down = {
            let selection = selection.clone();
            move |event: Event<KeyboardEventData>| {
                let opens = event.modifiers.contains(Modifiers::CONTROL)
                    && event.try_as_str().is_some_and(|key| key.eq_ignore_ascii_case(open_key));

                if !popup.is_open() {
                    if opens {
                        open_picker(&selection, &listbox, &popup);
                        event.prevent_default();
                        event.stop_propagation();
                    }
                    return;
                }

                if popup.on_key(&event.key) {
                    event.prevent_default();
                    event.stop_propagation();
                    return;
                }

                if listbox.handle_key(&event.key, &event.modifiers) {
                    event.prevent_default();
                    event.stop_propagation();
                    return;
                }

                if event.key == Key::Named(NamedKey::Enter) && event.modifiers.is_empty() {
                    let Some(person) = listbox.highlighted().and_then(|index| PEOPLE.get(index))
                    else {
                        return;
                    };
                    commit(&selection, &popup, person);
                    event.prevent_default();
                    event.stop_propagation();
                }
            }
        };

        let items = PEOPLE.iter().enumerate().map(|(index, person)| {
            let is_highlighted = highlighted == Some(index);
            let is_selected = selected.as_ref() == Some(person);
            let on_item_press = {
                let chosen = (*person).clone();
                let selection = selection.clone();
                EventHandler::new(move |event: Event<PressEventData>| {
                    event.stop_propagation();
                    commit(&selection, &popup, &chosen);
                })
            };

            PersonRow::new(
                scroll,
                (*person).clone(),
                index,
                is_highlighted,
                is_selected,
                on_item_press,
            )
            .key(person.id)
        });

        rect()
            .width(Size::px(280.))
            .vertical()
            .cross_align(Alignment::Center)
            .spacing(8.)
            .on_global_key_down(on_window_key_down)
            .child(label().font_size(18.).text(self.title))
            .child(label().font_size(12.).color(MUTED).text(description))
            .child(label().font_size(12.).color(MUTED).text(hint))
            .child(
                popup
                    .trigger(
                        rect()
                            .width(Size::px(260.))
                            .height(Size::px(40.))
                            .horizontal()
                            .content(Content::Flex)
                            .cross_align(Alignment::Center)
                            .spacing(8.)
                            .padding(Gaps::new_all(10.))
                            .corner_radius(8.)
                            .background(SURFACE)
                            .border(Border::new().fill(BORDER).width(1.))
                            .cursor(CursorIcon::Pointer),
                    )
                    .on_press(on_trigger_press)
                    .child(label().font_size(15.).text(trigger_text))
                    .child(rect().width(Size::flex(1.)))
                    .child(label().font_size(11.).color(MUTED).text("▾")),
            )
            .maybe_child(
                popup.panel(
                    rect()
                        .width(Size::px(260.))
                        .padding(Gaps::new_all(6.))
                        .background(SURFACE)
                        .corner_radius(10.)
                        .border(Border::new().fill(BORDER).width(1.))
                        .shadow(Shadow::new().y(6.).blur(18.).color((0, 0, 0, 0.18)))
                        .child(
                            scroll.viewport(
                                rect().width(Size::fill()).max_height(Size::px(240.)).child(
                                    scroll.content(
                                        rect()
                                            .width(Size::fill())
                                            .vertical()
                                            .spacing(2.)
                                            .children(items),
                                    ),
                                ),
                            ),
                        ),
                    bounds,
                ),
            )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// One person in the picker list.
#[derive(PartialEq)]
struct PersonRow {
    scroll: Scroll,
    person: Person,
    index: usize,
    highlighted: bool,
    selected: bool,
    on_press: EventHandler<Event<PressEventData>>,
    key: DiffKey,
}

impl PersonRow {
    fn new(
        scroll: Scroll,
        person: Person,
        index: usize,
        highlighted: bool,
        selected: bool,
        on_press: EventHandler<Event<PressEventData>>,
    ) -> Self {
        Self { scroll, person, index, highlighted, selected, on_press, key: DiffKey::None }
    }
}

impl KeyExt for PersonRow {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for PersonRow {
    fn render(&self) -> impl IntoElement {
        let reveal = use_scroll_reveal(self.scroll, self.highlighted, ScrollPadding::all(8.));
        let on_press = self.on_press.clone();

        reveal.attach(
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::Flex)
                .cross_align(Alignment::Center)
                .spacing(10.)
                .padding(Gaps::new_all(8.))
                .corner_radius(6.)
                .cursor(CursorIcon::Pointer)
                .background(if self.highlighted { HIGHLIGHT } else { Color::TRANSPARENT })
                .on_press(on_press)
                .child(
                    rect()
                        .width(Size::px(28.))
                        .height(Size::px(28.))
                        .corner_radius(14.)
                        .background(AVATAR[self.index % AVATAR.len()])
                        .center()
                        .child(
                            label()
                                .font_size(13.)
                                .color(Color::WHITE)
                                .text(initial(self.person.name)),
                        ),
                )
                .child(label().font_size(15.).text(self.person.name))
                .child(rect().width(Size::flex(1.)))
                .maybe_child(self.selected.then_some(label().font_size(15.).text("✓"))),
        )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// Opens the popup with the highlight on the chosen person, or on the first item.
fn open_picker(selection: &Selection<Person>, listbox: &Listbox, popup: &Popup) {
    let current =
        selection.value().and_then(|person| PEOPLE.iter().position(|item| *item == person));
    listbox.focus(current);
    popup.open();
}

/// Chooses `person` and closes the popup.
fn commit(selection: &Selection<Person>, popup: &Popup, person: &Person) {
    selection.select(person.clone());
    popup.close();
}

/// The first letter of `name`, uppercased.
fn initial(name: &str) -> String {
    name.chars().next().map(|letter| letter.to_uppercase().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use freya_testing::prelude::*;

    fn launch_demo() -> TestingRunner {
        TestingRunner::new(app, (1120., 640.).into(), |_| {}, 1.).0
    }

    fn label_exists(runner: &TestingRunner, text: &str) -> bool {
        runner
            .find(|_, element| Label::try_downcast(element).filter(|label| label.text == text))
            .is_some()
    }

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| node.layout().area)
        })
    }

    fn press_ctrl(runner: &mut TestingRunner, key: &str) {
        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Character(key.into()),
            code: Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        for _ in 0..3 {
            runner.sync_and_update();
        }
    }

    #[test]
    fn arrow_keys_highlight_and_enter_chooses() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        assert!(label_exists(&runner, "non-modal: chưa chọn"));
        assert!(label_exists(&runner, "modal: chưa chọn"));
        assert!(!label_exists(&runner, "Alice"));

        press_ctrl(&mut runner, "k");
        assert!(label_exists(&runner, "Alice"));

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        runner.press_key(Key::Named(NamedKey::Enter));
        for _ in 0..3 {
            runner.sync_and_update();
        }

        assert!(label_exists(&runner, "non-modal: Bảo"));
        assert!(label_exists(&runner, "modal: chưa chọn"));
        assert!(!label_exists(&runner, "Alice"));
    }

    #[test]
    fn escape_closes_and_reopening_starts_from_the_chosen_person() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        runner.press_key(Key::Named(NamedKey::Enter));
        runner.sync_and_update();
        assert!(label_exists(&runner, "non-modal: Bảo"));

        press_ctrl(&mut runner, "k");
        runner.press_key(Key::Named(NamedKey::Escape));
        for _ in 0..3 {
            runner.sync_and_update();
        }
        assert!(!label_exists(&runner, "Alice"));

        press_ctrl(&mut runner, "k");
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        runner.press_key(Key::Named(NamedKey::Enter));
        runner.sync_and_update();
        assert!(label_exists(&runner, "non-modal: Chi"));
    }

    #[test]
    fn clicking_a_person_chooses_it_and_closes_the_panel() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        let area = label_area(&runner, "Dũng").expect("the popup shows Dũng");
        let x = (area.origin.x + area.size.width / 2.) as f64;
        let y = (area.origin.y + area.size.height / 2.) as f64;
        runner.click_cursor((x, y));
        for _ in 0..3 {
            runner.sync_and_update();
        }

        assert!(label_exists(&runner, "non-modal: Dũng"));
        assert!(!label_exists(&runner, "Alice"));
    }

    fn surface_area(runner: &TestingRunner, tall: bool) -> Option<Area> {
        runner.find(|node, element| {
            let rect = Rect::try_downcast(element)?;
            let Fill::Color(background) = &rect.style.background else {
                return None;
            };
            if *background != SURFACE {
                return None;
            }
            let area = node.layout().area;
            ((area.size.height > 100.) == tall).then_some(area)
        })
    }

    #[test]
    fn indicator_labels_stay_inside_their_boxes() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        let trigger = surface_area(&runner, false).expect("the trigger box");
        let arrow = label_area(&runner, "▾").expect("the trigger arrow");
        assert!(arrow.origin.x >= trigger.origin.x);
        assert!(arrow.origin.x + arrow.size.width <= trigger.origin.x + trigger.size.width);

        press_ctrl(&mut runner, "k");
        let item = label_area(&runner, "Dũng").expect("the Dũng item");
        let x = (item.origin.x + item.size.width / 2.) as f64;
        let y = (item.origin.y + item.size.height / 2.) as f64;
        runner.click_cursor((x, y));
        for _ in 0..3 {
            runner.sync_and_update();
        }
        press_ctrl(&mut runner, "k");

        let panel = surface_area(&runner, true).expect("the panel box");
        let check = label_area(&runner, "✓").expect("the selected check mark");
        assert!(check.origin.x >= panel.origin.x);
        assert!(check.origin.x + check.size.width <= panel.origin.x + panel.size.width);
        assert!(check.origin.y >= panel.origin.y);
        assert!(check.origin.y + check.size.height <= panel.origin.y + panel.size.height);
    }

    #[test]
    fn clicking_outside_closes_the_popup() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        assert!(label_exists(&runner, "Alice"));

        runner.click_cursor((10., 10.));
        for _ in 0..3 {
            runner.sync_and_update();
        }

        assert!(!label_exists(&runner, "Alice"));
        assert!(label_exists(&runner, "non-modal: chưa chọn"));
    }

    #[test]
    fn modal_backdrop_blocks_the_picker_behind_it() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "m");
        assert!(label_exists(&runner, "Alice"));

        let trigger = sidebar_trigger_areas(&runner)
            .into_iter()
            .next()
            .expect("the sidebar non-modal picker trigger");
        let x = (trigger.origin.x + trigger.size.width / 2.) as f64;
        let y = (trigger.origin.y + trigger.size.height / 2.) as f64;
        runner.click_cursor((x, y));
        for _ in 0..3 {
            runner.sync_and_update();
        }

        assert!(!label_exists(&runner, "Alice"));
        assert!(label_exists(&runner, "non-modal: chưa chọn"));
        assert!(label_exists(&runner, "modal: chưa chọn"));
    }

    #[test]
    fn page_content_scrolls_with_the_wheel() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        let before = label_area(&runner, "Scroll section 2").expect("section 2");
        runner.scroll((600., 550.), (0., -100.));
        let after = label_area(&runner, "Scroll section 2").expect("section 2");

        assert_eq!(before.origin.y - after.origin.y, 100.);
    }

    #[test]
    fn popup_list_scrolls_without_moving_the_panel() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        let panel_before = surface_area(&runner, true).expect("the panel box");
        let first_before = label_area(&runner, "Alice").expect("first person");
        let last_before = label_area(&runner, "Phương").expect("last person");
        assert!(last_before.origin.y > panel_before.origin.y + panel_before.size.height);

        let x = (first_before.origin.x + first_before.size.width / 2.) as f64;
        let y = (first_before.origin.y + first_before.size.height / 2.) as f64;
        runner.scroll((x, y), (0., -100.));

        let panel_after = surface_area(&runner, true).expect("the panel box");
        let first_after = label_area(&runner, "Alice").expect("first person");
        let last_after = label_area(&runner, "Phương").expect("last person");
        assert_eq!(panel_before.origin, panel_after.origin);
        assert!(panel_after.size.height <= 260.);
        assert_eq!(first_before.origin.y - first_after.origin.y, 100.);
        assert_eq!(last_before.origin.y - last_after.origin.y, 100.);
    }

    #[test]
    fn scrolling_past_the_popup_list_end_keeps_the_page_still() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        let page_before = label_area(&runner, "Scroll section 2").expect("section 2");
        let first_before = label_area(&runner, "Alice").expect("first person");
        let x = (first_before.origin.x + first_before.size.width / 2.) as f64;
        let y = (first_before.origin.y + first_before.size.height / 2.) as f64;

        runner.scroll((x, y), (0., -1000.));
        let first_after = label_area(&runner, "Alice").expect("first person");
        assert!(first_after.origin.y < first_before.origin.y);

        runner.scroll((x, y), (0., -100.));
        let page_after = label_area(&runner, "Scroll section 2").expect("section 2");
        assert_eq!(page_before.origin.y, page_after.origin.y);
    }

    #[test]
    fn arrow_keys_scroll_the_picker_list_into_view() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        let panel = surface_area(&runner, true).expect("the panel box");
        let target_before = label_area(&runner, "Hà").expect("the sixth person");
        let alice_before = label_area(&runner, "Alice").expect("the first person");
        assert!(target_before.origin.y >= panel.origin.y + panel.size.height);

        for _ in 0..6 {
            runner.press_key(Key::Named(NamedKey::ArrowDown));
        }
        for _ in 0..2 {
            runner.sync_and_update();
        }

        let target_after = label_area(&runner, "Hà").expect("the sixth person");
        let alice_after = label_area(&runner, "Alice").expect("the first person");
        assert!(target_after.origin.y >= panel.origin.y + 6.);
        assert!(
            target_after.origin.y + target_after.size.height
                <= panel.origin.y + panel.size.height - 6.
        );
        let scrolled = alice_before.origin.y - alice_after.origin.y;
        assert!(scrolled > 0. && scrolled < 200.);

        for _ in 0..6 {
            runner.press_key(Key::Named(NamedKey::ArrowUp));
        }
        for _ in 0..2 {
            runner.sync_and_update();
        }
        let alice_back = label_area(&runner, "Alice").expect("the first person");
        assert!(alice_back.origin.y >= panel.origin.y + 6.);
        assert!(
            alice_back.origin.y + alice_back.size.height <= panel.origin.y + panel.size.height - 6.
        );
    }

    #[test]
    fn reopening_scrolls_to_the_chosen_person() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        for _ in 0..9 {
            runner.press_key(Key::Named(NamedKey::ArrowDown));
        }
        for _ in 0..2 {
            runner.sync_and_update();
        }
        runner.press_key(Key::Named(NamedKey::Enter));
        for _ in 0..3 {
            runner.sync_and_update();
        }
        assert!(label_exists(&runner, "non-modal: Phương"));

        press_ctrl(&mut runner, "k");
        let panel = surface_area(&runner, true).expect("the panel box");
        let visible = runner
            .find_many(|node, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == "Phương")
                    .map(|_| node.layout().area)
            })
            .into_iter()
            .any(|area| {
                area.origin.y >= panel.origin.y + 6.
                    && area.origin.y + area.size.height <= panel.origin.y + panel.size.height - 6.
            });
        assert!(visible, "the chosen row is not inside the panel");
    }

    #[test]
    fn modal_popup_list_still_scrolls() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "m");
        let first_before = label_area(&runner, "Alice").expect("first person");
        let page_before = label_area(&runner, "Scroll section 2").expect("section 2");
        let x = (first_before.origin.x + first_before.size.width / 2.) as f64;
        let y = (first_before.origin.y + first_before.size.height / 2.) as f64;
        runner.scroll((x, y), (0., -100.));

        let first_after = label_area(&runner, "Alice").expect("first person");
        let page_after = label_area(&runner, "Scroll section 2").expect("section 2");
        assert_eq!(first_before.origin.y - first_after.origin.y, 100.);
        assert_eq!(page_before.origin.y, page_after.origin.y);
    }

    #[test]
    fn open_popup_blocks_or_allows_page_scroll() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        press_ctrl(&mut runner, "k");
        let before = label_area(&runner, "Scroll section 2").expect("section 2");
        runner.scroll((600., 550.), (0., -100.));
        let after = label_area(&runner, "Scroll section 2").expect("section 2");
        assert_eq!(before.origin.y - after.origin.y, 100.);

        let mut runner = launch_demo();
        runner.sync_and_update();
        press_ctrl(&mut runner, "m");
        let before = label_area(&runner, "Scroll section 2").expect("section 2");
        runner.scroll((600., 550.), (0., -100.));
        let after = label_area(&runner, "Scroll section 2").expect("section 2");
        assert_eq!(before.origin.y, after.origin.y);
    }

    fn trigger_areas(runner: &TestingRunner) -> Vec<Area> {
        let mut areas: Vec<Area> = runner.find_many(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == "Chọn người")
                .map(|_| node.layout().area)
        });
        areas.sort_by(|a, b| a.origin.y.partial_cmp(&b.origin.y).unwrap());
        areas
    }

    fn sidebar_trigger_areas(runner: &TestingRunner) -> Vec<Area> {
        trigger_areas(runner).into_iter().filter(|area| area.origin.x >= 800.).collect()
    }

    fn content_trigger_areas(runner: &TestingRunner) -> Vec<Area> {
        trigger_areas(runner).into_iter().filter(|area| area.origin.x < 800.).collect()
    }

    fn click_trigger_and_close(runner: &mut TestingRunner, trigger: Area) {
        let x = (trigger.origin.x + trigger.size.width / 2.) as f64;
        let y = (trigger.origin.y + trigger.size.height / 2.) as f64;
        runner.click_cursor((x, y));
        for _ in 0..3 {
            runner.sync_and_update();
        }
        assert!(label_exists(runner, "Alice"));

        runner.press_key(Key::Named(NamedKey::Escape));
        for _ in 0..3 {
            runner.sync_and_update();
        }
        assert!(!label_exists(runner, "Alice"));
    }

    #[test]
    fn sidebar_pickers_open_from_their_buttons() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        let triggers = sidebar_trigger_areas(&runner);
        assert_eq!(triggers.len(), 2);
        assert!(triggers.iter().all(|area| area.origin.x < 1120.));

        for trigger in triggers {
            click_trigger_and_close(&mut runner, trigger);
        }
    }

    #[test]
    fn content_pickers_open_from_their_buttons() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        let triggers = content_trigger_areas(&runner);
        assert_eq!(triggers.len(), 2);

        for trigger in triggers {
            click_trigger_and_close(&mut runner, trigger);
        }
    }

    #[test]
    fn page_scrollbar_thumb_drags_and_track_click_jumps() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        let before = label_area(&runner, "Scroll section 2").expect("section 2");
        let x = 792.;
        let y = 15.;

        runner.press_cursor((x, y));
        runner.move_cursor((x, y + 40.));
        let dragged = label_area(&runner, "Scroll section 2").expect("section 2");
        assert!(before.origin.y - dragged.origin.y > 0.);

        runner.release_cursor((x, y + 40.));
        runner.move_cursor((x, y + 120.));
        assert_eq!(
            label_area(&runner, "Scroll section 2").expect("section 2").origin.y,
            dragged.origin.y,
        );

        runner.click_cursor((x, 500.));
        let jumped = label_area(&runner, "Scroll section 2").expect("section 2");
        assert!(jumped.origin.y < dragged.origin.y);
    }

    #[test]
    fn sidebar_stays_fixed_while_the_page_scrolls() {
        let mut runner = launch_demo();
        runner.sync_and_update();

        let picker_before = label_area(&runner, "Sidebar non-modal").expect("sidebar picker title");
        let content_before = label_area(&runner, "Scroll section 2").expect("section 2");
        runner.scroll((600., 550.), (0., -100.));
        let picker_after = label_area(&runner, "Sidebar non-modal").expect("sidebar picker title");
        let content_after = label_area(&runner, "Scroll section 2").expect("section 2");

        assert_eq!(picker_before.origin, picker_after.origin);
        assert!(picker_before.origin.x >= 800. && picker_before.origin.x < 1120.);
        assert_eq!(content_before.origin.y - content_after.origin.y, 100.);
    }
}
