//! The clipboard codecs: a block list as JSON, HTML or plain text.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::editing::Editor;
use crate::model::{
    AttrValue, Block, BlockAttrs, BlockData, BlockType, Inline, InlineText, Mark, Marks, Schema,
};

use super::{HtmlElement, Registry};

impl Registry {
    /// The selection as plain text and HTML, or `None` when it is empty.
    pub fn copy(&self, editor: &Editor) -> Option<(String, String)> {
        let blocks = editor.blocks_at_selection();
        if blocks.is_empty() {
            return None;
        }

        let plain = plain_of(&blocks);
        let html =
            self.html_of(&blocks).unwrap_or_else(|| format!("<p>{}</p>", escape_text(&plain)));
        Some((plain, html))
    }

    /// Replace the selection with the blocks `html` carries, falling back to its
    /// text when it carries no envelope.
    pub fn paste(&self, editor: &mut Editor, html: &str) {
        let default_kind = editor.default_kind();
        if let Some(blocks) = self.blocks_from_html(html, default_kind) {
            editor.insert_blocks(blocks);
            return;
        }

        self.paste_plain(editor, &html_to_plain(html));
    }

    /// Replace the selection with the blocks `text` describes.
    pub fn paste_plain(&self, editor: &mut Editor, text: &str) {
        if text.is_empty() {
            return;
        }

        if editor.is_verbatim_at_caret() {
            editor.insert_text(text);
            return;
        }

        editor.insert_blocks(blocks_from_plain(text, editor.default_kind()));
    }
}

impl Registry {
    /// The block a parsed element names, or the default kind when no plugin
    /// reads it.
    fn block_from_element(&self, element: HtmlElement, default_kind: BlockType) -> BlockData {
        for plugin in self.0.iter() {
            let Some(block) = plugin.block() else {
                continue;
            };
            if let Some(data) = block.from_html(&element) {
                return data;
            }
        }

        BlockData { kind: default_kind, attrs: BlockAttrs::default(), inlines: element.inlines }
    }

    /// The blocks `html` carries: the envelope when it has one, the elements
    /// themselves otherwise.
    fn blocks_from_html(&self, html: &str, default_kind: BlockType) -> Option<Vec<BlockData>> {
        if let Some(json) = attribute(html, "data-wysiwyg") {
            let schema = self.schema(default_kind);
            if let Some(blocks) = blocks_from_json(&json, &schema) {
                return Some(blocks);
            }
        }

        let elements = parse_html(html);
        if elements.is_empty() {
            return None;
        }

        Some(
            elements
                .into_iter()
                .map(|element| self.block_from_element(element, default_kind))
                .collect(),
        )
    }

    /// The HTML of `blocks`: the envelope as an attribute, and the markup a
    /// reader sees as the body.
    fn html_of(&self, blocks: &[Block]) -> Option<String> {
        let json = blocks_to_json(blocks)?;
        let body = blocks
            .iter()
            .map(|block| {
                let inner = inlines_to_html(block.inlines());
                match self.block_plugin(block.kind()) {
                    Some(plugin) => plugin.html(block, &inner),
                    None => format!("<p>{inner}</p>"),
                }
            })
            .collect::<String>();

        Some(format!("<div data-wysiwyg=\"{}\">{body}</div>", escape_attribute(&json)))
    }
}

/// The plain text of `blocks`, with a blank line between two blocks.
fn plain_of(blocks: &[Block]) -> String {
    blocks.iter().map(Block::text_plain).collect::<Vec<_>>().join("\n\n")
}

/// The blocks `text` describes: a blank line starts a block, a single newline
/// stays inside the block.
fn blocks_from_plain(text: &str, kind: BlockType) -> Vec<BlockData> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut blocks = Vec::new();
    let mut lines: Vec<&str> = Vec::new();

    for line in text.split('\n') {
        if line.is_empty() {
            blocks.push(block_of(kind, &lines.join("\n")));
            lines.clear();
        } else {
            lines.push(line);
        }
    }

    blocks.push(block_of(kind, &lines.join("\n")));
    blocks
}

