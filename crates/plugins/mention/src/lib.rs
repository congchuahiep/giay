//! Mentions: an inline atom, the `@` query before the caret, and the list it
//! picks from.
//!
//! The query is not stored. It is read back from the text before the caret, so
//! there is no state that can drift out of sync with the document.

use std::cell::RefCell;
use std::rc::Rc;

use editor::{
    AtomPlugin, AtomType, BlockAttrs, CaretSelection, Editor, InlineAtom, Key, Modifiers, NamedKey,
    Plugin, Point,
};
use freya::prelude::*;
use plugin_utils::{QueryAtCaret as Query, TriggerActivation};
use theme::{Theme, ThemeColor, use_theme};
use ui_behaviours::{
    Listbox, Popup, Scroll, ScrollPadding, use_hover, use_listbox, use_popup, use_scroll,
    use_scroll_reveal,
};

/// The kind every mention atom carries.
pub const KIND: AtomType = AtomType::new("mention");

/// The key a mention atom stores the user id under.
pub const USER: &str = "user";

/// A person the editor can mention.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: String,
    pub name: String,
}

/// The atom that stands for `person`.
pub fn atom(person: &Person) -> InlineAtom {
    InlineAtom::new(
        KIND,
        BlockAttrs::from_text(USER, person.id.clone()),
        format!("@{}", person.name),
    )
}

/// The mention plugin: an atom kind, the list it picks from, and the query that
/// opens that list.
pub struct Mention {
    people: Vec<Person>,
    controls: Rc<RefCell<Option<Controls>>>,
    trigger: TriggerActivation,
}

impl Mention {
    pub fn new(people: Vec<Person>) -> Self {
        Self { people, controls: Rc::new(RefCell::new(None)), trigger: TriggerActivation::new("@") }
    }
}

/// The listbox and popup handles of the mounted menu.
#[derive(Clone, Copy, PartialEq)]
struct Controls {
    listbox: Listbox,
    popup: Popup,
}

impl Plugin for Mention {
    fn atom(&self) -> Option<&dyn AtomPlugin> {
        Some(self)
    }

    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        let Some(query) = self.trigger.current(editor) else {
            return false;
        };
        let controls = *self.controls.borrow();
        let Some(controls) = controls else {
            return false;
        };
        if !controls.popup.is_open() {
            return false;
        }

        if *key == Key::Named(NamedKey::Escape) {
            controls.popup.close();
            self.trigger.dismiss();
            return true;
        }

        if controls.listbox.handle_key(key, &modifiers) {
            return true;
        }

        if *key == Key::Named(NamedKey::Enter) && modifiers.is_empty() {
            let matches = matching(&self.people, &query.text);
            let Some(person) =
                controls.listbox.highlighted().and_then(|index| matches.get(index).copied())
            else {
                return false;
            };
            let chosen = choose(editor, &query, person);
            if chosen {
                self.trigger.dismiss();
            }
            return chosen;
        }

        false
    }

    fn overlay(
        &self,
        editor: State<Editor>,
        _theme: &Theme,
        geometry: &CaretSelection,
    ) -> Option<Element> {
        let (query, text) = {
            let state = editor.read();
            let query = self.trigger.update(&state)?;
            let text = state.block_text(query.block)?;
            (query, text)
        };
        let anchor = geometry.caret(query.block, query.range.start, &text)?;

        Some(
            MentionMenu::new(editor, self.people.clone(), query, anchor, self.controls.clone())
                .into_element(),
        )
    }
}

impl AtomPlugin for Mention {
    fn kind(&self) -> AtomType {
        KIND
    }

    fn render(&self, atom: &InlineAtom, theme: &Theme) -> Element {
        rect()
            .background(theme.color(ThemeColor::BgHover))
            .corner_radius(4.)
            .padding(Gaps::new(1., 4., 1., 4.))
            .color(theme.color(ThemeColor::TextAccent))
            .child(atom.text().to_string())
            .into_element()
    }
}

/// Number of rows PageUp and PageDown move by in the menu.
const PAGE_ROWS: usize = 7;

/// The people whose name starts with `text`, ignoring case.
fn matching<'a>(people: &'a [Person], text: &str) -> Vec<&'a Person> {
    let needle = text.to_lowercase();
    people.iter().filter(|person| person.name.to_lowercase().starts_with(&needle)).collect()
}

/// The list of people an `@word` can pick from, drawn against the `@`.
struct MentionMenu {
    editor: State<Editor>,
    people: Vec<Person>,
    query: Query,
    anchor: Area,
    controls: Rc<RefCell<Option<Controls>>>,
}

