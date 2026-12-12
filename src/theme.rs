use eframe::egui::Color32;

/// Ogni colore dell'interfaccia viene da qui: nessun widget scrive un colore a mano.
#[derive(Clone, Copy)]
pub struct Theme {
    pub is_dark: bool,
    pub bg: Color32,
    pub surface_1: Color32,
    pub surface_2: Color32,
    pub surface_3: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub text_1: Color32,
    pub text_2: Color32,
    pub text_3: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub ok: Color32,
}

pub const DARK: Theme = Theme {
    is_dark: true,
    bg: Color32::from_rgb(0x0F, 0x10, 0x12),
    surface_1: Color32::from_rgb(0x16, 0x18, 0x1B),
    surface_2: Color32::from_rgb(0x1C, 0x1F, 0x23),
    surface_3: Color32::from_rgb(0x23, 0x27, 0x2C),
    line: Color32::from_rgba_premultiplied(0x12, 0x12, 0x12, 0x12),
    line_strong: Color32::from_rgba_premultiplied(0x1F, 0x1F, 0x1F, 0x1F),
    text_1: Color32::from_rgb(0xE9, 0xEA, 0xEC),
    text_2: Color32::from_rgb(0xAE, 0xB4, 0xBC),
    text_3: Color32::from_rgb(0x8A, 0x91, 0x99),
    accent: Color32::from_rgb(0xC6, 0xA9, 0x72),
    accent_dim: Color32::from_rgba_premultiplied(0x18, 0x14, 0x0B, 0x1F),
    on_accent: Color32::from_rgb(0x14, 0x12, 0x0C),
    danger: Color32::from_rgb(0xE0, 0x6A, 0x5F),
    ok: Color32::from_rgb(0x7F, 0xB0, 0x8A),
};

pub const LIGHT: Theme = Theme {
    is_dark: false,
    bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    surface_1: Color32::from_rgb(0xF7, 0xF3, 0xEC),
    surface_2: Color32::from_rgb(0xF6, 0xF2, 0xEA),
    surface_3: Color32::from_rgb(0xEF, 0xEA, 0xE2),
    line: Color32::from_rgba_premultiplied(0x03, 0x02, 0x01, 0x17),
    line_strong: Color32::from_rgba_premultiplied(0x07, 0x06, 0x03, 0x2B),
    text_1: Color32::from_rgb(0x17, 0x18, 0x1A),
    text_2: Color32::from_rgb(0x4C, 0x50, 0x54),
    text_3: Color32::from_rgb(0x6E, 0x72, 0x76),
    accent: Color32::from_rgb(0x23, 0x26, 0x2B),
    accent_dim: Color32::from_rgba_premultiplied(0x02, 0x03, 0x03, 0x12),
    on_accent: Color32::from_rgb(0xFB, 0xF9, 0xF5),
    danger: Color32::from_rgb(0xB2, 0x3B, 0x32),
    ok: Color32::from_rgb(0x2F, 0x7A, 0x52),
};

impl Theme {
    pub fn for_dark(dark: bool) -> Self {
        if dark {
            DARK
        } else {
            LIGHT
        }
    }

    pub fn accent_text(&self) -> Color32 {
        if self.is_dark {
            self.accent
        } else {
            Color32::from_rgb(0x3A, 0x3E, 0x44)
        }
    }
}