/// One block of `kind` holding `text` with no marks.
fn block_of(kind: BlockType, text: &str) -> BlockData {
    let inlines = if text.is_empty() {
        Vec::new()
    } else {
        vec![Inline::Text(InlineText::new(text, Marks::default()))]
    };

    BlockData { kind, attrs: BlockAttrs::default(), inlines }
}

/// The HTML of one block's runs, with a tag per mark.
fn inlines_to_html(inlines: &[Inline]) -> String {
    let mut html = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(inline) => {
                html.push_str(&wrap_marks(&escape_text(&inline.text), inline.marks));
            }
            Inline::Atom(atom) => html.push_str(&escape_text(atom.text())),
        }
    }
    html
}

/// `text` wrapped in one tag per mark.
fn wrap_marks(text: &str, marks: Marks) -> String {
    let mut text = text.to_string();
    if marks.code {
        text = format!("<code>{text}</code>");
    }
    if marks.italic {
        text = format!("<em>{text}</em>");
    }
    if marks.bold {
        text = format!("<strong>{text}</strong>");
    }
    if marks.strikethrough {
        text = format!("<s>{text}</s>");
    }
    text
}

/// The blocks `blocks` holds, as one JSON envelope.
fn blocks_to_json(blocks: &[Block]) -> Option<String> {
    let blocks = blocks
        .iter()
        .map(|block| {
            block_to_json(
                block.id().get().to_string(),
                block.kind(),
                block.attrs(),
                block.inlines(),
            )
        })
        .collect::<Option<Vec<_>>>()?;

    Some(json!({ "v": 1, "blocks": blocks }).to_string())
}

/// One block as an envelope object, or `None` when it holds an atom.
fn block_to_json(
    id: String,
    kind: BlockType,
    attrs: &BlockAttrs,
    inlines: &[Inline],
) -> Option<Value> {
    let attrs = attrs
        .entries()
        .map(|(key, value)| (key.to_string(), attr_to_json(value)))
        .collect::<Map<String, Value>>();
    let content = inlines.iter().map(inline_to_json).collect::<Option<Vec<_>>>()?;

    Some(json!({
        "id": id,
        "kind": kind.name(),
        "attrs": attrs,
        "content": content,
    }))
}

/// The blocks a JSON envelope holds, or `None` when the text is not one.
fn blocks_from_json(text: &str, schema: &Schema) -> Option<Vec<BlockData>> {
    let root: Value = serde_json::from_str(text).ok()?;
    if root.get("v")?.as_u64()? != 1 {
        return None;
    }

    root.get("blocks")?.as_array()?.iter().map(|block| block_from_json(block, schema)).collect()
}

/// One block from an envelope object.
fn block_from_json(value: &Value, schema: &Schema) -> Option<BlockData> {
    let kind = schema.block_type(value.get("kind")?.as_str()?)?;
    let attrs = attrs_from_json(value.get("attrs")?)?;
    let inlines = value
        .get("content")?
        .as_array()?
        .iter()
        .map(inline_from_json)
        .collect::<Option<Vec<_>>>()?;

    Some(BlockData { kind, attrs, inlines })
}

/// One attribute value in its native JSON shape.
fn attr_to_json(value: &AttrValue) -> Value {
    match value {
        AttrValue::Flag(flag) => Value::Bool(*flag),
        AttrValue::Number(number) => Value::Number((*number).into()),
        AttrValue::Text(text) => Value::String(text.clone()),
    }
}

/// The attributes of one envelope object.
fn attrs_from_json(value: &Value) -> Option<BlockAttrs> {
    let mut attrs = BlockAttrs::default();
    for (key, value) in value.as_object()? {
        attrs = match value {
            Value::Bool(flag) => attrs.with_flag(key.clone(), *flag),
            Value::Number(number) => attrs.with_number(key.clone(), number.as_i64()?),
            Value::String(text) => attrs.with_text(key.clone(), text.clone()),
            _ => return None,
        };
    }

    Some(attrs)
}

