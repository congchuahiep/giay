//! The application palettes and the window theme that uses them.

use block_code::CodeColor;
use freya::components::{
    Theme as FreyaTheme, dark_theme as freya_dark_theme, light_theme as freya_light_theme,
    use_init_theme as use_init_freya_theme,
};
use freya::prelude::*;
use theme::{ColorSlot, Theme, ThemeColor, ThemeMode, use_init_theme};

/// The standard colors of the light theme.
pub const LIGHT: &[(ThemeColor, Color)] = &[
    (ThemeColor::Bg, Color::from_rgb(255, 255, 255)),
    (ThemeColor::BgSurface, Color::from_argb(128, 255, 255, 255)),
    (ThemeColor::BgPopup, Color::from_rgb(255, 255, 255)),
    (ThemeColor::BgHover, Color::from_rgb(239, 239, 238)),
    (ThemeColor::BgSelected, Color::from_rgb(232, 242, 250)),
    (ThemeColor::BgHighlight, Color::from_argb(71, 35, 131, 226)),
    (ThemeColor::BgAccent, Color::from_rgb(35, 131, 226)),
    (ThemeColor::BgMuted, Color::from_rgb(227, 226, 224)),
    (ThemeColor::BgSuccess, Color::from_argb(31, 15, 123, 108)),
    (ThemeColor::BgWarning, Color::from_argb(31, 223, 171, 1)),
    (ThemeColor::BgDanger, Color::from_argb(31, 224, 62, 62)),
    (ThemeColor::BgInfo, Color::from_argb(31, 51, 126, 169)),
    (ThemeColor::Text, Color::from_rgb(55, 53, 47)),
    (ThemeColor::TextSecondary, Color::from_rgb(120, 119, 116)),
    (ThemeColor::TextMuted, Color::from_rgb(168, 167, 163)),
    (ThemeColor::TextPlaceholder, Color::from_rgb(155, 154, 151)),
    (ThemeColor::TextInverse, Color::WHITE),
    (ThemeColor::TextAccent, Color::from_rgb(0, 117, 222)),
    (ThemeColor::TextSuccess, Color::from_rgb(15, 123, 108)),
    (ThemeColor::TextWarning, Color::from_rgb(223, 171, 1)),
    (ThemeColor::TextDanger, Color::from_rgb(224, 62, 62)),
    (ThemeColor::TextInfo, Color::from_rgb(51, 126, 169)),
    (ThemeColor::Border, Color::from_argb(28, 55, 53, 47)),
    (ThemeColor::BorderStrong, Color::from_argb(46, 55, 53, 47)),
    (ThemeColor::BorderMuted, Color::from_rgb(223, 220, 217)),
    (ThemeColor::Accent, Color::from_rgb(35, 131, 226)),
    (ThemeColor::Focus, Color::from_rgb(35, 131, 226)),
    (ThemeColor::Disabled, Color::from_rgb(227, 226, 224)),
    (ThemeColor::Overlay, Color::from_af32rgb(0.6, 15, 15, 15)),
    (ThemeColor::Shadow, Color::from_af32rgb(0.1, 15, 15, 15)),
];

