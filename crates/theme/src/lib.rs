//! The editor theme: every color the window and its blocks are drawn with.

use block_code::CodeColor;
use freya::components::{
    ColorRole, Theme, dark_theme as freya_dark_theme, light_theme as freya_light_theme,
};
use freya::prelude::*;

pub const LIGHT_COLORS: &[(ColorRole, Color)] = &[
    // Brand & Accent
    (ColorRole::Primary, Color::from_rgb(35, 131, 226)), // #2383E2
    (ColorRole::Secondary, Color::from_rgb(232, 242, 250)), // #E8F2FA
    (ColorRole::Tertiary, Color::from_rgb(0, 117, 222)), // #0075DE
    // Status
    (ColorRole::Success, Color::from_rgb(15, 123, 108)), // #0F7B6C
    (ColorRole::Warning, Color::from_rgb(223, 171, 1)),  // #DFAB01
    (ColorRole::Error, Color::from_rgb(224, 62, 62)),    // #E03E3E
    (ColorRole::Info, Color::from_rgb(51, 126, 169)),    // #337EA9
    // Surfaces
    (ColorRole::Background, Color::from_argb(128, 255, 255, 255)), // #FFFFFF
    (ColorRole::SurfacePrimary, Color::from_rgb(233, 233, 231)),   // #E9E9E7
    (ColorRole::SurfaceSecondary, Color::from_rgb(239, 239, 238)), // hover
    (ColorRole::SurfaceTertiary, Color::from_rgb(247, 247, 245)),  // #F7F7F5 sidebar
    (ColorRole::SurfaceInverse, Color::from_rgb(155, 154, 151)),
    (ColorRole::SurfaceInverseSecondary, Color::from_rgb(135, 133, 127)),
    (ColorRole::SurfaceInverseTertiary, Color::from_rgb(120, 119, 116)),
    // Borders
    (ColorRole::Border, Color::from_argb(28, 55, 53, 47)), // rgba(55,53,47,0.11)
    (ColorRole::BorderFocus, Color::from_rgb(35, 131, 226)), // #2383E2
    (ColorRole::BorderDisabled, Color::from_rgb(223, 220, 217)), // #DFDCD9
    // Text
    (ColorRole::TextPrimary, Color::from_rgb(55, 53, 47)), // #37352F
    (ColorRole::TextSecondary, Color::from_rgb(120, 119, 116)), // #787774
    (ColorRole::TextPlaceholder, Color::from_rgb(155, 154, 151)), // #9B9A97
    (ColorRole::TextInverse, Color::WHITE),
    (ColorRole::TextHighlight, Color::from_argb(71, 35, 131, 226)), // rgba(35,131,226,0.28)
    // States
    (ColorRole::Focus, Color::from_rgb(232, 242, 250)), // #E8F2FA
    (ColorRole::Active, Color::from_rgb(239, 238, 236)), // #EFEEEC
    (ColorRole::Disabled, Color::from_rgb(227, 226, 224)), // #E3E2E0
    // Utility
    (ColorRole::Overlay, Color::from_af32rgb(0.6, 15, 15, 15)),
    (ColorRole::Shadow, Color::from_af32rgb(0.1, 15, 15, 15)),
];