/// One text run as an envelope object.
fn inline_to_json(inline: &Inline) -> Option<Value> {
    match inline {
        Inline::Text(inline) => Some(json!({
            "text": inline.text,
            "marks": marks_to_json(inline.marks),
        })),
        Inline::Atom(_) => None,
    }
}

/// One text run from an envelope object.
fn inline_from_json(value: &Value) -> Option<Inline> {
    let text = value.get("text")?.as_str()?;
    let marks = marks_from_json(value.get("marks")?)?;

    Some(Inline::Text(InlineText::new(text, marks)))
}

/// The marks of one run as an array of `{ "type": name }` objects.
fn marks_to_json(marks: Marks) -> Value {
    let mut list = Vec::new();
    for (mark, name) in [
        (Mark::Bold, "bold"),
        (Mark::Italic, "italic"),
        (Mark::Code, "code"),
        (Mark::Strikethrough, "strikethrough"),
    ] {
        if marks.has(mark) {
            list.push(json!({ "type": name }));
        }
    }

    Value::Array(list)
}

/// The marks of one run from an array of `{ "type": name }` objects.
fn marks_from_json(value: &Value) -> Option<Marks> {
    let mut marks = Marks::default();
    for entry in value.as_array()? {
        let mark = match entry.get("type")?.as_str()? {
            "bold" => Mark::Bold,
            "italic" => Mark::Italic,
            "code" => Mark::Code,
            "strikethrough" => Mark::Strikethrough,
            _ => return None,
        };
        marks = marks.with(mark, true);
    }

    Some(marks)
}

/// The value of the `name` attribute in `html`.
fn attribute(html: &str, name: &str) -> Option<String> {
    let start = html.find(name)?;
    let rest = &html[start + name.len()..];
    let rest = rest.strip_prefix("=\"")?;
    let end = rest.find('"')?;

    Some(decode_entities(&rest[..end]))
}

/// The text `html` shows, with every tag dropped and a blank line between two
/// blocks.
fn html_to_plain(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;

    while let Some(start) = rest.find('<') {
        text.push_str(&decode_entities(&rest[..start]));
        let Some(end) = rest[start..].find('>') else {
            break;
        };

        let tag = &rest[start + 1..start + end];
        let name = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("");
        match name {
            "br" => text.push('\n'),
            _ if tag.starts_with('/') => match name {
                "p" | "div" | "blockquote" | "li" | "tr" | "pre" | "h1" | "h2" | "h3" | "h4"
                | "h5" | "h6" => {
                    text.push_str("\n\n");
                }
                _ => {}
            },
            _ => {}
        }

        rest = &rest[start + end + 1..];
    }

    text.push_str(&decode_entities(rest));
    text.trim().to_string()
}

/// The block-level elements `html` holds, in order.
fn parse_html(html: &str) -> Vec<HtmlElement> {
    let mut parser = Parser {
        rest: html,
        blocks: Vec::new(),
        current: None,
        marks: Vec::new(),
        lists: Vec::new(),
    };
    parser.run();
    parser.flush();
    parser.blocks
}

/// The state one HTML fragment is read with.
struct Parser<'a> {
    rest: &'a str,
    blocks: Vec<HtmlElement>,
    current: Option<HtmlElement>,
    marks: Vec<Mark>,
    lists: Vec<bool>,
}

