//! The TypeScript grammar.

use super::Syntax;

/// The TypeScript grammar and its highlight query.
pub(super) fn syntax() -> Syntax {
    Syntax {
        language: tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        highlights: tree_sitter_typescript::HIGHLIGHTS_QUERY,
    }
}
