//! The color slots a code block reads from the editor theme.

use freya::prelude::*;

/// The colors a code block is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeColor {
    Background,
    Keyword,
    String,
    Comment,
    Number,
    Function,
    Type,
}

impl CodeColor {
    /// Every slot, in the order a theme fills them.
    pub const ALL: &[CodeColor] = &[
        CodeColor::Background,
        CodeColor::Keyword,
        CodeColor::String,
        CodeColor::Comment,
        CodeColor::Number,
        CodeColor::Function,
        CodeColor::Type,
    ];

    /// The key the editor theme stores this color under.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Background => "code.background",
            Self::Keyword => "code.keyword",
            Self::String => "code.string",
            Self::Comment => "code.comment",
            Self::Number => "code.number",
            Self::Function => "code.function",
            Self::Type => "code.type",
        }
    }
}

/// The color the editor theme stores for `role`, if it stores one.
pub(super) fn color(theme: &Theme, role: CodeColor) -> Option<Color> {
    theme.variables.try_get::<Color>(role.key()).copied()
}
