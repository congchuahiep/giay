//! The clipboard codecs: a block list as JSON, HTML or plain text.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::editing::{Editor, Transaction};
use crate::model::{
    AttrValue, Block, BlockAttrs, BlockData, BlockId, BlockType, Inline, InlineAtom, InlineText,
    MarkType, Marks, Schema,
};

use super::{HtmlElement, Registry};

/// The document as the JSON envelope the clipboard writes.
pub fn document_json(editor: &Editor) -> String {
    blocks_to_json(editor.document().blocks())
}

/// The document as the pretty-printed JSON envelope the clipboard writes.
pub fn document_json_pretty(editor: &Editor) -> String {
    blocks_to_json_pretty(editor.document().blocks())
}

impl Registry {
    /// The selection as plain text and HTML, or `None` when it is empty.
    pub fn copy(&self, editor: &Editor) -> Option<(String, String)> {
        let blocks = self.selection_tree(editor);
        if blocks.is_empty() {
            return None;
        }

        let plain = plain_of(&blocks);
        let html = self.html_of(&blocks);
        Some((plain, html))
    }

    /// Replace the selection with the blocks `html` carries, falling back to its
    /// text when it carries no envelope.
    pub fn paste(&self, tx: &mut Transaction<'_>, html: &str) {
        let default_kind = tx.default_kind();
        if let Some(blocks) = self.blocks_from_html(html, default_kind) {
            tx.insert_blocks_at_selection(blocks);
            return;
        }

        self.paste_plain(tx, &html_to_plain(html));
    }

    /// Replace the selection with the blocks `text` describes.
    pub fn paste_plain(&self, tx: &mut Transaction<'_>, text: &str) {
        if text.is_empty() {
            return;
        }

        if tx.is_verbatim_at_caret() {
            tx.insert_text_at_selection(text);
            return;
        }

        tx.insert_blocks_at_selection(blocks_from_plain(text, tx.default_kind()));
    }
}

impl Registry {
    /// The block a parsed element names, or the default kind when no plugin
    /// reads it.
    fn block_from_element(&self, element: HtmlElement, default_kind: BlockType) -> BlockData {
        let data = self
            .0
            .iter()
            .filter_map(|plugin| plugin.block_at())
            .find_map(|block| block.from_html(&element));
        let mut data =
            data.unwrap_or_else(|| BlockData::new(default_kind, element.inlines.clone()));
        data.children = element
            .children
            .into_iter()
            .map(|child| self.block_from_element(child, default_kind))
            .collect();

        data
    }

    /// The HTML of `block`, with the blocks inside it written inside its element.
    fn block_html(&self, block: &Block) -> String {
        let mut inner = inlines_to_html(block.inlines(), self);
        for child in block.children() {
            inner.push_str(&self.block_html(child));
        }

        match self.block_plugin(block.kind()) {
            Some(plugin) => plugin.html(block, &inner),
            None => format!("<p>{inner}</p>"),
        }
    }

