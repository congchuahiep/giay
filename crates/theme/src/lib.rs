//! Color token identifiers and the theme values resolved from them.

use std::collections::HashMap;

use freya::prelude::*;

/// A standard color token of the editor interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThemeColor {
    /// Fill of the whole application window.
    Bg,
    /// Surface of a content card or block.
    BgSurface,
    /// Surface of a popup or menu.
    BgPopup,
    /// Surface of a hovered item.
    BgHover,
    /// Surface of a selected item.
    BgSelected,
    /// Overlay drawn over text for caret and selection highlights.
    BgHighlight,
    /// Surface of a primary action or accent control.
    BgAccent,
    /// Surface of a disabled or read-only area.
    BgMuted,
    /// Light success surface.
    BgSuccess,
    /// Light warning surface.
    BgWarning,
    /// Light danger surface.
    BgDanger,
    /// Light info surface.
    BgInfo,
    /// Default content text.
    Text,
    /// Secondary text such as captions and descriptions.
    TextSecondary,
    /// Faint text for metadata and read-only content.
    TextMuted,
    /// Placeholder text for empty blocks and inputs.
    TextPlaceholder,
    /// Text drawn on an accent or dark surface.
    TextInverse,
    /// Text that uses the accent color.
    TextAccent,
    /// Success-colored text.
    TextSuccess,
    /// Warning-colored text.
    TextWarning,
    /// Danger-colored text.
    TextDanger,
    /// Info-colored text.
    TextInfo,
    /// Default border.
    Border,
    /// Strong border for surfaces that need separation.
    BorderStrong,
    /// Border of a disabled or read-only control.
    BorderMuted,
    /// Accent color for icons, strokes and indicators.
    Accent,
    /// Stroke of a keyboard focus ring.
    Focus,
    /// Flat color of a disabled control or icon.
    Disabled,
    /// Backdrop behind a modal.
    Overlay,
    /// Shadow of a popup or card.
    Shadow,
}

/// The mode a palette is chosen for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

/// The identifier of a plugin-owned color slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ColorSlot(&'static str);

impl ColorSlot {
    /// A slot identified by `id`.
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }
}

/// A color token that resolves to a `Color` against a `Theme`.
pub trait ThemeToken: Copy {
    /// Resolves the color of this token in `theme`.
    fn resolve(self, theme: &Theme) -> Color;
}

impl ThemeToken for ThemeColor {
    fn resolve(self, theme: &Theme) -> Color {
        theme.colors.get(&self).copied().unwrap_or(Color::TRANSPARENT)
    }
}

/// The resolved colors of one theme mode.
#[derive(Clone, PartialEq)]
pub struct Theme {
    mode: ThemeMode,
    colors: HashMap<ThemeColor, Color>,
    slots: HashMap<ColorSlot, Color>,
}

impl Theme {
    /// A `mode` theme with `palette` as its standard colors and no plugin slots.
    pub fn new(mode: ThemeMode, palette: &[(ThemeColor, Color)]) -> Self {
        Self { mode, colors: palette.iter().copied().collect(), slots: HashMap::new() }
    }

    /// The same theme with `slots` added or replaced.
    pub fn with_slots(mut self, slots: impl IntoIterator<Item = (ColorSlot, Color)>) -> Self {
        for (slot, color) in slots {
            self.slots.insert(slot, color);
        }
        self
    }
}

impl Theme {
    /// Resolves `token` to its color.
    pub fn color(&self, token: impl ThemeToken) -> Color {
        token.resolve(self)
    }

    /// The mode this theme is drawn for.
    pub fn mode(&self) -> ThemeMode {
        self.mode
    }

    /// The color of `slot`, if this theme defines it.
    pub fn slot(&self, slot: ColorSlot) -> Option<Color> {
        self.slots.get(&slot).copied()
    }
}

/// Provides the theme state, replacing an outer one in place.
pub fn use_init_theme(theme_cb: impl FnOnce() -> Theme) -> State<Theme> {
    use_hook(|| {
        if let Some(mut existing) = try_consume_context::<State<Theme>>() {
            existing.set(theme_cb());
            existing
        } else {
            let state = State::create(theme_cb());
            provide_context(state);
            state
        }
    })
}

/// Provides a new theme state without replacing an outer one.
pub fn use_provide_theme(theme_cb: impl FnOnce() -> Theme) -> State<Theme> {
    use_hook(|| {
        let state = State::create(theme_cb());
        provide_context(state);
        state
    })
}

/// The nearest provided theme state.
pub fn use_theme() -> State<Theme> {
    use_consume::<State<Theme>>()
}
