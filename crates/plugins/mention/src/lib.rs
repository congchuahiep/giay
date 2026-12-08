//! Mentions: an inline atom, the `@` query before the caret, and the list it
//! picks from.
//!
//! The query is not stored. It is read back from the text before the caret, so
//! there is no state that can drift out of sync with the document.

use std::ops::Range;

use editor::{
    AtomPlugin, AtomType, BlockAttrs, BlockId, Editor, GraphemeOffset, InlineAtom, Key, Modifiers,
    NamedKey, Plugin, Point, len_graphemes, slice_graphemes,
};
use freya::prelude::*;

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
}

impl Mention {
    pub fn new(people: Vec<Person>) -> Self {
        Self { people }
    }
}

impl Plugin for Mention {
    fn atom(&self) -> Option<&dyn AtomPlugin> {
        Some(self)
    }

    fn on_key(&self, editor: &mut Editor, key: &Key, _modifiers: Modifiers) -> bool {
        if *key != Key::Named(NamedKey::Enter) {
            return false;
        }

        let Some(query) = query(editor) else {
            return false;
        };
        let Some(person) = matching(&self.people, &query.text).first().copied() else {
            return false;
        };

        let Some(index) = editor.replace_range_with_atom_at(query.block, query.range, atom(person))
        else {
            return false;
        };

        editor.place_caret(Point { block_id: query.block, index }, false);
        editor.refocus();
        true
    }

    fn overlay(&self, editor: State<Editor>, _theme: &Theme) -> Option<Element> {
        let query = {
            let state = editor.read();
            query(&state)
        }?;

        Some(
            rect()
                .position(Position::new_absolute().bottom(80.))
                .layer(Layer::Overlay)
                .width(Size::fill())
                .horizontal()
                .main_align(Alignment::Center)
                .child(MentionMenu::new(editor, query, self.people.clone()))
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
            .background(theme.color(ColorRole::SurfaceSecondary))
            .corner_radius(4.)
            .padding(Gaps::new(1., 4., 1., 4.))
            .color(theme.color(ColorRole::Primary))
            .child(atom.text().to_string())
            .into_element()
    }
}

/// The `@word` the caret is inside, and the range it covers.
#[derive(Clone, Debug, PartialEq)]
struct Query {
    block: BlockId,
    range: Range<GraphemeOffset>,
    text: String,
}

/// The query before the caret, when the caret sits inside `@word`.
///
/// The `@` counts only at the start of the block or after whitespace, so an
/// address in the middle of a word does not open the list. A block that stores
/// its text as written has no query at all.
fn query(editor: &Editor) -> Option<Query> {
    if editor.is_verbatim_at_caret() {
        return None;
    }

    let caret = editor.caret();
    let index = editor.caret_offset_in(caret.block_id)?;
    let text = editor.block_text(caret.block_id)?;
    let before = slice_graphemes(&text, GraphemeOffset::ZERO..index);
    let at = before.rfind('@')?;
    let word = &before[at + '@'.len_utf8()..];

    if word.chars().any(char::is_whitespace) {
        return None;
    }
    if at > 0 && !before[..at].chars().next_back().is_some_and(char::is_whitespace) {
        return None;
    }

    let start = GraphemeOffset::new(len_graphemes(&before[..at]));
    Some(Query { block: caret.block_id, range: start..index, text: word.to_string() })
}

/// The people whose name starts with `text`, ignoring case.
fn matching<'a>(people: &'a [Person], text: &str) -> Vec<&'a Person> {
    let needle = text.to_lowercase();
    people.iter().filter(|person| person.name.to_lowercase().starts_with(&needle)).collect()
}

/// The list of people an `@word` can pick from.
#[derive(PartialEq)]
struct MentionMenu {
    editor: State<Editor>,
    people: Vec<Person>,
    query: Query,
}

impl MentionMenu {
    fn new(editor: State<Editor>, query: Query, people: Vec<Person>) -> Self {
        Self { editor, people, query }
    }
}

impl Component for MentionMenu {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let theme = theme.read();
        let editor = self.editor;
        let block = self.query.block;
        let range = self.query.range.clone();
        let matches: Vec<Person> =
            matching(&self.people, &self.query.text).into_iter().cloned().collect();

        let items: Vec<Element> = if matches.is_empty() {
            vec![
                rect()
                    .padding(Gaps::new(6., 8., 6., 8.))
                    .color(theme.color(ColorRole::TextSecondary))
                    .child(format!("Không có ai tên @{}", self.query.text))
                    .into_element(),
            ]
        } else {
            matches
                .into_iter()
                .map(|person| {
                    let mut editor = editor;
                    let range = range.clone();
                    let label = format!("@{}", person.name);
                    rect()
                        .width(Size::fill())
                        .padding(Gaps::new(6., 8., 6., 8.))
                        .corner_radius(6.)
                        .on_mouse_down(move |_: Event<MouseEventData>| {
                            let mut state = editor.write();
                            if let Some(index) = state.replace_range_with_atom_at(
                                block,
                                range.clone(),
                                atom(&person),
                            ) {
                                state.place_caret(Point { block_id: block, index }, false);
                            }
                            state.refocus();
                        })
                        .child(label)
                        .into_element()
                })
                .collect()
        };

        rect()
            .width(Size::px(240.))
            .padding(6.)
            .spacing(2.)
            .corner_radius(10.)
            .background(theme.color(ColorRole::SurfaceSecondary))
            .border(Border::new().fill(theme.color(ColorRole::Border)).width(1.))
            .color(theme.color(ColorRole::TextPrimary))
            .children(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{BlockRule, BlockType, Document, Point, Schema};

    /// A kind the editor knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    fn person(id: &str, name: &str) -> Person {
        Person { id: id.to_string(), name: name.to_string() }
    }

    fn editor(text: &str) -> Editor {
        Editor::new(
            Document::from_blocks([(TEXT, BlockAttrs::default(), text.to_string())]),
            Schema::new(TEXT),
        )
    }

    fn caret_at_end(editor: &mut Editor, text: &str) {
        let block_id = editor.caret().block_id;
        editor.place_caret(
            Point { block_id, index: GraphemeOffset::new(len_graphemes(text)) },
            false,
        );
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
        let mut state = Editor::new(
            Document::from_blocks([(code, BlockAttrs::default(), "@al".to_string())]),
            schema,
        );
        caret_at_end(&mut state, "@al");

        assert_eq!(query(&state), None);
    }

    #[test]
    fn enter_picks_the_first_match() {
        let plugin = Mention::new(vec![person("u_alice", "Alice"), person("u_bao", "Bảo")]);
        let mut state = editor("hi @al");
        caret_at_end(&mut state, "hi @al");

        let handled =
            Plugin::on_key(&plugin, &mut state, &Key::Named(NamedKey::Enter), Modifiers::empty());

        assert!(handled);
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
}
