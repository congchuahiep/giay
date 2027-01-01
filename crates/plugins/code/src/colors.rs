//! The color slots a code block reads from the editor theme.

use freya::prelude::*;
use theme::{ColorSlot, Theme, ThemeColor, ThemeToken};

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

    /// The slot the editor theme stores this color under.
    pub const fn slot(self) -> ColorSlot {
        ColorSlot::new(match self {
            Self::Background => "code.background",
            Self::Keyword => "code.keyword",
            Self::String => "code.string",
            Self::Comment => "code.comment",
            Self::Number => "code.number",
            Self::Function => "code.function",
            Self::Type => "code.type",
        })
    }
}

impl ThemeToken for CodeColor {
    fn resolve(self, theme: &Theme) -> Color {
        if let Some(color) = theme.slot(self.slot()) {
            return color;
        }

        match self {
            Self::Background => theme.color(ThemeColor::BgSurface),
            Self::Keyword => theme.color(ThemeColor::TextAccent),
            Self::String => theme.color(ThemeColor::TextSuccess),
            Self::Comment => theme.color(ThemeColor::TextMuted),
            Self::Number => theme.color(ThemeColor::TextWarning),
            Self::Function => theme.color(ThemeColor::TextDanger),
            Self::Type => theme.color(ThemeColor::TextInfo),
        }
    }
}