impl MentionMenu {
    fn new(
        editor: State<Editor>,
        people: Vec<Person>,
        query: Query,
        anchor: Area,
        controls: Rc<RefCell<Option<Controls>>>,
    ) -> Self {
        Self { editor, people, query, anchor, controls }
    }
}

impl PartialEq for MentionMenu {
    fn eq(&self, other: &Self) -> bool {
        self.editor == other.editor
            && self.people == other.people
            && self.query == other.query
            && self.anchor == other.anchor
            && Rc::ptr_eq(&self.controls, &other.controls)
    }
}

impl Component for MentionMenu {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let popup = use_popup().with_anchor(self.anchor);
        let matches: Vec<Person> =
            matching(&self.people, &self.query.text).into_iter().cloned().collect();
        let listbox = use_listbox(matches.len()).with_page_size(PAGE_ROWS);
        let scroll = use_scroll();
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
        use_side_effect_with_deps(&query_key, move |_| popup.open());

        let active = listbox.highlighted();

        rect().width(Size::px(0.)).height(Size::px(0.)).maybe_child(
            popup.panel(
                rect()
                    .width(Size::px(240.))
                    .padding(6.)
                    .corner_radius(10.)
                    .background(theme.color(ThemeColor::BgPopup))
                    .border(Border::new().fill(theme.color(ThemeColor::Border)).width(1.))
                    .color(theme.color(ThemeColor::Text))
                    .child(
                        scroll.viewport(
                            rect().width(Size::fill()).max_height(Size::px(240.)).child(
                                scroll.content(
                                    rect()
                                        .width(Size::fill())
                                        .vertical()
                                        .spacing(2.)
                                        .children(matches.iter().enumerate().map(
                                            |(index, person)| {
                                                let on_press = {
                                                    let mut editor = self.editor;
                                                    let query = self.query.clone();
                                                    let person = person.clone();
                                                    EventHandler::new(
                                                        move |event: Event<PressEventData>| {
                                                            event.stop_propagation();
                                                            let mut state = editor.write();
                                                            choose(&mut state, &query, &person);
                                                        },
                                                    )
                                                };

                                                MentionRow::new(
                                                    scroll,
                                                    person.clone(),
                                                    active == Some(index),
                                                    on_press,
                                                )
                                                .key(person.id.clone())
                                            },
                                        ))
                                        .maybe_child(matches.is_empty().then(|| {
                                            rect()
                                                .padding(Gaps::new(6., 8., 6., 8.))
                                                .color(theme.color(ThemeColor::TextSecondary))
                                                .child(format!(
                                                    "Không có ai tên @{}",
                                                    self.query.text
                                                ))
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

/// One person in the mention list.
#[derive(PartialEq)]
struct MentionRow {
    scroll: Scroll,
    person: Person,
    highlighted: bool,
    on_press: EventHandler<Event<PressEventData>>,
    key: DiffKey,
}

impl MentionRow {
    fn new(
        scroll: Scroll,
        person: Person,
        highlighted: bool,
        on_press: EventHandler<Event<PressEventData>>,
    ) -> Self {
        Self { scroll, person, highlighted, on_press, key: DiffKey::None }
    }
}

impl KeyExt for MentionRow {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for MentionRow {
    fn render(&self) -> impl IntoElement {
        let hover = use_hover();
        let theme = use_theme();
        let theme = theme.read();
        let reveal = use_scroll_reveal(self.scroll, self.highlighted, ScrollPadding::all(8.));
        let on_press = self.on_press.clone();
        let background = if self.highlighted {
            theme.color(ThemeColor::BgSelected)
        } else if hover.is_hovered() {
            theme.color(ThemeColor::BgHover)
        } else {
            Color::TRANSPARENT
        };

        reveal.attach(
            hover.attach(
                rect()
                    .width(Size::fill())
                    .padding(Gaps::new(6., 8., 6., 8.))
                    .corner_radius(6.)
                    .cursor(CursorIcon::Pointer)
                    .background(background)
                    .on_press(move |event| on_press.call(event))
                    .child(format!("@{}", self.person.name)),
            ),
        )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// Replaces the query with the atom of `person`, and puts the caret after it.
fn choose(editor: &mut Editor, query: &Query, person: &Person) -> bool {
    let index = {
        let mut tx = editor.transaction();
        tx.replace_range_with_atom(query.block, query.range.clone(), atom(person))
    };
    let Some(index) = index else {
        return false;
    };

    editor.place_caret(Point { block_id: query.block, index }, false);
    editor.refocus_at_selection();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{
        BlockData, BlockPlugin, BlockRule, BlockType, Document, EditorView, GraphemeOffset, Point,
        Registry, Schema, len_graphemes,
    };
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::ThemeMode;

    fn test_theme() -> Theme {
        Theme::new(
            ThemeMode::Light,
            &[
                (ThemeColor::BgPopup, Color::from_rgb(250, 250, 250)),
                (ThemeColor::BgHover, Color::from_rgb(239, 239, 238)),
                (ThemeColor::BgSelected, Color::from_rgb(200, 220, 240)),
                (ThemeColor::Text, Color::from_rgb(30, 30, 30)),
                (ThemeColor::TextAccent, Color::from_rgb(20, 100, 200)),
            ],
        )
    }

    /// A kind the editor knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    fn query(editor: &Editor) -> Option<Query> {
        Query::at(editor, "@")
    }

    fn person(id: &str, name: &str) -> Person {
        Person { id: id.to_string(), name: name.to_string() }
    }

    fn editor(text: &str) -> Editor {
        Editor::new(Document::from_blocks([BlockData::from_text(TEXT, text)]), Schema::new(TEXT))
    }

    fn caret_at_end(editor: &mut Editor, text: &str) {
        let block_id = editor.caret().block_id;
        editor.place_caret(
            Point { block_id, index: GraphemeOffset::new(len_graphemes(text)) },
            false,
        );
    }

    #[test]
    fn unmounting_the_menu_clears_the_controls_handle() {
        let mention = Mention::new(people());
        let controls = mention.controls.clone();
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(mention)]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let (mut runner, state) = launch_registry(registry, editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        assert!(controls.borrow().is_some());

        let block = state.read().document().blocks()[0].id();
        runner.press_key(Key::Named(NamedKey::Backspace));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert!(controls.borrow().is_none());
        assert_eq!(state.read().block_len(block), Some(GraphemeOffset::ZERO));
        assert!(label_area(&runner, "@Alice").is_none());
    }

    #[test]
    fn a_word_started_by_at_opens_a_query() {
        let mut state = editor("@al");
        caret_at_end(&mut state, "@al");

        let block = state.caret().block_id;

        assert_eq!(
            query(&state),
            Some(Query {
                block,
                range: GraphemeOffset::ZERO..GraphemeOffset::new(3),
                text: "al".to_string(),
            })
        );
    }

    #[test]
    fn the_query_starts_after_whitespace() {
        let mut state = editor("hi @al");
        caret_at_end(&mut state, "hi @al");

        let block = state.caret().block_id;

        assert_eq!(
            query(&state),
            Some(Query {
                block,
                range: GraphemeOffset::new(3)..GraphemeOffset::new(6),
                text: "al".to_string(),
            })
        );
    }

    #[test]
    fn an_at_inside_a_word_opens_nothing() {
        let mut state = editor("mail@al");
        caret_at_end(&mut state, "mail@al");

        assert_eq!(query(&state), None);
    }

    #[test]
    fn a_space_after_the_at_closes_the_query() {
        let mut state = editor("@al ice");
        caret_at_end(&mut state, "@al ice");

        assert_eq!(query(&state), None);
    }

    #[test]
    fn a_selection_closes_the_query() {
        let mut state = editor("@al");
        let block_id = state.caret().block_id;
        state.place_caret(Point { block_id, index: GraphemeOffset::ZERO }, false);
        state.place_caret(Point { block_id, index: GraphemeOffset::new(3) }, true);

        assert_eq!(query(&state), None);
    }

    #[test]
    fn a_verbatim_block_opens_nothing() {
        let code = BlockType::new("code");
        let mut schema = Schema::new(TEXT);
        schema.insert(code, BlockRule { is_verbatim: true, ..BlockRule::default() });
        let mut state =
            Editor::new(Document::from_blocks([BlockData::from_text(code, "@al")]), schema);
        caret_at_end(&mut state, "@al");

        assert_eq!(query(&state), None);
    }

    #[test]
    fn choosing_replaces_the_query_and_moves_the_caret_after_the_atom() {
        let mut state = editor("hi @al");
        caret_at_end(&mut state, "hi @al");
        let query = query(&state).expect("mention query");

        assert!(choose(&mut state, &query, &person("u_alice", "Alice")));

        let id = state.caret().block_id;
        assert_eq!(state.document().block(id).unwrap().text_plain(), "hi @Alice");
        assert_eq!(state.caret().index, GraphemeOffset::new(4));
    }

    #[test]
    fn matching_ignores_case_and_accents() {
        let people = vec![person("u_alice", "Alice"), person("u_bao", "Bảo")];

        assert_eq!(
            matching(&people, "AL").iter().map(|person| person.name.as_str()).collect::<Vec<_>>(),
            ["Alice"]
        );
        assert_eq!(matching(&people, "BẢO").len(), 1);
        assert!(matching(&people, "zz").is_empty());
    }

    #[test]
    fn an_atom_carries_the_user_id() {
        let atom = atom(&person("u_alice", "Alice"));

        assert_eq!(atom.kind(), KIND);
        assert_eq!(atom.attrs().text(USER), Some("u_alice"));
        assert_eq!(atom.text(), "@Alice");
    }

    struct TextBlock;

    impl Plugin for TextBlock {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for TextBlock {
        fn kind(&self) -> BlockType {
            TEXT
        }
    }

    fn people() -> Vec<Person> {
        vec![person("u_alice", "Alice"), person("u_bao", "Bảo")]
    }

    fn launch(editor: Editor) -> (TestingRunner, State<Editor>) {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        launch_registry(registry, editor)
    }

    fn launch_registry(registry: Registry, editor: Editor) -> (TestingRunner, State<Editor>) {
        TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 400.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(test_theme()));
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        )
    }

    fn launch_with_theme(editor: Editor) -> (TestingRunner, State<Editor>, State<Theme>) {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let theme_handle = Rc::new(RefCell::new(None::<State<Theme>>));
        let captured = theme_handle.clone();
        let (runner, state) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 400.).into(),
            move |runner| {
                runner.provide_root_context(|| {
                    let theme = State::create(test_theme());
                    *captured.borrow_mut() = Some(theme);
                    theme
                });
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        );
        let theme = *theme_handle.borrow().as_ref().expect("theme state");
        (runner, state, theme)
    }

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| node.layout().area)
        })
    }

    fn highlight_areas(runner: &TestingRunner, color: Color) -> Vec<Area> {
        runner.find_many(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| rect.style.background.as_color() == Some(color))
                .map(|_| node.layout().area)
        })
    }

    fn paragraph_area(runner: &TestingRunner) -> Area {
        runner
            .find(|node, element| Paragraph::try_downcast(element).map(|_| node.layout().area))
            .expect("paragraph")
    }

    fn click_paragraph(runner: &mut TestingRunner) {
        let area = paragraph_area(runner);
        let x = (area.origin.x + area.size.width / 2.) as f64;
        let y = (area.origin.y + area.size.height / 2.) as f64;
        runner.click_at((x, y));
        for _ in 0..3 {
            runner.sync_and_update();
        }
    }

    fn click_paragraph_end(runner: &mut TestingRunner) {
        let area = paragraph_area(runner);
        let x = (area.origin.x + area.size.width - 2.) as f64;
        let y = (area.origin.y + area.size.height / 2.) as f64;
        runner.click_at((x, y));
        for _ in 0..3 {
            runner.sync_and_update();
        }
    }

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    #[test]
    fn typing_at_opens_the_popup_at_the_caret() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let (mut runner, _) = launch(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);

        let paragraph = paragraph_area(&runner);
        let item = label_area(&runner, "@Alice").expect("mention item");
        assert!(item.origin.x < 100., "popup stayed centered: {item:?}");
        assert!(item.origin.y > paragraph.origin.y + paragraph.size.height);
    }

    #[test]
    fn the_popup_follows_the_at_and_stays_inside_the_window() {
        let text = "a long line that pushes the mention near the right edge ";
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, text)]),
            registry.schema(TEXT),
        );
        let block = editor.caret().block_id;
        editor.place_caret(
            Point { block_id: block, index: GraphemeOffset::new(len_graphemes(text)) },
            false,
        );
        let (mut runner, state) = launch(editor);
        sync(&mut runner);
        click_paragraph_end(&mut runner);