    /// The blocks `html` carries: the envelope when it has one, the elements
    /// themselves otherwise.
    fn blocks_from_html(&self, html: &str, default_kind: BlockType) -> Option<Vec<BlockData>> {
        if let Some(json) = attribute(html, "data-wysiwyg") {
            let schema = self.schema(default_kind);
            if let Some(blocks) = blocks_from_json(&json, &schema, self) {
                return Some(blocks);
            }
        }

        let elements = parse_html(html, self);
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
    fn html_of(&self, blocks: &[Block]) -> String {
        let json = blocks_to_json(blocks);
        let body = blocks.iter().map(|block| self.block_html(block)).collect::<String>();

        format!("<div data-wysiwyg=\"{}\">{body}</div>", escape_attribute(&json))
    }

    /// The selection as a tree: the blocks the selection covers, with a block that
    /// another covered block carries nested inside it.
    fn selection_tree(&self, editor: &Editor) -> Vec<Block> {
        let document = editor.document();
        let blocks = editor.blocks_at_selection();
        let ids = blocks.iter().map(Block::id).collect::<HashSet<_>>();

        let mut roots = Vec::new();
        let mut children: HashMap<BlockId, Vec<Block>> = HashMap::new();
        for mut block in blocks.into_iter().rev() {
            let nested = children.remove(&block.id()).unwrap_or_default();
            block.children = nested.into_iter().rev().collect();
            match document.parent_of(block.id()).filter(|parent| ids.contains(parent)) {
                Some(parent) => children.entry(parent).or_default().push(block),
                None => roots.push(block),
            }
        }
        roots.reverse();

        roots
    }
}

/// The plain text of `blocks`, children included, with a blank line between two
/// blocks.
fn plain_of(blocks: &[Block]) -> String {
    fn collect(block: &Block, texts: &mut Vec<String>) {
        texts.push(block.text_plain());
        for child in block.children() {
            collect(child, texts);
        }
    }

    let mut texts = Vec::new();
    for block in blocks {
        collect(block, &mut texts);
    }

    texts.join("\n\n")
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

    BlockData::new(kind, inlines)
}

/// The HTML of one block's runs, with a tag per mark.
fn inlines_to_html(inlines: &[Inline], registry: &Registry) -> String {
    let mut html = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(inline) => {
                html.push_str(&wrap_marks(&escape_text(&inline.text), &inline.marks, registry));
            }
            Inline::Atom(atom) => html.push_str(&escape_text(atom.text())),
        }
    }
    html
}

/// `text` wrapped in one tag per mark the registry knows.
fn wrap_marks(text: &str, marks: &Marks, registry: &Registry) -> String {
    let mut text = text.to_string();
    for mark in marks.iter() {
        let Some(plugin) = registry.mark_plugin(mark) else {
            continue;
        };
        let Some(tag) = plugin.html_tags(mark).first().copied() else {
            continue;
        };
        text = format!("<{tag}>{text}</{tag}>");
    }
    text
}

/// The blocks `blocks` holds, as one JSON envelope.
fn blocks_to_json(blocks: &[Block]) -> String {
    envelope_to_json(blocks).to_string()
}

/// The blocks `blocks` holds, as one pretty-printed JSON envelope.
fn blocks_to_json_pretty(blocks: &[Block]) -> String {
    let value = envelope_to_json(blocks);
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())
}

/// The envelope value every JSON writer shares.
fn envelope_to_json(blocks: &[Block]) -> Value {
    let blocks = blocks.iter().map(block_to_json).collect::<Vec<_>>();

    json!({ "v": 2, "blocks": blocks })
}

/// One block as an envelope object.
fn block_to_json(block: &Block) -> Value {
    let content = block.inlines().iter().map(inline_to_json).collect::<Vec<_>>();
    let mut object = Map::new();
    object.insert("id".to_string(), Value::String(block.id().get().to_string()));
    object.insert("kind".to_string(), Value::String(block.kind().name().to_string()));
    object.insert("attrs".to_string(), attrs_to_json(block.attrs()));
    object.insert("content".to_string(), Value::Array(content));
    if !block.children().is_empty() {
        let children = block.children().iter().map(block_to_json).collect::<Vec<_>>();
        object.insert("children".to_string(), Value::Array(children));
    }

    Value::Object(object)
}

/// The blocks a JSON envelope holds, or `None` when the text is not one.
fn blocks_from_json(text: &str, schema: &Schema, registry: &Registry) -> Option<Vec<BlockData>> {
    let root: Value = serde_json::from_str(text).ok()?;
    if root.get("v")?.as_u64()? != 2 {
        return None;
    }

    root.get("blocks")?
        .as_array()?
        .iter()
        .map(|block| block_from_json(block, schema, registry))
        .collect()
}

/// One block from an envelope object.
fn block_from_json(value: &Value, schema: &Schema, registry: &Registry) -> Option<BlockData> {
    let kind = schema.block_type(value.get("kind")?.as_str()?)?;
    let attrs = attrs_from_json(value.get("attrs")?)?;
    let inlines = value
        .get("content")?
        .as_array()?
        .iter()
        .map(|inline| inline_from_json(inline, registry))
        .collect::<Option<Vec<_>>>()?;
    let children = match value.get("children") {
        Some(children) => children
            .as_array()?
            .iter()
            .map(|child| block_from_json(child, schema, registry))
            .collect::<Option<Vec<_>>>()?,
        None => Vec::new(),
    };

    let mut data = BlockData::new(kind, inlines).with_attrs(attrs);
    data.children = children;

    Some(data)
}