/// The standard colors of the dark theme.
pub const DARK: &[(ThemeColor, Color)] = &[
    (ThemeColor::Bg, Color::from_rgb(25, 25, 25)),
    (ThemeColor::BgSurface, Color::from_argb(76, 58, 58, 58)),
    (ThemeColor::BgPopup, Color::from_rgb(44, 44, 44)),
    (ThemeColor::BgHover, Color::from_rgb(55, 55, 55)),
    (ThemeColor::BgSelected, Color::from_rgb(35, 56, 80)),
    (ThemeColor::BgHighlight, Color::from_argb(89, 82, 156, 202)),
    (ThemeColor::BgAccent, Color::from_rgb(82, 156, 202)),
    (ThemeColor::BgMuted, Color::from_rgb(47, 47, 47)),
    (ThemeColor::BgSuccess, Color::from_argb(45, 77, 171, 154)),
    (ThemeColor::BgWarning, Color::from_argb(45, 255, 220, 73)),
    (ThemeColor::BgDanger, Color::from_argb(45, 255, 115, 105)),
    (ThemeColor::BgInfo, Color::from_argb(45, 82, 156, 202)),
    (ThemeColor::Text, Color::from_rgb(230, 230, 229)),
    (ThemeColor::TextSecondary, Color::from_rgb(155, 155, 155)),
    (ThemeColor::TextMuted, Color::from_rgb(122, 122, 122)),
    (ThemeColor::TextPlaceholder, Color::from_rgb(111, 111, 111)),
    (ThemeColor::TextInverse, Color::WHITE),
    (ThemeColor::TextAccent, Color::from_rgb(109, 168, 214)),
    (ThemeColor::TextSuccess, Color::from_rgb(77, 171, 154)),
    (ThemeColor::TextWarning, Color::from_rgb(255, 220, 73)),
    (ThemeColor::TextDanger, Color::from_rgb(255, 115, 105)),
    (ThemeColor::TextInfo, Color::from_rgb(82, 156, 202)),
    (ThemeColor::Border, Color::from_argb(24, 255, 255, 255)),
    (ThemeColor::BorderStrong, Color::from_argb(45, 255, 255, 255)),
    (ThemeColor::BorderMuted, Color::from_rgb(58, 58, 56)),
    (ThemeColor::Accent, Color::from_rgb(82, 156, 202)),
    (ThemeColor::Focus, Color::from_rgb(82, 156, 202)),
    (ThemeColor::Disabled, Color::from_rgb(55, 55, 55)),
    (ThemeColor::Overlay, Color::from_af32rgb(0.6, 15, 15, 15)),
    (ThemeColor::Shadow, Color::from_af32rgb(0.4, 0, 0, 0)),
];

/// The code block colors for a light surface.
pub const CODE_LIGHT: &[(CodeColor, Color)] = &[
    (CodeColor::Background, Color::from_rgb(255, 255, 255)),
    (CodeColor::Keyword, Color::from_rgb(0x00, 0x77, 0xAA)),
    (CodeColor::String, Color::from_rgb(0x66, 0x99, 0x00)),
    (CodeColor::Comment, Color::from_rgb(0x70, 0x80, 0x90)),
    (CodeColor::Number, Color::from_rgb(0x99, 0x00, 0x55)),
    (CodeColor::Function, Color::from_rgb(0xDD, 0x4A, 0x68)),
    (CodeColor::Type, Color::from_rgb(0x26, 0x7F, 0x99)),
];

/// The code block colors for a dark surface.
pub const CODE_DARK: &[(CodeColor, Color)] = &[
    (CodeColor::Background, Color::from_rgb(22, 27, 34)),
    (CodeColor::Keyword, Color::from_rgb(0xCC, 0x99, 0xCD)),
    (CodeColor::String, Color::from_rgb(0x7E, 0xC6, 0x99)),
    (CodeColor::Comment, Color::from_rgb(0x99, 0x99, 0x99)),
    (CodeColor::Number, Color::from_rgb(0xF8, 0xC5, 0x55)),
    (CodeColor::Function, Color::from_rgb(0xF0, 0x8D, 0x49)),
    (CodeColor::Type, Color::from_rgb(0x67, 0xCD, 0xCC)),
];

/// The theme `preference` asks for.
pub fn theme_for(preference: PreferredTheme) -> Theme {
    match preference {
        PreferredTheme::Light => {
            Theme::new(ThemeMode::Light, LIGHT).with_slots(code_slots(CODE_LIGHT))
        }
        PreferredTheme::Dark => Theme::new(ThemeMode::Dark, DARK).with_slots(code_slots(CODE_DARK)),
    }
}

/// Provides the window theme and follows the platform preference.
pub fn use_window_theme() -> State<Theme> {
    let preferred = Platform::get().current_window().preferred_theme;
    let mut theme = use_init_theme(|| theme_for(*preferred.peek()));
    let mut freya_theme = use_init_freya_theme(|| freya_theme_for(*preferred.peek()));

    use_side_effect(move || {
        let preference = *preferred.read();
        let next = theme_for(preference);
        if theme.peek().mode() != next.mode() {
            *theme.write() = next;
            *freya_theme.write() = freya_theme_for(preference);
        }
    });

    theme
}

fn code_slots(palette: &[(CodeColor, Color)]) -> impl Iterator<Item = (ColorSlot, Color)> + '_ {
    palette.iter().map(|&(role, color)| (role.slot(), color))
}

fn freya_theme_for(preference: PreferredTheme) -> FreyaTheme {
    match preference {
        PreferredTheme::Light => freya_light_theme(),
        PreferredTheme::Dark => freya_dark_theme(),
    }
}
