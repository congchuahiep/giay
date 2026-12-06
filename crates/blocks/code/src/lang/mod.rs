//! The grammars a code block is highlighted with, and the colors they use.

use std::cell::RefCell;

use freya::prelude::*;
use tree_sitter::{Language, Parser, Query, QueryCursor, StreamingIterator};

mod rust;
mod typescript;

/// The languages the picker offers, in order.
pub(super) const NAMES: &[&str] = &["rust", "typescript"];

/// A grammar and the highlight query that goes with it.
pub(super) struct Syntax {
    pub language: Language,
    pub highlights: &'static str,
}

/// The spans `text` is drawn with when it is written in `language`, or `None`
/// when no grammar covers it.
pub(super) fn spans(language: &str, text: &str, theme: &Theme) -> Option<Vec<Span<'static>>> {
    let name = canonical(language)?;
    let palette = Palette::of(theme);

    HIGHLIGHTERS.with(|highlighter| {
        let mut highlighter = highlighter.borrow_mut();

        if !highlighter.iter().any(|(key, _)| *key == name) {
            highlighter.push((name, Highlighter::new(syntax(name)?)?));
        }

        let (_, highlighter) = highlighter.iter_mut().find(|(key, _)| *key == name)?;
        Some(highlighter.spans(text, &palette))
    })
}

thread_local! {
    /// The highlighter of each language, built when the language is first used.
    static HIGHLIGHTERS: RefCell<Vec<(&'static str, Highlighter)>> =
        const { RefCell::new(Vec::new()) };
}

/// The name `language` is highlighted under, when a grammar covers it.
fn canonical(language: &str) -> Option<&'static str> {
    NAMES.iter().copied().find(|name| *name == language)
}

/// The syntax the `name` language is highlighted with.
fn syntax(name: &str) -> Option<Syntax> {
    match name {
        "rust" => Some(rust::syntax()),
        "typescript" => Some(typescript::syntax()),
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
    fn spans(&mut self, text: &str, palette: &Palette) -> Vec<Span<'static>> {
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
            let Some(color) = color_of(names[capture.index as usize], palette) else {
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

/// The color the capture `name` is drawn with, when the palette covers it.
fn color_of(name: &str, palette: &Palette) -> Option<Color> {
    match name.split('.').next().unwrap_or(name) {
        "keyword" => Some(palette.keyword),
        "string" => Some(palette.string),
        "comment" => Some(palette.comment),
        "number" | "constant" => Some(palette.number),
        "function" => Some(palette.function),
        "type" | "constructor" => Some(palette.kind),
        _ => None,
    }
}

/// The GitHub colors a capture is drawn with.
struct Palette {
    keyword: Color,
    string: Color,
    comment: Color,
    number: Color,
    function: Color,
    kind: Color,
}

impl Palette {
    fn of(theme: &Theme) -> Self {
        if is_light(theme.color(ColorRole::TextPrimary)) {
            Self {
                keyword: Color::from_argb(255, 0xCF, 0x22, 0x2E),
                string: Color::from_argb(255, 0x0A, 0x30, 0x69),
                comment: Color::from_argb(255, 0x6E, 0x77, 0x81),
                number: Color::from_argb(255, 0x05, 0x50, 0xAE),
                function: Color::from_argb(255, 0x82, 0x50, 0xDF),
                kind: Color::from_argb(255, 0x95, 0x38, 0x00),
            }
        } else {
            Self {
                keyword: Color::from_argb(255, 0xFF, 0x7B, 0x72),
                string: Color::from_argb(255, 0xA5, 0xD6, 0xFF),
                comment: Color::from_argb(255, 0x8B, 0x94, 0x9E),
                number: Color::from_argb(255, 0x79, 0xC0, 0xFF),
                function: Color::from_argb(255, 0xD2, 0xA8, 0xFF),
                kind: Color::from_argb(255, 0xFF, 0xA6, 0x57),
            }
        }
    }
}

/// Whether `color` is closer to white than to black.
fn is_light(color: Color) -> bool {
    u16::from(color.r()) + u16::from(color.g()) + u16::from(color.b()) > 3 * 128
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette() -> Palette {
        Palette {
            keyword: Color::from_argb(255, 1, 0, 0),
            string: Color::from_argb(255, 2, 0, 0),
            comment: Color::from_argb(255, 3, 0, 0),
            number: Color::from_argb(255, 4, 0, 0),
            function: Color::from_argb(255, 5, 0, 0),
            kind: Color::from_argb(255, 6, 0, 0),
        }
    }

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

        assert_eq!(covered(&highlighter("rust").spans(text, &palette())), text);
    }

    #[test]
    fn typescript_highlights_cover_the_text() {
        let text = "const x: number = 1;\nfunction f(a: string): void {}\n";

        assert_eq!(covered(&highlighter("typescript").spans(text, &palette())), text);
    }

    #[test]
    fn a_capture_name_picks_its_family_color() {
        let palette = palette();

        assert_eq!(color_of("keyword", &palette), Some(palette.keyword));
        assert_eq!(color_of("string.escape", &palette), Some(palette.string));
        assert_eq!(color_of("comment.documentation", &palette), Some(palette.comment));
        assert_eq!(color_of("constant.builtin", &palette), Some(palette.number));
        assert_eq!(color_of("type.builtin", &palette), Some(palette.kind));
        assert_eq!(color_of("variable.parameter", &palette), None);
    }

    #[test]
    fn only_the_languages_with_a_grammar_are_canonical() {
        assert_eq!(canonical("rust"), Some("rust"));
        assert_eq!(canonical("typescript"), Some("typescript"));
        assert_eq!(canonical("python"), None);
    }
}