pub const DARK_COLORS: &[(ColorRole, Color)] = &[
    // Brand & Accent
    (ColorRole::Primary, Color::from_rgb(82, 156, 202)), // #529CCA
    (ColorRole::Secondary, Color::from_rgb(35, 56, 80)), // #233850
    (ColorRole::Tertiary, Color::from_rgb(109, 168, 214)), // #6DA8D6
    // Status
    (ColorRole::Success, Color::from_rgb(77, 171, 154)), // #4DAB9A
    (ColorRole::Warning, Color::from_rgb(255, 220, 73)), // #FFDC49
    (ColorRole::Error, Color::from_rgb(255, 115, 105)),  // #FF7369
    (ColorRole::Info, Color::from_rgb(82, 156, 202)),    // #529CCA
    // Surfaces
    (ColorRole::Background, Color::from_argb(76, 58, 58, 58)), // #191919
    (ColorRole::SurfacePrimary, Color::from_rgb(55, 55, 55)),  // #373737
    (ColorRole::SurfaceSecondary, Color::from_rgb(44, 44, 44)), // hover
    (ColorRole::SurfaceTertiary, Color::from_rgb(32, 32, 32)), // #202020 sidebar
    (ColorRole::SurfaceInverse, Color::from_rgb(90, 90, 90)),
    (ColorRole::SurfaceInverseSecondary, Color::from_rgb(110, 110, 110)),
    (ColorRole::SurfaceInverseTertiary, Color::from_rgb(130, 130, 130)),
    // Borders
    (ColorRole::Border, Color::from_argb(24, 255, 255, 255)), // rgba(255,255,255,0.094)
    (ColorRole::BorderFocus, Color::from_rgb(82, 156, 202)),  // #529CCA
    (ColorRole::BorderDisabled, Color::from_rgb(58, 58, 56)), // #3A3A38
    // Text
    (ColorRole::TextPrimary, Color::from_rgb(230, 230, 229)), // #E6E6E5
    (ColorRole::TextSecondary, Color::from_rgb(155, 155, 155)), // #9B9B9B
    (ColorRole::TextPlaceholder, Color::from_rgb(111, 111, 111)), // #6F6F6F
    (ColorRole::TextInverse, Color::WHITE),
    (ColorRole::TextHighlight, Color::from_argb(89, 82, 156, 202)), // rgba(82,156,202,0.35)
    // States
    (ColorRole::Focus, Color::from_rgb(35, 56, 80)), // #233850
    (ColorRole::Active, Color::from_rgb(47, 47, 47)), // #2F2F2F
    (ColorRole::Disabled, Color::from_rgb(55, 55, 55)), // #373737
    // Utility
    (ColorRole::Overlay, Color::from_af32rgb(0.6, 15, 15, 15)),
    (ColorRole::Shadow, Color::from_af32rgb(0.4, 0, 0, 0)),
];

/// The code block colors for a light surface.
pub const LIGHT_CODE: &[(CodeColor, Color)] = &[
    (CodeColor::Background, Color::from_rgb(255, 255, 255)),
    (CodeColor::Keyword, Color::from_rgb(0x00, 0x77, 0xAA)), // #0077AA
    (CodeColor::String, Color::from_rgb(0x66, 0x99, 0x00)),  // #669900
    (CodeColor::Comment, Color::from_rgb(0x70, 0x80, 0x90)), // #708090
    (CodeColor::Number, Color::from_rgb(0x99, 0x00, 0x55)),  // #990055
    (CodeColor::Function, Color::from_rgb(0xDD, 0x4A, 0x68)), // #DD4A68
    (CodeColor::Type, Color::from_rgb(0x26, 0x7F, 0x99)),    // #267F99
];

/// The code block colors for a dark surface.
pub const DARK_CODE: &[(CodeColor, Color)] = &[
    (CodeColor::Background, Color::from_rgb(22, 27, 34)),
    (CodeColor::Keyword, Color::from_rgb(0xCC, 0x99, 0xCD)), // #CC99CD
    (CodeColor::String, Color::from_rgb(0x7E, 0xC6, 0x99)),  // #7EC699
    (CodeColor::Comment, Color::from_rgb(0x99, 0x99, 0x99)), // #999999
    (CodeColor::Number, Color::from_rgb(0xF8, 0xC5, 0x55)),  // #F8C555
    (CodeColor::Function, Color::from_rgb(0xF0, 0x8D, 0x49)), // #F08D49
    (CodeColor::Type, Color::from_rgb(0x67, 0xCD, 0xCC)),    // #67CDCC
];

/// The theme `preference` asks for.
pub fn theme_for(preference: PreferredTheme) -> Theme {
    match preference {
        PreferredTheme::Light => {
            apply_code(apply_palette(freya_light_theme(), "light", LIGHT_COLORS), LIGHT_CODE)
        }
        PreferredTheme::Dark => {
            apply_code(apply_palette(freya_dark_theme(), "dark", DARK_COLORS), DARK_CODE)
        }
    }
}

/// Provide the theme the window asks for, and follow the platform preference.
pub fn use_window_theme() -> State<Theme> {
    let preferred = Platform::get().current_window().preferred_theme;
    let mut theme = use_init_theme(|| theme_for(*preferred.peek()));

    use_side_effect(move || {
        let next = theme_for(*preferred.read());
        if theme.peek().name != next.name {
            *theme.write() = next;
        }
    });

    theme
}

fn apply_code(mut theme: Theme, palette: &[(CodeColor, Color)]) -> Theme {
    for &(role, color) in palette {
        theme.set_var(role.key(), color);
    }
    theme
}

fn apply_palette(mut theme: Theme, name: &'static str, palette: &[(ColorRole, Color)]) -> Theme {
    theme.name = name;
    for &(role, color) in palette {
        theme.set_var(role.key(), color);
    }
    theme
}