        assert_eq!(
            state.read().caret().index,
            GraphemeOffset::new(len_graphemes(text)),
            "click did not place the caret at the end",
        );

        runner.write_text("@");
        sync(&mut runner);

        let item = label_area(&runner, "@Alice").expect("mention item");
        assert!(item.origin.x > 200., "popup did not follow the @: {item:?}");
        assert!(item.origin.x + item.size.width <= 500., "popup left the window: {item:?}");
        assert_eq!(state.read().caret().index, GraphemeOffset::new(len_graphemes(text) + 1),);
    }

    #[test]
    fn the_popup_follows_the_at_when_the_editor_scrolls() {
        let mut blocks = vec![BlockData::from_text(TEXT, "")];
        blocks.extend((0..30).map(|index| BlockData::from_text(TEXT, &format!("line {index}"))));
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let editor = Editor::new(Document::from_blocks(blocks), registry.schema(TEXT));
        let (mut runner, _) = launch(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        let before = label_area(&runner, "@Alice").expect("mention item");

        runner.scroll_at((300., 250.), (0., -40.));
        sync(&mut runner);
        let after = label_area(&runner, "@Alice").expect("mention item");
        assert!(after.origin.y < before.origin.y, "before={before:?} after={after:?}");
    }

    #[test]
    fn moving_the_caret_into_an_existing_query_does_not_open_the_popup() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let mut editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "hi @al"),
                BlockData::from_text(TEXT, "other"),
            ]),
            registry.schema(TEXT),
        );
        let second = editor.document().blocks()[1].id();
        editor.place_caret(Point { block_id: second, index: GraphemeOffset::ZERO }, false);
        let (mut runner, _) = launch(editor);
        sync(&mut runner);
        click_paragraph_end(&mut runner);
        sync(&mut runner);

        assert!(label_area(&runner, "@Alice").is_none());
    }

    #[test]
    fn hovering_a_mention_item_uses_the_hover_surface() {
        let editor =
            Editor::new(Document::from_blocks([BlockData::from_text(TEXT, "")]), Schema::new(TEXT));
        let (mut runner, _, theme) = launch_with_theme(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        let hover = theme.read().color(ThemeColor::BgHover);
        let before = highlight_areas(&runner, hover).len();
        let item = label_area(&runner, "@Bảo").expect("bao item");
        let x = (item.origin.x + item.size.width / 2.) as f64;
        let y = (item.origin.y + item.size.height / 2.) as f64;
        runner.move_cursor_to((x, y));
        sync(&mut runner);

        assert!(highlight_areas(&runner, hover).len() > before);
    }

    #[test]
    fn the_selected_mention_row_keeps_the_selected_surface_while_hovered() {
        let editor =
            Editor::new(Document::from_blocks([BlockData::from_text(TEXT, "")]), Schema::new(TEXT));
        let (mut runner, _, theme) = launch_with_theme(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        let selected = theme.read().color(ThemeColor::BgSelected);
        let hover = theme.read().color(ThemeColor::BgHover);
        assert_eq!(highlight_areas(&runner, selected).len(), 1);
        let item = label_area(&runner, "@Alice").expect("alice item");
        let x = (item.origin.x + item.size.width / 2.) as f64;
        let y = (item.origin.y + item.size.height / 2.) as f64;
        runner.move_cursor_to((x, y));
        sync(&mut runner);

        assert_eq!(highlight_areas(&runner, selected).len(), 1);
        assert!(highlight_areas(&runner, hover).is_empty());
    }

    #[test]
    fn arrow_keys_move_the_visible_highlight() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let (mut runner, _, theme) = launch_with_theme(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        let highlight = theme.read().color(ThemeColor::BgSelected);
        let before = highlight_areas(&runner, highlight);
        assert_eq!(before.len(), 1);

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        let after = highlight_areas(&runner, highlight);
        assert_eq!(after.len(), 1);
        assert!(after[0].origin.y > before[0].origin.y);
    }

    #[test]
    fn arrow_keys_move_the_highlight_and_enter_chooses() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let (mut runner, state) = launch(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        assert!(label_area(&runner, "@Alice").is_some());

        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::Enter));
        sync(&mut runner);

        let block = state.read().document().blocks()[0].id();
        assert_eq!(state.read().document().block(block).unwrap().text_plain(), "@Bảo");
        assert!(label_area(&runner, "@Alice").is_none());
    }

    #[test]
    fn clicking_a_person_chooses_it() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let (mut runner, state) = launch(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        let item = label_area(&runner, "@Bảo").expect("mention item");
        let x = (item.origin.x + item.size.width / 2.) as f64;
        let y = (item.origin.y + item.size.height / 2.) as f64;
        runner.click_at((x, y));
        sync(&mut runner);

        let block = state.read().document().blocks()[0].id();
        assert_eq!(state.read().document().block(block).unwrap().text_plain(), "@Bảo");
        assert!(label_area(&runner, "@Alice").is_none());
    }

    #[test]
    fn escape_closes_the_popup_until_the_query_changes() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(Mention::new(people()))]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "")]),
            registry.schema(TEXT),
        );
        let (mut runner, _) = launch(editor);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("@");
        sync(&mut runner);
        assert!(label_area(&runner, "@Alice").is_some());

        runner.press_key(Key::Named(NamedKey::Escape));
        sync(&mut runner);
        assert!(label_area(&runner, "@Alice").is_none());

        runner.write_text("a");
        sync(&mut runner);
        assert!(label_area(&runner, "@Alice").is_some());
    }
}
