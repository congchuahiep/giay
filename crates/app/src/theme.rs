use freya::components::{
    ColorRole, Theme, dark_theme as freya_dark_theme, light_theme as freya_light_theme,
};
use freya::prelude::*;

pub const LIGHT_COLORS: &[(ColorRole, Color)] = &[
    // Brand & Accent
    (ColorRole::Primary, Color::from_rgb(35, 131, 226)), // #2383E2 xanh Notion
    (ColorRole::Secondary, Color::from_rgb(211, 229, 239)), // #D3E5EF nền xanh nhạt
    (ColorRole::Tertiary, Color::from_rgb(0, 119, 212)), // #0077D4 hover primary
    // Status
    (ColorRole::Success, Color::from_rgb(68, 131, 97)), // #448361
    (ColorRole::Warning, Color::from_rgb(203, 145, 47)), // #CB912F
    (ColorRole::Error, Color::from_rgb(224, 62, 62)),   // #E03E3E
    (ColorRole::Info, Color::from_rgb(51, 126, 169)),   // #337EA9
    // Surfaces
    (ColorRole::Background, Color::from_argb(128, 255, 255, 255)), // #FFFFFF
    (ColorRole::SurfacePrimary, Color::from_rgb(233, 233, 231)),   // #E9E9E7
    (ColorRole::SurfaceSecondary, Color::from_rgb(239, 239, 238)), // hover
    (ColorRole::SurfaceTertiary, Color::from_rgb(247, 247, 245)),  // #F7F7F5 sidebar
    (ColorRole::SurfaceInverse, Color::from_rgb(155, 154, 151)),
    (ColorRole::SurfaceInverseSecondary, Color::from_rgb(135, 133, 127)),
    (ColorRole::SurfaceInverseTertiary, Color::from_rgb(120, 119, 116)),
    // Borders
    (ColorRole::Border, Color::from_argb(15, 0, 0, 0)),
    (ColorRole::BorderFocus, Color::from_af32rgb(0.57, 35, 131, 226)),
    (ColorRole::BorderDisabled, Color::from_rgb(237, 237, 236)),
    // Text
    (ColorRole::TextPrimary, Color::from_rgb(55, 53, 47)), // #37352F
    (ColorRole::TextSecondary, Color::from_rgb(120, 119, 116)), // #787774
    (ColorRole::TextPlaceholder, Color::from_rgb(172, 171, 169)),
    (ColorRole::TextInverse, Color::WHITE),
    (ColorRole::TextHighlight, Color::from_rgb(51, 126, 169)), // link
    // States
    (ColorRole::Focus, Color::from_rgb(231, 243, 248)), // #E7F3F8
    (ColorRole::Active, Color::from_rgb(224, 223, 221)),
    (ColorRole::Disabled, Color::from_rgb(241, 241, 239)),
    // Utility
    (ColorRole::Overlay, Color::from_af32rgb(0.6, 15, 15, 15)),
    (ColorRole::Shadow, Color::from_af32rgb(0.1, 15, 15, 15)),
];

pub const DARK_COLORS: &[(ColorRole, Color)] = &[
    // Brand & Accent
    (ColorRole::Primary, Color::from_rgb(35, 131, 226)), // #2383E2
    (ColorRole::Secondary, Color::from_rgb(40, 69, 108)), // #28456C
    (ColorRole::Tertiary, Color::from_rgb(59, 146, 232)), // hover sáng hơn
    // Status
    (ColorRole::Success, Color::from_rgb(77, 171, 154)), // #4DAB9A
    (ColorRole::Warning, Color::from_rgb(202, 152, 73)), // #CA9849
    (ColorRole::Error, Color::from_rgb(223, 84, 82)),    // #DF5452
    (ColorRole::Info, Color::from_rgb(82, 156, 202)),    // #529CCA
    // Surfaces
    (ColorRole::Background, Color::from_rgb(25, 25, 25)), // #191919
    (ColorRole::SurfacePrimary, Color::from_rgb(55, 55, 55)), // #373737
    (ColorRole::SurfaceSecondary, Color::from_rgb(44, 44, 44)), // hover
    (ColorRole::SurfaceTertiary, Color::from_rgb(32, 32, 32)), // #202020 sidebar
    (ColorRole::SurfaceInverse, Color::from_rgb(90, 90, 90)),
    (ColorRole::SurfaceInverseSecondary, Color::from_rgb(110, 110, 110)),
    (ColorRole::SurfaceInverseTertiary, Color::from_rgb(130, 130, 130)),
    // Borders
    (ColorRole::Border, Color::from_rgb(47, 47, 47)), // #2F2F2F
    (ColorRole::BorderFocus, Color::from_af32rgb(0.57, 35, 131, 226)),
    (ColorRole::BorderDisabled, Color::from_rgb(40, 40, 40)),
    // Text
    (ColorRole::TextPrimary, Color::from_rgb(212, 212, 212)), // ~rgba(255,255,255,.81)
    (ColorRole::TextSecondary, Color::from_rgb(155, 155, 155)), // #9B9B9B
    (ColorRole::TextPlaceholder, Color::from_rgb(115, 115, 115)),
    (ColorRole::TextInverse, Color::WHITE),
    (ColorRole::TextHighlight, Color::from_rgb(82, 156, 202)), // #529CCA
    // States
    (ColorRole::Focus, Color::from_rgb(36, 52, 72)),
    (ColorRole::Active, Color::from_rgb(60, 60, 60)),
    (ColorRole::Disabled, Color::from_rgb(37, 37, 37)),
    // Utility
    (ColorRole::Overlay, Color::from_af32rgb(0.6, 15, 15, 15)),
    (ColorRole::Shadow, Color::from_af32rgb(0.5, 0, 0, 0)),
];

fn apply_palette(mut theme: Theme, name: &'static str, palette: &[(ColorRole, Color)]) -> Theme {
    theme.name = name;
    for &(role, color) in palette {
        theme.set_var(role.key(), color);
    }
    theme
}

fn light_theme() -> Theme {
    apply_palette(freya_light_theme(), "light", LIGHT_COLORS)
}

fn dark_theme() -> Theme {
    apply_palette(freya_dark_theme(), "dark", DARK_COLORS)
}

pub fn theme_for(pref: PreferredTheme) -> Theme {
    match pref {
        PreferredTheme::Light => light_theme(),
        PreferredTheme::Dark => dark_theme(),
    }
}
