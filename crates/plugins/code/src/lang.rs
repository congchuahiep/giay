//! The grammars a code block is highlighted with.

use std::cell::RefCell;

use freya::prelude::*;
use tree_sitter::{Language, Parser, Query, QueryCursor, StreamingIterator};

use crate::theme::{self, CodeColor};

/// The languages the picker offers, in order.
pub(super) const NAMES: &[&str] = &[crate::DEFAULT_LANGUAGE, "rust", "typescript"];

/// A grammar and the highlight query that goes with it.
pub(super) struct Syntax {
    pub language: Language,
    pub highlights: &'static str,
}

pub fn rust_syntax() -> Syntax {
    Syntax {
        language: tree_sitter_rust::LANGUAGE.into(),
        highlights: tree_sitter_rust::HIGHLIGHTS_QUERY,
    }
}

/// The TypeScript grammar and its highlight query.
pub fn typescript_syntax() -> Syntax {
    Syntax {
        language: tree_sitter_typescript::LANGUAGE_TSX.into(),
        highlights: tree_sitter_typescript::HIGHLIGHTS_QUERY,
    }
}

/// The spans `text` is drawn with when it is written in `language`, or `None`
/// when no grammar covers it.
pub(super) fn spans(language: &str, text: &str, editor: &Theme) -> Option<Vec<Span<'static>>> {
    let name = canonical(language)?;

    HIGHLIGHTERS.with(|highlighter| {
        let mut highlighter = highlighter.borrow_mut();

        if !highlighter.iter().any(|(key, _)| *key == name) {
            highlighter.push((name, Highlighter::new(syntax(name)?)?));
        }

        let (_, highlighter) = highlighter.iter_mut().find(|(key, _)| *key == name)?;
        Some(highlighter.spans(text, |capture| color_of(capture, editor)))
    })
}

thread_local! {
    /// The highlighter of each language, built when the language is first used.
    static HIGHLIGHTERS: RefCell<Vec<(&'static str, Highlighter)>> =
        const { RefCell::new(Vec::new()) };
}

/// The name `language` is highlighted under, when a grammar covers it.
fn canonical(language: &str) -> Option<&'static str> {
    match language {
        "rust" => Some("rust"),
        "typescript" => Some("typescript"),
        _ => None,
    }
}

/// The syntax the `name` language is highlighted with.
fn syntax(name: &str) -> Option<Syntax> {
    match name {
        "rust" => Some(rust_syntax()),
        "typescript" => Some(typescript_syntax()),
        _ => None,
    }
}

/// A grammar, its query, and the parser that runs it.
struct Highlighter {
    parser: Parser,
    query: Query,
}

impl Highlighter {
    fn new(syntax: Syntax) -> Option<Self> {
        let query = Query::new(&syntax.language, syntax.highlights).ok()?;
        let mut parser = Parser::new();
        parser.set_language(&syntax.language).ok()?;

        Some(Self { parser, query })
    }
}

impl Highlighter {
    /// `text` split into the spans its captures cover, covering it exactly.
    fn spans(&mut self, text: &str, color: impl Fn(&str) -> Option<Color>) -> Vec<Span<'static>> {
        let Some(tree) = self.parser.parse(text, None) else {
            return vec![Span::new(text.to_string())];
        };

        let mut cursor = QueryCursor::new();
        let mut captures = cursor.captures(&self.query, tree.root_node(), text.as_bytes());
        let names = self.query.capture_names();
        let mut colors: Vec<Option<Color>> = vec![None; text.len()];

        while let Some((matched, index)) = {
            captures.advance();
            captures.get()
        } {
            let capture = matched.captures[*index];
            let Some(color) = color(names[capture.index as usize]) else {
                continue;
            };

            for byte in capture.node.byte_range() {
                colors[byte] = Some(color);
            }
        }

        spans_of(text, &colors)
    }
}

/// The spans `text` is drawn with, given the color of every byte.
fn spans_of(text: &str, colors: &[Option<Color>]) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut at = 0;

    while at < text.len() {
        let color = colors[at];
        let mut end = at + 1;
        while end < text.len() && colors[end] == color {
            end += 1;
        }
        while end < text.len() && !text.is_char_boundary(end) {
            end += 1;
        }

        let slice = text[at..end].to_string();
        spans.push(match color {
            Some(color) => Span::new(slice).color(color),
            None => Span::new(slice),
        });
        at = end;
    }

    spans
}

/// The color the capture `capture` is drawn with, if the theme has one.
fn color_of(capture: &str, theme: &Theme) -> Option<Color> {
    role_of(capture).and_then(|role| theme::color(theme, role))
}

/// The slot a capture name belongs to.
fn role_of(capture: &str) -> Option<CodeColor> {
    match capture.split('.').next().unwrap_or(capture) {
        "keyword" => Some(CodeColor::Keyword),
        "string" => Some(CodeColor::String),
        "comment" => Some(CodeColor::Comment),
        "number" | "constant" => Some(CodeColor::Number),
        "function" => Some(CodeColor::Function),
        "type" | "constructor" => Some(CodeColor::Type),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn highlighter(name: &str) -> Highlighter {
        Highlighter::new(syntax(name).expect("a grammar for every name in NAMES"))
            .expect("the grammar and its query load")
    }

    fn covered(spans: &[Span<'static>]) -> String {
        spans.iter().map(|span| span.text.as_ref()).collect()
    }

    #[test]
    fn rust_highlights_cover_the_text() {
        let text = "// hi\nfn main() { let s = \"a\"; }\n";

        assert_eq!(covered(&highlighter("rust").spans(text, |_| None)), text);
    }

    #[test]
    fn typescript_highlights_cover_the_text() {
        let text = "const x: number = 1;\nfunction f(a: string): void {}\n";

        assert_eq!(covered(&highlighter("typescript").spans(text, |_| None)), text);
    }

    #[test]
    fn a_capture_name_picks_its_slot() {
        assert_eq!(role_of("keyword"), Some(CodeColor::Keyword));
        assert_eq!(role_of("string.escape"), Some(CodeColor::String));
        assert_eq!(role_of("comment.documentation"), Some(CodeColor::Comment));
        assert_eq!(role_of("constant.builtin"), Some(CodeColor::Number));
        assert_eq!(role_of("type.builtin"), Some(CodeColor::Type));
        assert_eq!(role_of("variable.parameter"), None);
    }

    #[test]
    fn only_the_languages_with_a_grammar_are_canonical() {
        assert_eq!(canonical("rust"), Some("rust"));
        assert_eq!(canonical("typescript"), Some("typescript"));
        assert_eq!(canonical("plaintext"), None);
        assert_eq!(canonical("python"), None);
    }
}
