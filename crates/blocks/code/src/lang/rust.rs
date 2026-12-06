//! The Rust grammar.

use super::Syntax;

/// The Rust grammar and its highlight query.
pub(super) fn syntax() -> Syntax {
    Syntax {
        language: tree_sitter_rust::LANGUAGE.into(),
        highlights: tree_sitter_rust::HIGHLIGHTS_QUERY,
    }
}