/// The attributes of one block or atom as an object.
fn attrs_to_json(attrs: &BlockAttrs) -> Value {
    Value::Object(
        attrs
            .entries()
            .map(|(key, value)| (key.to_string(), attr_to_json(value)))
            .collect::<Map<String, Value>>(),
    )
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

/// One text run or atom as an envelope object.
fn inline_to_json(inline: &Inline) -> Value {
    match inline {
        Inline::Text(inline) => json!({
            "type": "text",
            "text": inline.text,
            "marks": marks_to_json(&inline.marks),
        }),
        Inline::Atom(atom) => json!({
            "type": "atom",
            "kind": atom.kind().name(),
            "attrs": attrs_to_json(atom.attrs()),
            "text": atom.text(),
        }),
    }
}

/// One text run or atom from an envelope object.
fn inline_from_json(value: &Value, registry: &Registry) -> Option<Inline> {
    match value.get("type")?.as_str()? {
        "text" => {
            let text = value.get("text")?.as_str()?;
            let marks = marks_from_json(value.get("marks")?, registry)?;

            Some(Inline::Text(InlineText::new(text, marks)))
        }
        "atom" => {
            let kind = registry.atom_type(value.get("kind")?.as_str()?)?;
            let attrs = attrs_from_json(value.get("attrs")?)?;
            let text = value.get("text")?.as_str()?;

            Some(Inline::Atom(InlineAtom::new(kind, attrs, text)))
        }
        _ => None,
    }
}

/// The marks of one run as an array of `{ "type": name }` objects.
fn marks_to_json(marks: &Marks) -> Value {
    Value::Array(marks.iter().map(|mark| json!({ "type": mark.name() })).collect())
}

/// The marks of one run from an array of `{ "type": name }` objects.
///
/// A mark kind with no registered plugin is ignored.
fn marks_from_json(value: &Value, registry: &Registry) -> Option<Marks> {
    let mut marks = Marks::default();
    for entry in value.as_array()? {
        let name = entry.get("type")?.as_str()?;
        if let Some(mark) = registry.mark_type(name) {
            marks = marks.with(mark, true);
        }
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

/// Whether the block element named `tag` holds other block elements inside it.
fn is_container(tag: &str) -> bool {
    matches!(tag, "blockquote" | "aside" | "figure")
}

/// The text `html` shows, with every tag dropped and a blank line between two
/// blocks.
///
/// TODO: This is just for demo, it need a better approach for coverring the HTML tags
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
                "p" | "div" | "blockquote" | "aside" | "figure" | "figcaption" | "nav" | "li"
                | "tr" | "pre" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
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
fn parse_html<'a>(html: &'a str, registry: &'a Registry) -> Vec<HtmlElement> {
    let mut parser = Parser {
        rest: html,
        roots: Vec::new(),
        open: Vec::new(),
        marks: Vec::new(),
        lists: Vec::new(),
        registry,
    };
    parser.run();
    parser.finish();
    parser.roots
}

/// The state one HTML fragment is read with.
struct Parser<'a> {
    rest: &'a str,
    roots: Vec<HtmlElement>,
    open: Vec<HtmlElement>,
    marks: Vec<MarkType>,
    lists: Vec<bool>,
    registry: &'a Registry,
}

impl Parser<'_> {
    /// Attach `element` to the element holding it, or to the top level, dropping
    /// an element that carries nothing.
    fn attach(&mut self, element: HtmlElement) {
        if element.inlines.is_empty() && element.children.is_empty() && element.attrs.is_empty() {
            return;
        }

        self.push(element);
    }

    fn close(&mut self, name: &str) {
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "blockquote" | "aside"
            | "figure" | "figcaption" | "nav" | "li" => self.close_element(name),
            "ul" | "ol" => {
                self.lists.pop();
            }
            _ => {
                if let Some(mark) = self.registry.mark_for_html_tag(name) {
                    self.remove_mark(mark);
                }
            }
        }
    }

    /// Close every open block-level element that cannot hold blocks.
    fn close_blocks(&mut self) {
        while self.open.last().is_some_and(|element| !is_container(&element.tag)) {
            if let Some(element) = self.open.pop() {
                self.attach(element);
            }
        }
    }

    /// Close the innermost element when it carries `name`.
    fn close_element(&mut self, name: &str) {
        if self.open.last().is_some_and(|element| element.tag == name) {
            if let Some(element) = self.open.pop() {
                self.attach(element);
            }
        }
    }

    fn current_marks(&self) -> Marks {
        self.marks.iter().fold(Marks::default(), |marks, mark| marks.with(*mark, true))
    }

    /// Close every element still open, innermost first.
    fn finish(&mut self) {
        while let Some(element) = self.open.pop() {
            self.attach(element);
        }
    }

    fn open(&mut self, name: &str, attrs: BTreeMap<String, String>) {
        if name == "hr" {
            self.close_blocks();
            self.push(HtmlElement {
                tag: "hr".to_string(),
                attrs,
                inlines: Vec::new(),
                children: Vec::new(),
            });
            return;
        }

        if name == "img" {
            self.close_blocks();
            if let Some(figure) = self.open.last_mut().filter(|element| element.tag == "figure") {
                figure.attrs.extend(attrs);
            } else {
                self.push(HtmlElement {
                    tag: "img".to_string(),
                    attrs,
                    inlines: Vec::new(),
                    children: Vec::new(),
                });
            }
            return;
        }

        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "blockquote" | "aside"
            | "figure" | "figcaption" | "nav" | "li" => self.open_element(name, attrs),
            "ul" => self.lists.push(false),
            "ol" => self.lists.push(true),
            "br" => {
                if let Some(current) = self.open.last_mut() {
                    current.inlines.push(Inline::Text(InlineText::new("\n", Marks::default())));
                }
            }
            _ => {
                if let Some(mark) = self.registry.mark_for_html_tag(name) {
                    self.marks.push(mark);
                }
            }
        }
    }

    /// Open a block-level element. Only a container holds blocks inside it, so
    /// any other open block-level element is closed first.
    fn open_element(&mut self, name: &str, attrs: BTreeMap<String, String>) {
        self.close_blocks();

        let mut attrs = attrs;
        if name == "li" {
            let ordered = self.lists.last().copied().unwrap_or(false);
            attrs.insert("ordered".to_string(), ordered.to_string());
        }
        self.open.push(HtmlElement {
            tag: name.to_string(),
            attrs,
            inlines: Vec::new(),
            children: Vec::new(),
        });
    }

    fn open_pre(&mut self, attrs: BTreeMap<String, String>) {
        self.close_blocks();
        let end = self.rest.find("</pre>").unwrap_or(self.rest.len());
        let text = decode_entities(&self.rest[..end]);
        let inlines = if text.is_empty() {
            Vec::new()
        } else {
            vec![Inline::Text(InlineText::new(text, Marks::default()))]
        };
        self.push(HtmlElement { tag: "pre".to_string(), attrs, inlines, children: Vec::new() });

        let skip = (end + "</pre>".len()).min(self.rest.len());
        self.rest = &self.rest[skip..];
    }

    /// Attach `element` to the element holding it, or to the top level.
    fn push(&mut self, element: HtmlElement) {
        match self.open.last_mut() {
            Some(parent) => parent.children.push(element),
            None => self.roots.push(element),
        }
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
        let Some(current) = self.open.last_mut() else {
            return;
        };
        current.inlines.push(Inline::Text(InlineText::new(text, marks)));
    }

    fn remove_mark(&mut self, mark: MarkType) {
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
    use crate::model::{
        AtomType, BlockId, BlockRule, ChildrenRule, Document, GraphemeOffset, InlineAtom, MarkType,
    };
    use crate::plugin::{AtomPlugin, BlockPlugin, MarkPlugin, Plugin};
    use freya::prelude::*;
    use theme::Theme;

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A mark for the clipboard tests.
    const BOLD: MarkType = MarkType::new("bold");

    /// A mark for the clipboard tests.
    const ITALIC: MarkType = MarkType::new("italic");

    /// A mark for the clipboard tests.
    const CODE: MarkType = MarkType::new("code");

    /// A mark for the clipboard tests.
    const STRIKETHROUGH: MarkType = MarkType::new("strikethrough");

    /// A kind that holds other blocks.
    const QUOTE: BlockType = BlockType::new("quote");

    /// A plugin that draws the default text block.
    struct Text;

    impl Plugin for Text {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for Text {
        fn kind(&self) -> BlockType {
            TEXT
        }
    }

    /// A plugin that holds other blocks and writes itself as a quote.
    struct Quote;

    impl Plugin for Quote {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for Quote {
        fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
            (element.tag == "blockquote").then(|| BlockData::new(QUOTE, element.inlines.clone()))
        }

        fn html(&self, _block: &Block, inner: &str) -> String {
            format!("<blockquote>{inner}</blockquote>")
        }

        fn kind(&self) -> BlockType {
            QUOTE
        }
    }

    /// A plugin that draws mention atoms.
    struct Mention;

    impl Plugin for Mention {
        fn atom(&self) -> Option<&dyn AtomPlugin> {
            Some(self)
        }
    }

    impl AtomPlugin for Mention {
        fn kind(&self) -> AtomType {
            AtomType::new("mention")
        }

        fn render(&self, _atom: &InlineAtom, _theme: &Theme) -> Element {
            unimplemented!()
        }
    }

    /// A plugin that declares the four test marks.
    struct TestMarks;

    impl Plugin for TestMarks {
        fn mark(&self) -> Option<&dyn MarkPlugin> {
            Some(self)
        }
    }

    impl MarkPlugin for TestMarks {
        fn kinds(&self) -> &'static [MarkType] {
            &[BOLD, ITALIC, CODE, STRIKETHROUGH]
        }

        fn style(&self, _kind: MarkType, span: Span<'static>, _theme: &Theme) -> Span<'static> {
            span
        }

        fn html_tags(&self, kind: MarkType) -> &'static [&'static str] {
            if kind == BOLD {
                &["strong", "b"]
            } else if kind == ITALIC {
                &["em", "i"]
            } else if kind == CODE {
                &["code"]
            } else if kind == STRIKETHROUGH {
                &["s", "del"]
            } else {
                &[]
            }
        }
    }

    fn registry() -> Registry {
        Registry::new(vec![Box::new(Text), Box::new(Quote), Box::new(TestMarks)])
    }

    fn atom_registry() -> Registry {
        Registry::new(vec![Box::new(Text), Box::new(Quote), Box::new(Mention), Box::new(TestMarks)])
    }

    fn parse(html: &str) -> Vec<HtmlElement> {
        super::parse_html(html, &registry())
    }

    fn make_editor(blocks: &[(BlockType, BlockAttrs, &str)]) -> Editor {
        Editor::new(
            Document::from_blocks(blocks.iter().map(|(kind, attrs, text)| {
                BlockData::from_text(*kind, text).with_attrs(attrs.clone())
            })),
            Schema::new(TEXT),
        )
    }

    fn texts(editor: &Editor) -> Vec<String> {
        editor.document().blocks().iter().map(Block::text_plain).collect()
    }

    #[test]
    fn document_json_matches_the_clipboard_envelope() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::from_number("level", 2), "Body")]);
        let id = editor.document().blocks()[0].id();
        editor.transaction().toggle_mark(id, GraphemeOffset::ZERO..GraphemeOffset::new(4), BOLD);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(4) }, true);

        let json = document_json(&editor);
        let value: Value = serde_json::from_str(&json).unwrap();

        assert_eq!(json, blocks_to_json(editor.document().blocks()));
        assert_eq!(value["v"], 2);
        assert_eq!(value["blocks"][0]["kind"], "text");
        assert_eq!(value["blocks"][0]["attrs"]["level"], 2);
        assert_eq!(value["blocks"][0]["content"][0]["type"], "text");
        assert_eq!(value["blocks"][0]["content"][0]["text"], "Body");
        assert_eq!(value["blocks"][0]["content"][0]["marks"][0]["type"], "bold");
    }

    #[test]
    fn document_json_pretty_matches_the_compact_envelope() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::from_number("level", 2), "Body")]);
        let id = editor.document().blocks()[0].id();
        editor.transaction().toggle_mark(id, GraphemeOffset::ZERO..GraphemeOffset::new(4), BOLD);

        let pretty = document_json_pretty(&editor);
        let pretty_value: Value = serde_json::from_str(&pretty).unwrap();
        let compact_value: Value = serde_json::from_str(&document_json(&editor)).unwrap();

        assert!(pretty.lines().count() > 1);
        assert_eq!(pretty_value, compact_value);
    }

    #[test]
    fn document_json_encodes_an_atom() {
        let attrs = BlockAttrs::from_text("user", "u_alice")
            .with_flag("pinned", true)
            .with_number("rank", 3);
        let atom = InlineAtom::new(AtomType::new("mention"), attrs, "@Alice");
        let editor = Editor::new(
            Document::from_blocks([BlockData::new(TEXT, vec![Inline::Atom(atom)])]),
            Schema::new(TEXT),
        );

        let json = document_json(&editor);
        let value: Value = serde_json::from_str(&json).unwrap();
        let inline = &value["blocks"][0]["content"][0];

        assert_eq!(value["v"], 2);
        assert_eq!(inline["type"], "atom");
        assert_eq!(inline["kind"], "mention");
        assert_eq!(inline["attrs"]["user"], "u_alice");
        assert_eq!(inline["attrs"]["pinned"], true);
        assert_eq!(inline["attrs"]["rank"], 3);
        assert_eq!(inline["text"], "@Alice");
    }

    #[test]
    fn a_json_envelope_round_trips_an_atom() {
        let attrs = BlockAttrs::from_text("user", "u_alice")
            .with_flag("pinned", true)
            .with_number("rank", 3);
        let atom = InlineAtom::new(AtomType::new("mention"), attrs, "@Alice");
        let editor = Editor::new(
            Document::from_blocks([BlockData::new(TEXT, vec![Inline::Atom(atom)])]),
            Schema::new(TEXT),
        );
        let json = document_json(&editor);

        let blocks = blocks_from_json(&json, &Schema::new(TEXT), &atom_registry()).unwrap();
        let Inline::Atom(atom) = &blocks[0].inlines[0] else { panic!() };

        assert_eq!(atom.kind(), AtomType::new("mention"));
        assert_eq!(atom.attrs().text("user"), Some("u_alice"));
        assert_eq!(atom.attrs().flag("pinned"), Some(true));
        assert_eq!(atom.attrs().number("rank"), Some(3));
        assert_eq!(atom.text(), "@Alice");
    }

    #[test]
    fn an_atom_unknown_to_the_registry_is_rejected() {
        let atom = InlineAtom::new(AtomType::new("unknown"), BlockAttrs::default(), "@Ghost");
        let editor = Editor::new(
            Document::from_blocks([BlockData::new(TEXT, vec![Inline::Atom(atom)])]),
            Schema::new(TEXT),
        );
        let json = document_json(&editor);

        assert_eq!(blocks_from_json(&json, &Schema::new(TEXT), &registry()), None);
    }

    #[test]
    fn an_atom_survives_a_html_round_trip() {
        let attrs = BlockAttrs::from_text("user", "u_alice");
        let atom = InlineAtom::new(AtomType::new("mention"), attrs, "@Alice");
        let editor = Editor::new(
            Document::from_blocks([BlockData::new(TEXT, vec![Inline::Atom(atom)])]),
            Schema::new(TEXT),
        );
        let html = atom_registry().html_of(editor.document().blocks());
        assert!(html.contains("data-wysiwyg"));

        let mut pasted = make_editor(&[(TEXT, BlockAttrs::default(), "")]);
        {
            let mut tx = pasted.transaction();
            atom_registry().paste(&mut tx, &html);
        }

        let Inline::Atom(atom) = &pasted.document().blocks()[0].inlines()[0] else { panic!() };
        assert_eq!(atom.kind(), AtomType::new("mention"));
        assert_eq!(atom.attrs().text("user"), Some("u_alice"));
        assert_eq!(atom.text(), "@Alice");
    }

    #[test]
    fn a_json_envelope_round_trips_attrs_and_marks() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::from_number("level", 2), "Body")]);
        let id = editor.document().blocks()[0].id();
        editor.transaction().toggle_mark(id, GraphemeOffset::ZERO..GraphemeOffset::new(4), BOLD);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::new(4) }, true);

        let (plain, html) = registry().copy(&editor).unwrap();
        assert_eq!(plain, "Body");
        assert!(html.contains("data-wysiwyg"));

        let mut pasted = make_editor(&[(TEXT, BlockAttrs::default(), "")]);
        {
            let mut tx = pasted.transaction();
            registry().paste(&mut tx, &html);
        }

        assert_eq!(pasted.document().blocks()[0].attrs().number("level"), Some(2));
        assert!(
            pasted.document().blocks()[0]
                .common_marks(GraphemeOffset::ZERO..GraphemeOffset::new(4))
                .has(BOLD)
        );
    }

    #[test]
    fn a_blank_line_starts_a_block_and_a_single_newline_stays_inside_it() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::default(), "")]);

        {
            let mut tx = editor.transaction();
            registry().paste_plain(&mut tx, "one\ntwo\n\nthree");
        }

        assert_eq!(texts(&editor), ["one\ntwo", "three"]);
    }

    #[test]
    fn an_html_fragment_pastes_its_text() {
        let mut editor = make_editor(&[(TEXT, BlockAttrs::default(), "")]);

        {
            let mut tx = editor.transaction();
            registry().paste(&mut tx, "<p>one &amp; two</p><p>three</p>");
        }

        assert_eq!(texts(&editor), ["one & two", "three"]);
    }

    #[test]
    fn a_divider_element_has_no_inlines() {
        let elements = parse("<p>a</p><hr><p>b</p>");

        assert_eq!(elements.len(), 3);
        assert_eq!(elements[1].tag, "hr");
        assert!(elements[1].inlines.is_empty());
    }

    #[test]
    fn a_nav_with_data_plugin_toc_is_parsed_without_content() {
        let elements = parse("<nav data-plugin-toc=\"\"></nav>");

        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].tag, "nav");
        assert_eq!(elements[0].attrs.get("data-plugin-toc"), Some(&String::new()));
    }

    #[test]
    fn a_blockquote_element_carries_its_runs() {
        let elements = parse("<blockquote>a &amp; b</blockquote><p>c</p>");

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
        let elements = parse("<h2>Title</h2><p>Body</p>");

        assert_eq!(elements.len(), 2);
        assert_eq!(elements[0].tag, "h2");
        assert_eq!(elements[0].inlines, [Inline::Text(InlineText::new("Title", Marks::default()))]);
    }

    #[test]
    fn a_list_item_reads_the_list_it_is_in() {
        let elements = parse("<ol><li>one</li><li>two</li></ol>");

        assert_eq!(elements.len(), 2);
        assert_eq!(elements[0].attrs.get("ordered"), Some(&"true".to_string()));
    }

    #[test]
    fn an_inline_tag_marks_the_runs_it_wraps() {
        let elements = parse("<p>a<strong>b</strong>c</p>");
        let inlines = &elements[0].inlines;

        assert_eq!(inlines.len(), 3);
        let Inline::Text(first) = &inlines[0] else { panic!() };
        let Inline::Text(second) = &inlines[1] else { panic!() };
        assert!(!first.marks.has(BOLD));
        assert!(second.marks.has(BOLD));
    }

    #[test]
    fn an_aside_element_carries_its_own_text_and_children() {
        let elements = parse("<aside data-icon=\"x\">own<p>child</p></aside>");

        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].tag, "aside");
        assert_eq!(elements[0].attrs.get("data-icon"), Some(&"x".to_string()));
        assert_eq!(elements[0].inlines, [Inline::Text(InlineText::new("own", Marks::default()))]);
        assert_eq!(elements[0].children.len(), 1);
        assert_eq!(elements[0].children[0].tag, "p");
    }

    #[test]
    fn a_blockquote_fragment_pastes_its_children() {
        let blocks =
            registry().blocks_from_html("<blockquote>own<p>child</p></blockquote>", TEXT).unwrap();

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, QUOTE);
        assert_eq!(blocks[0].inlines, [Inline::Text(InlineText::new("own", Marks::default()))]);
        assert_eq!(blocks[0].children.len(), 1);
        assert_eq!(blocks[0].children[0].kind, TEXT);
    }

    #[test]
    fn a_block_writes_the_blocks_inside_it() {
        let mut quote = Block::with_text(BlockId::new(), QUOTE, "own");
        quote.children.push(Block::with_text(BlockId::new(), TEXT, "child"));

        let html = registry().html_of(&[quote]);

        assert!(html.contains("<blockquote>own<p>child</p></blockquote>"));
    }

    #[test]
    fn a_json_envelope_round_trips_children() {
        let mut quote = Block::with_text(BlockId::new(), QUOTE, "own");
        quote.children.push(Block::with_text(BlockId::new(), TEXT, "child"));

        let json = blocks_to_json(&[quote]);
        let mut schema = Schema::new(TEXT);
        schema.insert(QUOTE, BlockRule::default());
        let blocks = blocks_from_json(&json, &schema, &registry()).unwrap();

        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, QUOTE);
        assert_eq!(blocks[0].children.len(), 1);
        assert_eq!(blocks[0].children[0].kind, TEXT);
    }

    #[test]
    fn a_div_still_yields_sibling_blocks() {
        let elements = parse("<div><p>a</p></div><p>b</p>");

        assert_eq!(elements.len(), 2);
        assert_eq!(elements[0].tag, "p");
        assert!(elements[0].children.is_empty());
        assert_eq!(elements[1].tag, "p");
    }

    #[test]
    fn a_figure_reads_the_img_attrs_and_keeps_only_its_figcaption_child() {
        let elements = parse(
            "<figure data-plugin-image=\"\"><img src=\"https://example.com/a.png\"><figcaption>cap</figcaption></figure>",
        );

        assert_eq!(elements.len(), 1);
        assert_eq!(elements[0].tag, "figure");
        assert_eq!(elements[0].attrs.get("src"), Some(&"https://example.com/a.png".to_string()));
        assert_eq!(elements[0].children.len(), 1);
        assert_eq!(elements[0].children[0].tag, "figcaption");
        assert_eq!(
            elements[0].children[0].inlines,
            [Inline::Text(InlineText::new("cap", Marks::default()))]
        );
    }

    #[test]
    fn a_standalone_img_element_carries_its_src() {
        let elements = parse("<p>a</p><img src=\"https://example.com/b.png\"><p>c</p>");

        assert_eq!(elements.len(), 3);
        assert_eq!(elements[1].tag, "img");
        assert_eq!(elements[1].attrs.get("src"), Some(&"https://example.com/b.png".to_string()));
        assert!(elements[1].children.is_empty());
    }

    #[test]
    fn a_copied_quote_carries_its_child_and_leaves_the_rest_out() {
        let mut quote = Block::with_text(BlockId::new(), QUOTE, "own");
        let child = Block::with_text(BlockId::new(), TEXT, "child");
        let after = Block::with_text(BlockId::new(), TEXT, "after");
        let (quote_id, child_id) = (quote.id(), child.id());
        quote.children.push(child);
        quote.children.push(after);
        let mut schema = Schema::new(TEXT);
        schema.insert(QUOTE, BlockRule { children: ChildrenRule::Any, ..BlockRule::default() });
        let mut editor = Editor::new(Document::from_tree(vec![quote]), schema);
        editor.place_caret(Point { block_id: quote_id, index: GraphemeOffset::ZERO }, false);
        editor.place_caret(Point { block_id: child_id, index: GraphemeOffset::new(5) }, true);

        let (plain, html) = registry().copy(&editor).unwrap();

        assert_eq!(plain, "own\n\nchild");
        assert!(html.contains("<blockquote>own<p>child</p></blockquote>"));
        assert!(!html.contains("after"));
    }
}