impl Parser<'_> {
    fn close(&mut self, name: &str) {
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "blockquote" | "li" => {
                self.flush()
            }
            "ul" | "ol" => {
                self.lists.pop();
            }
            "strong" | "b" => self.remove_mark(Mark::Bold),
            "em" | "i" => self.remove_mark(Mark::Italic),
            "code" => self.remove_mark(Mark::Code),
            "s" | "del" => self.remove_mark(Mark::Strikethrough),
            _ => {}
        }
    }

    fn current_marks(&self) -> Marks {
        self.marks.iter().fold(Marks::default(), |marks, mark| marks.with(*mark, true))
    }

    fn flush(&mut self) {
        if let Some(current) = self.current.take() {
            if !current.inlines.is_empty() {
                self.blocks.push(current);
            }
        }
    }

    fn open(&mut self, name: &str, attrs: BTreeMap<String, String>) {
        if name == "hr" {
            self.flush();
            self.blocks.push(HtmlElement { tag: "hr".to_string(), attrs, inlines: Vec::new() });
            return;
        }

        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "blockquote" | "li" => {
                self.flush();
                let mut attrs = attrs;
                if name == "li" {
                    let ordered = self.lists.last().copied().unwrap_or(false);
                    attrs.insert("ordered".to_string(), ordered.to_string());
                }
                self.current =
                    Some(HtmlElement { tag: name.to_string(), attrs, inlines: Vec::new() });
            }
            "ul" => self.lists.push(false),
            "ol" => self.lists.push(true),
            "br" => {
                if let Some(current) = &mut self.current {
                    current.inlines.push(Inline::Text(InlineText::new("\n", Marks::default())));
                }
            }
            "strong" | "b" => self.marks.push(Mark::Bold),
            "em" | "i" => self.marks.push(Mark::Italic),
            "code" => self.marks.push(Mark::Code),
            "s" | "del" => self.marks.push(Mark::Strikethrough),
            _ => {}
        }
    }

    fn open_pre(&mut self, attrs: BTreeMap<String, String>) {
        self.flush();
        let end = self.rest.find("</pre>").unwrap_or(self.rest.len());
        let text = decode_entities(&self.rest[..end]);
        let inlines = if text.is_empty() {
            Vec::new()
        } else {
            vec![Inline::Text(InlineText::new(text, Marks::default()))]
        };
        self.blocks.push(HtmlElement { tag: "pre".to_string(), attrs, inlines });

        let skip = (end + "</pre>".len()).min(self.rest.len());
        self.rest = &self.rest[skip..];
    }

    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }

        let text = decode_entities(text);
        if text.trim().is_empty() {
            return;
        }

        let marks = self.current_marks();
        let Some(current) = &mut self.current else {
            return;
        };
        current.inlines.push(Inline::Text(InlineText::new(text, marks)));
    }

    fn remove_mark(&mut self, mark: Mark) {
        if let Some(index) = self.marks.iter().rposition(|open| *open == mark) {
            self.marks.remove(index);
        }
    }

    fn run(&mut self) {
        while let Some(start) = self.rest.find('<') {
            let text = &self.rest[..start];
            self.push_text(text);
            self.rest = &self.rest[start..];

            let Some(end) = self.rest.find('>') else {
                break;
            };
            let tag = &self.rest[1..end];
            self.rest = &self.rest[end + 1..];

            if tag.starts_with('!') || tag.starts_with('?') {
                continue;
            }

            let closing = tag.starts_with('/');
            let name = tag
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            let attrs = attributes(tag);

            if closing {
                self.close(&name);
            } else if name == "pre" {
                self.open_pre(attrs);
            } else {
                self.open(&name, attrs);
            }
        }

        let text = self.rest;
        self.push_text(text);
        self.rest = "";
    }
}

/// The attributes of one opening tag.
fn attributes(tag: &str) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    let mut rest = tag;

    while let Some(start) = rest.find('=') {
        let name = rest[..start].split_whitespace().last().unwrap_or("").to_ascii_lowercase();
        let after = &rest[start + 1..];
        let Some(quote) = after.chars().next() else {
            break;
        };
        if quote != '"' && quote != '\'' {
            rest = after;
            continue;
        }
        let value = &after[1..];
        let Some(end) = value.find(quote) else {
            break;
        };
        attrs.insert(name, decode_entities(&value[..end]));
        rest = &value[end + 1..];
    }

    attrs
}

/// `text` with the characters HTML reads as markup replaced.
fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// `text` with the characters an attribute value reads as markup replaced.
fn escape_attribute(text: &str) -> String {
    escape_text(text).replace('"', "&quot;")
}

