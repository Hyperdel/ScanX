//! Display profiles for the ScanX desktop interface.
//!
//! Light and Dark use the ScanX brand palette taken from the logo:
//! navy `#171923`, blue `#4285F4` and cyan `#00D2FF`. The two E-Ink profiles
//! stay strictly grayscale so pages previewed on e-readers are not tinted.

use eframe::egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKey {
    Light,
    Dark,
    EinkPaper,
    EinkNight,
}

pub const THEME_ORDER: [ThemeKey; 4] = [
    ThemeKey::Light,
    ThemeKey::Dark,
    ThemeKey::EinkPaper,
    ThemeKey::EinkNight,
];

impl ThemeKey {
    pub fn label_key(self) -> &'static str {
        match self {
            ThemeKey::Light => "theme.light",
            ThemeKey::Dark => "theme.dark",
            ThemeKey::EinkPaper => "theme.eink_paper",
            ThemeKey::EinkNight => "theme.eink_night",
        }
    }

    /// Stable identifier stored in `config.json` (never the localized label).
    pub fn key(self) -> &'static str {
        match self {
            ThemeKey::Light => "light",
            ThemeKey::Dark => "dark",
            ThemeKey::EinkPaper => "eink_paper",
            ThemeKey::EinkNight => "eink_night",
        }
    }

    /// Parse a stored identifier; unknown values return `None`.
    pub fn from_key(key: &str) -> Option<ThemeKey> {
        let wanted = key.trim().to_ascii_lowercase();
        THEME_ORDER.into_iter().find(|theme| theme.key() == wanted)
    }

    pub fn is_dark(self) -> bool {
        matches!(self, ThemeKey::Dark | ThemeKey::EinkNight)
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color32,
    pub header: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_fg: Color32,
    pub field: Color32,
    pub viewer: Color32,
    pub viewer_fg: Color32,
    pub log_bg: Color32,
    pub log_fg: Color32,
    pub tab: Color32,
    pub disabled: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub info: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        (hex >> 16) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

/// Brand navy from the ScanX logo: background of the Dark theme, text of the Light theme.
pub const BRAND_NAVY: Color32 = rgb(0x171923);
/// Brand blue from the ScanX logo: primary accent of the Light and Dark themes.
pub const BRAND_BLUE: Color32 = rgb(0x4285F4);
/// Brand cyan from the ScanX logo: highlight (activity log) of the Dark theme.
pub const BRAND_CYAN: Color32 = rgb(0x00D2FF);

pub fn theme(key: ThemeKey) -> Theme {
    match key {
        ThemeKey::Light => Theme {
            bg: rgb(0xF2F5FB),
            header: rgb(0xFFFFFF),
            surface: rgb(0xFFFFFF),
            surface_alt: rgb(0xEEF3FC),
            border: rgb(0xD8E1F2),
            text: BRAND_NAVY,
            muted: rgb(0x5A6478),
            accent: BRAND_BLUE,
            accent_hover: rgb(0x2C6FE0),
            accent_fg: rgb(0xFFFFFF),
            field: rgb(0xFFFFFF),
            viewer: rgb(0xE6ECF7),
            viewer_fg: rgb(0x3E4A63),
            log_bg: rgb(0xF7F9FE),
            log_fg: rgb(0x1E2433),
            tab: rgb(0xEAF1FC),
            disabled: rgb(0x9AA4B8),
            success: rgb(0x177D3F),
            warning: rgb(0xA85B00),
            error: rgb(0xC5221F),
            // Cyan darkened just enough to stay readable as log text on white.
            info: rgb(0x0079A8),
        },
        ThemeKey::Dark => Theme {
            bg: BRAND_NAVY,
            header: rgb(0x1D2130),
            surface: rgb(0x1F2333),
            surface_alt: rgb(0x282D40),
            border: rgb(0x343B52),
            text: rgb(0xE9EDF6),
            muted: rgb(0x97A1B8),
            accent: BRAND_BLUE,
            accent_hover: rgb(0x679CF8),
            accent_fg: rgb(0xFFFFFF),
            field: rgb(0x131622),
            viewer: rgb(0x0E1018),
            viewer_fg: rgb(0x8C97AE),
            log_bg: rgb(0x121520),
            log_fg: rgb(0xC9D3E6),
            tab: rgb(0x282D40),
            disabled: rgb(0x586178),
            success: rgb(0x4ADE80),
            warning: rgb(0xFBBF24),
            error: rgb(0xF87171),
            info: BRAND_CYAN,
        },
        ThemeKey::EinkPaper => Theme {
            bg: rgb(0xEDEAE2),
            header: rgb(0xF7F5EF),
            surface: rgb(0xF7F5EF),
            surface_alt: rgb(0xEEEAE0),
            border: rgb(0x2B2A27),
            text: rgb(0x111111),
            muted: rgb(0x4B4A45),
            accent: rgb(0x111111),
            accent_hover: rgb(0x3A3935),
            accent_fg: rgb(0xFFFFFF),
            field: rgb(0xFFFFFF),
            viewer: rgb(0xD8D4CA),
            viewer_fg: rgb(0x3F3E39),
            log_bg: rgb(0xFFFFFF),
            log_fg: rgb(0x111111),
            tab: rgb(0xE4E0D6),
            disabled: rgb(0x8A877F),
            success: rgb(0x1F5D2E),
            warning: rgb(0x7A4B00),
            error: rgb(0x8F1D1D),
            info: rgb(0x222222),
        },
        ThemeKey::EinkNight => Theme {
            bg: rgb(0x0D0D0D),
            header: rgb(0x161616),
            surface: rgb(0x141414),
            surface_alt: rgb(0x1C1C1C),
            border: rgb(0xD9D9D9),
            text: rgb(0xF2F2F2),
            muted: rgb(0xB8B8B8),
            accent: rgb(0xF2F2F2),
            accent_hover: rgb(0xD0D0D0),
            accent_fg: rgb(0x0D0D0D),
            field: rgb(0x0F0F0F),
            viewer: rgb(0x050505),
            viewer_fg: rgb(0xC8C8C8),
            log_bg: rgb(0x0A0A0A),
            log_fg: rgb(0xE8E8E8),
            tab: rgb(0x1C1C1C),
            disabled: rgb(0x777777),
            success: rgb(0xE8E8E8),
            warning: rgb(0xF0F0F0),
            error: rgb(0xFFFFFF),
            info: rgb(0xD8D8D8),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_palette_is_used() {
        let light = theme(ThemeKey::Light);
        let dark = theme(ThemeKey::Dark);
        assert_eq!(
            (BRAND_NAVY.r(), BRAND_NAVY.g(), BRAND_NAVY.b()),
            (0x17, 0x19, 0x23)
        );
        assert_eq!(
            (BRAND_BLUE.r(), BRAND_BLUE.g(), BRAND_BLUE.b()),
            (0x42, 0x85, 0xF4)
        );
        assert_eq!(
            (BRAND_CYAN.r(), BRAND_CYAN.g(), BRAND_CYAN.b()),
            (0x00, 0xD2, 0xFF)
        );
        assert_eq!(light.accent, BRAND_BLUE);
        assert_eq!(dark.accent, BRAND_BLUE);
        assert_eq!(light.text, BRAND_NAVY);
        assert_eq!(dark.bg, BRAND_NAVY);
        assert_eq!(dark.info, BRAND_CYAN);
        // E-Ink profiles stay grayscale (no blue/cyan tint).
        for key in [ThemeKey::EinkPaper, ThemeKey::EinkNight] {
            let t = theme(key);
            assert_eq!(t.accent.r(), t.accent.b());
            assert_eq!(t.info.r(), t.info.b());
        }
    }
}