/// `text` with the entities this codec writes turned back into characters.
fn decode_entities(text: &str) -> String {
    text.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editing::Point;
    use crate::model::{Document, GraphemeOffset};
    use crate::plugin::{BlockPlugin, Plugin};

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A plugin that draws the default text block.
    struct Text;

    impl Plugin for Text {
        fn block(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for Text {
        fn kind(&self) -> BlockType {
            TEXT
        }
    }

    fn registry() -> Registry {
        Registry::new(vec![Box::new(Text)])
    }

    fn make_editor(blocks: &[(BlockType, BlockAttrs, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(
                blocks.iter().map(|(kind, attrs, text)| (*kind, attrs.clone(), text.to_string())),
            ),
            Schema::new(TEXT),
        )
    }

    fn texts(editor: &Editor) -> Vec<String> {
        editor.document().blocks().iter().map(Block::text_plain).collect()
    }

    #[test]
    fn a_json_envelope_round_trips_attrs_and_marks() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::from_number("level", 2), "Body")]);
        let id = editor.document().blocks()[0].id();
        editor.toggle_mark_at(id, GraphemeOffset::ZERO..GraphemeOffset::new(4), Mark::Bold);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(4) }, true);

        let (plain, html) = registry().copy(&editor).unwrap();
        assert_eq!(plain, "Body");
        assert!(html.contains("data-wysiwyg"));

        let mut pasted = make_editor(&[(TEXT, BlockAttrs::default(), "")]);
        registry().paste(&mut pasted, &html);

        assert_eq!(pasted.document().blocks()[0].attrs().number("level"), Some(2));
        assert!(
            pasted.document().blocks()[0]
                .common_marks(GraphemeOffset::ZERO..GraphemeOffset::new(4))
                .bold
        );
    }

    #[test]
    fn a_blank_line_starts_a_block_and_a_single_newline_stays_inside_it() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::default(), "")]);

        registry().paste_plain(&mut editor, "one\ntwo\n\nthree");

        assert_eq!(texts(&editor), ["one\ntwo", "three"]);
    }

    #[test]
    fn an_html_fragment_pastes_its_text() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::default(), "")]);

        registry().paste(&mut editor, "<p>one &amp; two</p><p>three</p>");

        assert_eq!(texts(&editor), ["one & two", "three"]);
    }

    #[test]
    fn a_divider_element_has_no_inlines() {
        let elements = parse_html("<p>a</p><hr><p>b</p>");

        assert_eq!(elements.len(), 3);
        assert_eq!(elements[1].tag, "hr");
        assert!(elements[1].inlines.is_empty());
    }

    #[test]
    fn a_blockquote_element_carries_its_runs() {
        let elements = parse_html("<blockquote>a &amp; b</blockquote><p>c</p>");

        assert_eq!(elements.len(), 2);
        assert_eq!(elements[0].tag, "blockquote");
        assert_eq!(elements[0].inlines, [Inline::Text(InlineText::new("a & b", Marks::default()))]);
    }

    #[test]
    fn the_plain_fallback_breaks_between_two_quotes() {
        assert_eq!(html_to_plain("<blockquote>a</blockquote><blockquote>b</blockquote>"), "a\n\nb");
    }

    #[test]
    fn a_heading_element_carries_its_level() {
        let elements = parse_html("<h2>Title</h2><p>Body</p>");

        assert_eq!(elements.len(), 2);
        assert_eq!(elements[0].tag, "h2");
        assert_eq!(elements[0].inlines, [Inline::Text(InlineText::new("Title", Marks::default()))]);
    }

    #[test]
    fn a_list_item_reads_the_list_it_is_in() {
        let elements = parse_html("<ol><li>one</li><li>two</li></ol>");

        assert_eq!(elements.len(), 2);
        assert_eq!(elements[0].attrs.get("ordered"), Some(&"true".to_string()));
    }

    #[test]
    fn an_inline_tag_marks_the_runs_it_wraps() {
        let elements = parse_html("<p>a<strong>b</strong>c</p>");
        let inlines = &elements[0].inlines;

        assert_eq!(inlines.len(), 3);
        let Inline::Text(first) = &inlines[0] else { panic!() };
        let Inline::Text(second) = &inlines[1] else { panic!() };
        assert!(!first.marks.bold);
        assert!(second.marks.bold);
    }
}
