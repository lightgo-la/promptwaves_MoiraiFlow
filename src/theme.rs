use eframe::egui::{self, Color32, Rounding, Shadow, Stroke, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeCategory {
    PureBlack,
    Dark,
    Light,
}

impl ThemeCategory {
    pub fn tag(&self) -> &'static str {
        match self {
            Self::PureBlack => "BLACK",
            Self::Dark => "DARK",
            Self::Light => "LIGHT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridStyle {
    Dots,
    Lines,
    Crosshairs,
}

#[derive(Debug, Clone, Copy)]
pub struct CanvasTheme {
    pub name: &'static str,
    pub category: ThemeCategory,
    pub grid_style: GridStyle,

    // Core surfaces
    pub canvas_bg: Color32,
    pub canvas_vignette: Color32,
    pub panel_bg: Color32,
    pub header_bg: Color32,
    pub ticker_strip_bg: Color32,
    pub card_bg: Color32,
    pub card_bg_hover: Color32,
    pub card_bg_selected: Color32,
    pub card_border: Color32,
    pub card_shadow: Color32,

    // Grid & HUD
    pub grid_minor: Color32,
    pub grid_major: Color32,
    pub hud_bg: Color32,
    pub hud_border: Color32,
    pub pill_bg: Color32,

    // Typography
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    // Semantic accents
    pub brand_accent: Color32,
    pub cta_fill: Color32,
    pub cta_text: Color32,
    pub positive: Color32,
    pub negative: Color32,
    pub warning: Color32,
    pub info: Color32,
    pub purple: Color32,
    pub teal: Color32,
}

impl CanvasTheme {
    pub fn is_light(&self) -> bool {
        self.category == ThemeCategory::Light
    }
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let pr = ((r as u16 * a as u16 + 127) / 255) as u8;
    let pg = ((g as u16 * a as u16 + 127) / 255) as u8;
    let pb = ((b as u16 * a as u16 + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(pr, pg, pb, a)
}

pub const THEME_COUNT: usize = 20;

pub const THEMES: [CanvasTheme; THEME_COUNT] = [
    // ==================== PURE BLACK (01 - 03) ====================
    CanvasTheme {
        name: "01. Pure Black OLED",
        category: ThemeCategory::PureBlack,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(4, 5, 7),
        canvas_vignette: Color32::from_rgba_premultiplied(0, 22, 18, 28),
        panel_bg: Color32::from_rgb(9, 10, 14),
        header_bg: Color32::from_rgb(7, 8, 11),
        ticker_strip_bg: Color32::from_rgb(12, 14, 19),
        card_bg: Color32::from_rgb(13, 15, 20),
        card_bg_hover: Color32::from_rgb(19, 22, 30),
        card_bg_selected: Color32::from_rgb(23, 28, 38),
        card_border: Color32::from_rgb(42, 48, 62),
        card_shadow: Color32::from_rgba_premultiplied(0, 0, 0, 190),
        grid_minor: Color32::from_rgb(26, 30, 38),
        grid_major: Color32::from_rgb(40, 46, 58),
        hud_bg: rgba(12, 14, 19, 232),
        hud_border: Color32::from_rgb(48, 55, 72),
        pill_bg: rgba(10, 12, 16, 238),
        text_primary: Color32::from_rgb(245, 248, 252),
        text_secondary: Color32::from_rgb(195, 204, 218),
        text_muted: Color32::from_rgb(128, 138, 156),
        brand_accent: Color32::from_rgb(56, 232, 176),
        cta_fill: Color32::from_rgb(22, 148, 96),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(52, 228, 142),
        negative: Color32::from_rgb(255, 96, 108),
        warning: Color32::from_rgb(255, 196, 72),
        info: Color32::from_rgb(96, 184, 255),
        purple: Color32::from_rgb(194, 136, 255),
        teal: Color32::from_rgb(64, 224, 208),
    },
    CanvasTheme {
        name: "02. Obsidian Carbon",
        category: ThemeCategory::PureBlack,
        grid_style: GridStyle::Lines,
        canvas_bg: Color32::from_rgb(10, 11, 14),
        canvas_vignette: Color32::from_rgba_premultiplied(12, 16, 28, 30),
        panel_bg: Color32::from_rgb(15, 17, 22),
        header_bg: Color32::from_rgb(13, 14, 18),
        ticker_strip_bg: Color32::from_rgb(19, 21, 27),
        card_bg: Color32::from_rgb(18, 20, 26),
        card_bg_hover: Color32::from_rgb(24, 27, 35),
        card_bg_selected: Color32::from_rgb(29, 33, 44),
        card_border: Color32::from_rgb(52, 57, 70),
        card_shadow: Color32::from_rgba_premultiplied(0, 0, 0, 180),
        grid_minor: Color32::from_rgb(20, 22, 28),
        grid_major: Color32::from_rgb(32, 36, 46),
        hud_bg: rgba(16, 18, 24, 232),
        hud_border: Color32::from_rgb(56, 62, 76),
        pill_bg: rgba(14, 16, 21, 236),
        text_primary: Color32::from_rgb(240, 243, 248),
        text_secondary: Color32::from_rgb(188, 195, 208),
        text_muted: Color32::from_rgb(124, 132, 148),
        brand_accent: Color32::from_rgb(130, 180, 255),
        cta_fill: Color32::from_rgb(38, 118, 218),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(72, 218, 140),
        negative: Color32::from_rgb(248, 102, 108),
        warning: Color32::from_rgb(246, 188, 78),
        info: Color32::from_rgb(112, 182, 255),
        purple: Color32::from_rgb(186, 140, 255),
        teal: Color32::from_rgb(76, 214, 196),
    },
    CanvasTheme {
        name: "03. Bloomberg Terminal",
        category: ThemeCategory::PureBlack,
        grid_style: GridStyle::Crosshairs,
        canvas_bg: Color32::from_rgb(6, 7, 9),
        canvas_vignette: Color32::from_rgba_premultiplied(28, 18, 0, 24),
        panel_bg: Color32::from_rgb(12, 13, 16),
        header_bg: Color32::from_rgb(10, 10, 12),
        ticker_strip_bg: Color32::from_rgb(18, 16, 12),
        card_bg: Color32::from_rgb(16, 17, 20),
        card_bg_hover: Color32::from_rgb(24, 24, 28),
        card_bg_selected: Color32::from_rgb(32, 28, 20),
        card_border: Color32::from_rgb(74, 62, 38),
        card_shadow: Color32::from_rgba_premultiplied(0, 0, 0, 195),
        grid_minor: Color32::from_rgb(28, 26, 20),
        grid_major: Color32::from_rgb(52, 44, 28),
        hud_bg: rgba(15, 15, 18, 235),
        hud_border: Color32::from_rgb(88, 70, 34),
        pill_bg: rgba(14, 13, 10, 238),
        text_primary: Color32::from_rgb(255, 226, 172),
        text_secondary: Color32::from_rgb(224, 196, 146),
        text_muted: Color32::from_rgb(154, 134, 98),
        brand_accent: Color32::from_rgb(255, 176, 0),
        cta_fill: Color32::from_rgb(198, 124, 0),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(0, 230, 118),
        negative: Color32::from_rgb(255, 82, 82),
        warning: Color32::from_rgb(255, 184, 28),
        info: Color32::from_rgb(78, 196, 255),
        purple: Color32::from_rgb(214, 146, 255),
        teal: Color32::from_rgb(38, 222, 192),
    },
    // ==================== DESIGNER DARK (04 - 12) ====================
    CanvasTheme {
        name: "04. Midnight Quant",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(16, 19, 27),
        canvas_vignette: Color32::from_rgba_premultiplied(12, 26, 44, 32),
        panel_bg: Color32::from_rgb(22, 26, 36),
        header_bg: Color32::from_rgb(19, 23, 32),
        ticker_strip_bg: Color32::from_rgb(25, 30, 42),
        card_bg: Color32::from_rgb(26, 31, 43),
        card_bg_hover: Color32::from_rgb(32, 38, 52),
        card_bg_selected: Color32::from_rgb(38, 46, 64),
        card_border: Color32::from_rgb(58, 68, 88),
        card_shadow: Color32::from_rgba_premultiplied(0, 0, 0, 150),
        grid_minor: Color32::from_rgb(36, 42, 56),
        grid_major: Color32::from_rgb(52, 60, 78),
        hud_bg: rgba(22, 26, 36, 228),
        hud_border: Color32::from_rgb(62, 72, 94),
        pill_bg: rgba(19, 23, 32, 234),
        text_primary: Color32::from_rgb(238, 243, 252),
        text_secondary: Color32::from_rgb(192, 202, 220),
        text_muted: Color32::from_rgb(132, 144, 166),
        brand_accent: Color32::from_rgb(88, 214, 178),
        cta_fill: Color32::from_rgb(34, 136, 86),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(92, 218, 138),
        negative: Color32::from_rgb(244, 106, 108),
        warning: Color32::from_rgb(246, 194, 84),
        info: Color32::from_rgb(108, 184, 255),
        purple: Color32::from_rgb(190, 138, 255),
        teal: Color32::from_rgb(84, 216, 198),
    },
    CanvasTheme {
        name: "05. Mumbai Dalal Night",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Crosshairs,
        canvas_bg: Color32::from_rgb(15, 20, 34),
        canvas_vignette: Color32::from_rgba_premultiplied(32, 20, 10, 28),
        panel_bg: Color32::from_rgb(20, 26, 44),
        header_bg: Color32::from_rgb(17, 23, 39),
        ticker_strip_bg: Color32::from_rgb(24, 32, 52),
        card_bg: Color32::from_rgb(25, 32, 52),
        card_bg_hover: Color32::from_rgb(32, 40, 64),
        card_bg_selected: Color32::from_rgb(40, 49, 76),
        card_border: Color32::from_rgb(70, 82, 114),
        card_shadow: Color32::from_rgba_premultiplied(2, 4, 12, 155),
        grid_minor: Color32::from_rgb(35, 44, 68),
        grid_major: Color32::from_rgb(54, 66, 98),
        hud_bg: rgba(20, 26, 44, 230),
        hud_border: Color32::from_rgb(76, 90, 124),
        pill_bg: rgba(18, 24, 40, 236),
        text_primary: Color32::from_rgb(246, 244, 238),
        text_secondary: Color32::from_rgb(206, 210, 226),
        text_muted: Color32::from_rgb(140, 150, 176),
        brand_accent: Color32::from_rgb(255, 164, 58),
        cta_fill: Color32::from_rgb(214, 114, 28),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(76, 222, 148),
        negative: Color32::from_rgb(250, 108, 108),
        warning: Color32::from_rgb(255, 188, 72),
        info: Color32::from_rgb(106, 190, 255),
        purple: Color32::from_rgb(198, 144, 255),
        teal: Color32::from_rgb(72, 220, 202),
    },
    CanvasTheme {
        name: "06. Tokyo Night",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(22, 22, 30),
        canvas_vignette: Color32::from_rgba_premultiplied(20, 16, 42, 30),
        panel_bg: Color32::from_rgb(26, 27, 38),
        header_bg: Color32::from_rgb(22, 22, 30),
        ticker_strip_bg: Color32::from_rgb(31, 35, 53),
        card_bg: Color32::from_rgb(31, 35, 53),
        card_bg_hover: Color32::from_rgb(38, 43, 64),
        card_bg_selected: Color32::from_rgb(45, 51, 76),
        card_border: Color32::from_rgb(65, 72, 104),
        card_shadow: Color32::from_rgba_premultiplied(4, 4, 10, 155),
        grid_minor: Color32::from_rgb(41, 46, 66),
        grid_major: Color32::from_rgb(59, 66, 97),
        hud_bg: rgba(26, 27, 38, 230),
        hud_border: Color32::from_rgb(65, 72, 104),
        pill_bg: rgba(24, 25, 36, 235),
        text_primary: Color32::from_rgb(192, 202, 245),
        text_secondary: Color32::from_rgb(169, 177, 214),
        text_muted: Color32::from_rgb(115, 122, 162),
        brand_accent: Color32::from_rgb(122, 162, 247),
        cta_fill: Color32::from_rgb(61, 89, 161),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(158, 206, 106),
        negative: Color32::from_rgb(247, 118, 142),
        warning: Color32::from_rgb(224, 175, 104),
        info: Color32::from_rgb(125, 207, 255),
        purple: Color32::from_rgb(187, 154, 247),
        teal: Color32::from_rgb(115, 218, 202),
    },
    CanvasTheme {
        name: "07. Nord Frost",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Lines,
        canvas_bg: Color32::from_rgb(36, 41, 51),
        canvas_vignette: Color32::from_rgba_premultiplied(16, 28, 38, 25),
        panel_bg: Color32::from_rgb(46, 52, 64),
        header_bg: Color32::from_rgb(41, 46, 57),
        ticker_strip_bg: Color32::from_rgb(53, 60, 74),
        card_bg: Color32::from_rgb(59, 66, 82),
        card_bg_hover: Color32::from_rgb(67, 76, 94),
        card_bg_selected: Color32::from_rgb(76, 86, 106),
        card_border: Color32::from_rgb(94, 107, 130),
        card_shadow: Color32::from_rgba_premultiplied(10, 12, 18, 130),
        grid_minor: Color32::from_rgb(49, 56, 69),
        grid_major: Color32::from_rgb(64, 73, 90),
        hud_bg: rgba(46, 52, 64, 232),
        hud_border: Color32::from_rgb(94, 107, 130),
        pill_bg: rgba(43, 49, 60, 236),
        text_primary: Color32::from_rgb(236, 239, 244),
        text_secondary: Color32::from_rgb(216, 222, 233),
        text_muted: Color32::from_rgb(156, 168, 188),
        brand_accent: Color32::from_rgb(136, 192, 208),
        cta_fill: Color32::from_rgb(94, 129, 172),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(163, 190, 140),
        negative: Color32::from_rgb(191, 97, 106),
        warning: Color32::from_rgb(235, 203, 139),
        info: Color32::from_rgb(129, 161, 193),
        purple: Color32::from_rgb(180, 142, 173),
        teal: Color32::from_rgb(143, 188, 187),
    },
    CanvasTheme {
        name: "08. Catppuccin Mocha",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(24, 24, 37),
        canvas_vignette: Color32::from_rgba_premultiplied(28, 18, 38, 26),
        panel_bg: Color32::from_rgb(30, 30, 46),
        header_bg: Color32::from_rgb(24, 24, 37),
        ticker_strip_bg: Color32::from_rgb(36, 39, 58),
        card_bg: Color32::from_rgb(40, 42, 58),
        card_bg_hover: Color32::from_rgb(49, 50, 68),
        card_bg_selected: Color32::from_rgb(58, 60, 82),
        card_border: Color32::from_rgb(88, 91, 112),
        card_shadow: Color32::from_rgba_premultiplied(6, 6, 12, 145),
        grid_minor: Color32::from_rgb(45, 47, 66),
        grid_major: Color32::from_rgb(69, 71, 90),
        hud_bg: rgba(30, 30, 46, 232),
        hud_border: Color32::from_rgb(88, 91, 112),
        pill_bg: rgba(28, 28, 42, 236),
        text_primary: Color32::from_rgb(205, 214, 244),
        text_secondary: Color32::from_rgb(186, 194, 222),
        text_muted: Color32::from_rgb(137, 143, 170),
        brand_accent: Color32::from_rgb(203, 166, 247),
        cta_fill: Color32::from_rgb(116, 102, 198),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(166, 227, 161),
        negative: Color32::from_rgb(243, 139, 168),
        warning: Color32::from_rgb(249, 226, 175),
        info: Color32::from_rgb(137, 180, 250),
        purple: Color32::from_rgb(203, 166, 247),
        teal: Color32::from_rgb(148, 226, 213),
    },
    CanvasTheme {
        name: "09. Gruvbox Espresso",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(29, 32, 33),
        canvas_vignette: Color32::from_rgba_premultiplied(30, 22, 10, 25),
        panel_bg: Color32::from_rgb(40, 40, 40),
        header_bg: Color32::from_rgb(34, 34, 34),
        ticker_strip_bg: Color32::from_rgb(48, 46, 44),
        card_bg: Color32::from_rgb(50, 48, 47),
        card_bg_hover: Color32::from_rgb(60, 56, 54),
        card_bg_selected: Color32::from_rgb(72, 66, 62),
        card_border: Color32::from_rgb(102, 92, 84),
        card_shadow: Color32::from_rgba_premultiplied(8, 6, 4, 150),
        grid_minor: Color32::from_rgb(50, 48, 47),
        grid_major: Color32::from_rgb(76, 70, 66),
        hud_bg: rgba(40, 40, 40, 232),
        hud_border: Color32::from_rgb(102, 92, 84),
        pill_bg: rgba(36, 35, 34, 236),
        text_primary: Color32::from_rgb(235, 219, 178),
        text_secondary: Color32::from_rgb(213, 196, 161),
        text_muted: Color32::from_rgb(168, 153, 132),
        brand_accent: Color32::from_rgb(250, 189, 47),
        cta_fill: Color32::from_rgb(152, 151, 26),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(184, 187, 38),
        negative: Color32::from_rgb(251, 73, 52),
        warning: Color32::from_rgb(250, 189, 47),
        info: Color32::from_rgb(131, 165, 152),
        purple: Color32::from_rgb(211, 134, 155),
        teal: Color32::from_rgb(142, 192, 124),
    },
    CanvasTheme {
        name: "10. Emerald Matrix",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Lines,
        canvas_bg: Color32::from_rgb(7, 17, 13),
        canvas_vignette: Color32::from_rgba_premultiplied(0, 38, 22, 32),
        panel_bg: Color32::from_rgb(11, 25, 19),
        header_bg: Color32::from_rgb(9, 21, 16),
        ticker_strip_bg: Color32::from_rgb(14, 32, 24),
        card_bg: Color32::from_rgb(15, 34, 26),
        card_bg_hover: Color32::from_rgb(20, 44, 34),
        card_bg_selected: Color32::from_rgb(26, 56, 43),
        card_border: Color32::from_rgb(44, 98, 74),
        card_shadow: Color32::from_rgba_premultiplied(0, 6, 4, 170),
        grid_minor: Color32::from_rgb(15, 35, 26),
        grid_major: Color32::from_rgb(26, 62, 46),
        hud_bg: rgba(11, 25, 19, 232),
        hud_border: Color32::from_rgb(46, 106, 78),
        pill_bg: rgba(10, 22, 17, 236),
        text_primary: Color32::from_rgb(224, 252, 238),
        text_secondary: Color32::from_rgb(174, 222, 198),
        text_muted: Color32::from_rgb(108, 160, 134),
        brand_accent: Color32::from_rgb(46, 242, 156),
        cta_fill: Color32::from_rgb(18, 142, 88),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(56, 245, 152),
        negative: Color32::from_rgb(252, 102, 108),
        warning: Color32::from_rgb(248, 206, 84),
        info: Color32::from_rgb(88, 212, 245),
        purple: Color32::from_rgb(184, 148, 255),
        teal: Color32::from_rgb(64, 238, 196),
    },
    CanvasTheme {
        name: "11. Cyberpunk Synth",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Lines,
        canvas_bg: Color32::from_rgb(14, 9, 26),
        canvas_vignette: Color32::from_rgba_premultiplied(44, 8, 52, 34),
        panel_bg: Color32::from_rgb(21, 14, 38),
        header_bg: Color32::from_rgb(17, 11, 32),
        ticker_strip_bg: Color32::from_rgb(27, 18, 48),
        card_bg: Color32::from_rgb(28, 19, 50),
        card_bg_hover: Color32::from_rgb(38, 25, 66),
        card_bg_selected: Color32::from_rgb(48, 32, 84),
        card_border: Color32::from_rgb(104, 62, 156),
        card_shadow: Color32::from_rgba_premultiplied(4, 0, 12, 170),
        grid_minor: Color32::from_rgb(32, 20, 56),
        grid_major: Color32::from_rgb(58, 34, 98),
        hud_bg: rgba(21, 14, 38, 232),
        hud_border: Color32::from_rgb(116, 68, 176),
        pill_bg: rgba(19, 12, 34, 236),
        text_primary: Color32::from_rgb(248, 240, 255),
        text_secondary: Color32::from_rgb(212, 192, 242),
        text_muted: Color32::from_rgb(150, 126, 188),
        brand_accent: Color32::from_rgb(0, 240, 255),
        cta_fill: Color32::from_rgb(198, 38, 156),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(36, 245, 172),
        negative: Color32::from_rgb(255, 76, 138),
        warning: Color32::from_rgb(255, 212, 64),
        info: Color32::from_rgb(0, 228, 255),
        purple: Color32::from_rgb(232, 122, 255),
        teal: Color32::from_rgb(48, 242, 216),
    },
    CanvasTheme {
        name: "12. Blueprint Architect",
        category: ThemeCategory::Dark,
        grid_style: GridStyle::Crosshairs,
        canvas_bg: Color32::from_rgb(12, 34, 58),
        canvas_vignette: Color32::from_rgba_premultiplied(6, 24, 48, 34),
        panel_bg: Color32::from_rgb(16, 43, 72),
        header_bg: Color32::from_rgb(13, 37, 63),
        ticker_strip_bg: Color32::from_rgb(20, 52, 86),
        card_bg: Color32::from_rgb(19, 50, 84),
        card_bg_hover: Color32::from_rgb(25, 62, 102),
        card_bg_selected: Color32::from_rgb(32, 74, 120),
        card_border: Color32::from_rgb(76, 138, 198),
        card_shadow: Color32::from_rgba_premultiplied(2, 10, 22, 150),
        grid_minor: Color32::from_rgb(24, 62, 102),
        grid_major: Color32::from_rgb(42, 96, 150),
        hud_bg: rgba(16, 43, 72, 232),
        hud_border: Color32::from_rgb(84, 148, 210),
        pill_bg: rgba(14, 39, 66, 236),
        text_primary: Color32::from_rgb(240, 248, 255),
        text_secondary: Color32::from_rgb(192, 220, 246),
        text_muted: Color32::from_rgb(128, 168, 206),
        brand_accent: Color32::from_rgb(104, 218, 255),
        cta_fill: Color32::from_rgb(24, 138, 208),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(92, 236, 164),
        negative: Color32::from_rgb(255, 116, 116),
        warning: Color32::from_rgb(255, 208, 92),
        info: Color32::from_rgb(122, 218, 255),
        purple: Color32::from_rgb(198, 164, 255),
        teal: Color32::from_rgb(96, 234, 216),
    },
    // ==================== STUDIO LIGHT (13 - 20) ====================
    CanvasTheme {
        name: "13. Pure Daylight",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(244, 247, 251),
        canvas_vignette: Color32::from_rgba_premultiplied(215, 226, 242, 22),
        panel_bg: Color32::from_rgb(252, 253, 255),
        header_bg: Color32::from_rgb(255, 255, 255),
        ticker_strip_bg: Color32::from_rgb(238, 243, 249),
        card_bg: Color32::from_rgb(255, 255, 255),
        card_bg_hover: Color32::from_rgb(249, 251, 255),
        card_bg_selected: Color32::from_rgb(240, 246, 255),
        card_border: Color32::from_rgb(206, 216, 230),
        card_shadow: rgba(15, 23, 42, 28),
        grid_minor: Color32::from_rgb(214, 222, 234),
        grid_major: Color32::from_rgb(188, 198, 214),
        hud_bg: rgba(255, 255, 255, 238),
        hud_border: Color32::from_rgb(202, 213, 228),
        pill_bg: rgba(255, 255, 255, 244),
        text_primary: Color32::from_rgb(15, 23, 42),
        text_secondary: Color32::from_rgb(51, 65, 85),
        text_muted: Color32::from_rgb(100, 116, 139),
        brand_accent: Color32::from_rgb(13, 148, 136),
        cta_fill: Color32::from_rgb(16, 138, 88),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(18, 142, 82),
        negative: Color32::from_rgb(214, 48, 62),
        warning: Color32::from_rgb(194, 116, 12),
        info: Color32::from_rgb(28, 108, 218),
        purple: Color32::from_rgb(126, 58, 222),
        teal: Color32::from_rgb(13, 148, 136),
    },
    CanvasTheme {
        name: "14. Crisp Porcelain",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Lines,
        canvas_bg: Color32::from_rgb(252, 253, 254),
        canvas_vignette: Color32::from_rgba_premultiplied(226, 232, 240, 18),
        panel_bg: Color32::from_rgb(248, 250, 252),
        header_bg: Color32::from_rgb(255, 255, 255),
        ticker_strip_bg: Color32::from_rgb(241, 245, 249),
        card_bg: Color32::from_rgb(255, 255, 255),
        card_bg_hover: Color32::from_rgb(248, 250, 252),
        card_bg_selected: Color32::from_rgb(239, 246, 255),
        card_border: Color32::from_rgb(198, 208, 222),
        card_shadow: rgba(15, 23, 42, 24),
        grid_minor: Color32::from_rgb(235, 240, 246),
        grid_major: Color32::from_rgb(214, 222, 232),
        hud_bg: rgba(255, 255, 255, 240),
        hud_border: Color32::from_rgb(198, 208, 222),
        pill_bg: rgba(255, 255, 255, 246),
        text_primary: Color32::from_rgb(17, 24, 39),
        text_secondary: Color32::from_rgb(55, 65, 81),
        text_muted: Color32::from_rgb(107, 114, 128),
        brand_accent: Color32::from_rgb(37, 99, 235),
        cta_fill: Color32::from_rgb(37, 99, 235),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(21, 128, 61),
        negative: Color32::from_rgb(190, 38, 52),
        warning: Color32::from_rgb(180, 105, 14),
        info: Color32::from_rgb(29, 78, 216),
        purple: Color32::from_rgb(109, 40, 217),
        teal: Color32::from_rgb(15, 118, 110),
    },
    CanvasTheme {
        name: "15. Financial Times Warm",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(255, 241, 229),
        canvas_vignette: Color32::from_rgba_premultiplied(238, 214, 194, 22),
        panel_bg: Color32::from_rgb(252, 244, 236),
        header_bg: Color32::from_rgb(255, 247, 240),
        ticker_strip_bg: Color32::from_rgb(244, 227, 212),
        card_bg: Color32::from_rgb(255, 250, 245),
        card_bg_hover: Color32::from_rgb(255, 246, 238),
        card_bg_selected: Color32::from_rgb(250, 235, 222),
        card_border: Color32::from_rgb(214, 190, 170),
        card_shadow: rgba(54, 34, 18, 26),
        grid_minor: Color32::from_rgb(228, 206, 188),
        grid_major: Color32::from_rgb(204, 178, 156),
        hud_bg: rgba(255, 249, 244, 238),
        hud_border: Color32::from_rgb(212, 186, 166),
        pill_bg: rgba(255, 250, 245, 245),
        text_primary: Color32::from_rgb(38, 28, 22),
        text_secondary: Color32::from_rgb(78, 62, 52),
        text_muted: Color32::from_rgb(128, 106, 92),
        brand_accent: Color32::from_rgb(153, 15, 61),
        cta_fill: Color32::from_rgb(153, 15, 61),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(13, 118, 72),
        negative: Color32::from_rgb(186, 32, 48),
        warning: Color32::from_rgb(176, 98, 12),
        info: Color32::from_rgb(15, 84, 153),
        purple: Color32::from_rgb(118, 46, 148),
        teal: Color32::from_rgb(13, 118, 128),
    },
    CanvasTheme {
        name: "16. Solarized Parchment",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Crosshairs,
        canvas_bg: Color32::from_rgb(253, 246, 227),
        canvas_vignette: Color32::from_rgba_premultiplied(238, 232, 213, 24),
        panel_bg: Color32::from_rgb(238, 232, 213),
        header_bg: Color32::from_rgb(246, 240, 222),
        ticker_strip_bg: Color32::from_rgb(232, 225, 204),
        card_bg: Color32::from_rgb(254, 250, 238),
        card_bg_hover: Color32::from_rgb(248, 242, 226),
        card_bg_selected: Color32::from_rgb(238, 232, 213),
        card_border: Color32::from_rgb(198, 190, 168),
        card_shadow: rgba(44, 52, 56, 24),
        grid_minor: Color32::from_rgb(224, 217, 196),
        grid_major: Color32::from_rgb(198, 190, 168),
        hud_bg: rgba(253, 248, 234, 238),
        hud_border: Color32::from_rgb(196, 188, 166),
        pill_bg: rgba(254, 250, 238, 245),
        text_primary: Color32::from_rgb(7, 54, 66),
        text_secondary: Color32::from_rgb(88, 110, 117),
        text_muted: Color32::from_rgb(131, 148, 150),
        brand_accent: Color32::from_rgb(38, 139, 210),
        cta_fill: Color32::from_rgb(42, 161, 152),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(98, 138, 0),
        negative: Color32::from_rgb(211, 54, 62),
        warning: Color32::from_rgb(181, 137, 0),
        info: Color32::from_rgb(38, 139, 210),
        purple: Color32::from_rgb(108, 113, 196),
        teal: Color32::from_rgb(42, 161, 152),
    },
    CanvasTheme {
        name: "17. Ivory Ledger",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Lines,
        canvas_bg: Color32::from_rgb(247, 245, 238),
        canvas_vignette: Color32::from_rgba_premultiplied(228, 224, 210, 20),
        panel_bg: Color32::from_rgb(252, 251, 247),
        header_bg: Color32::from_rgb(254, 253, 250),
        ticker_strip_bg: Color32::from_rgb(239, 236, 226),
        card_bg: Color32::from_rgb(255, 255, 252),
        card_bg_hover: Color32::from_rgb(250, 249, 244),
        card_bg_selected: Color32::from_rgb(241, 244, 236),
        card_border: Color32::from_rgb(206, 202, 188),
        card_shadow: rgba(32, 34, 28, 24),
        grid_minor: Color32::from_rgb(232, 229, 218),
        grid_major: Color32::from_rgb(210, 206, 192),
        hud_bg: rgba(254, 253, 250, 238),
        hud_border: Color32::from_rgb(206, 202, 188),
        pill_bg: rgba(255, 255, 252, 245),
        text_primary: Color32::from_rgb(28, 33, 28),
        text_secondary: Color32::from_rgb(66, 74, 66),
        text_muted: Color32::from_rgb(116, 124, 114),
        brand_accent: Color32::from_rgb(24, 116, 78),
        cta_fill: Color32::from_rgb(24, 116, 78),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(22, 128, 72),
        negative: Color32::from_rgb(196, 46, 52),
        warning: Color32::from_rgb(176, 114, 18),
        info: Color32::from_rgb(32, 102, 178),
        purple: Color32::from_rgb(116, 62, 168),
        teal: Color32::from_rgb(22, 126, 118),
    },
    CanvasTheme {
        name: "18. Frost Glass Light",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(236, 243, 251),
        canvas_vignette: Color32::from_rgba_premultiplied(198, 218, 244, 24),
        panel_bg: Color32::from_rgb(246, 250, 255),
        header_bg: Color32::from_rgb(251, 253, 255),
        ticker_strip_bg: Color32::from_rgb(227, 237, 249),
        card_bg: Color32::from_rgb(255, 255, 255),
        card_bg_hover: Color32::from_rgb(247, 251, 255),
        card_bg_selected: Color32::from_rgb(232, 242, 255),
        card_border: Color32::from_rgb(190, 208, 232),
        card_shadow: rgba(18, 42, 82, 26),
        grid_minor: Color32::from_rgb(204, 218, 238),
        grid_major: Color32::from_rgb(176, 196, 224),
        hud_bg: rgba(252, 254, 255, 238),
        hud_border: Color32::from_rgb(190, 208, 232),
        pill_bg: rgba(255, 255, 255, 245),
        text_primary: Color32::from_rgb(14, 28, 54),
        text_secondary: Color32::from_rgb(48, 68, 98),
        text_muted: Color32::from_rgb(98, 118, 148),
        brand_accent: Color32::from_rgb(29, 112, 228),
        cta_fill: Color32::from_rgb(24, 104, 218),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(16, 138, 84),
        negative: Color32::from_rgb(212, 46, 66),
        warning: Color32::from_rgb(192, 114, 14),
        info: Color32::from_rgb(24, 104, 218),
        purple: Color32::from_rgb(118, 54, 216),
        teal: Color32::from_rgb(14, 138, 136),
    },
    CanvasTheme {
        name: "19. Mint Sage Light",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Dots,
        canvas_bg: Color32::from_rgb(239, 247, 243),
        canvas_vignette: Color32::from_rgba_premultiplied(206, 228, 218, 22),
        panel_bg: Color32::from_rgb(248, 252, 250),
        header_bg: Color32::from_rgb(252, 254, 253),
        ticker_strip_bg: Color32::from_rgb(229, 240, 235),
        card_bg: Color32::from_rgb(255, 255, 255),
        card_bg_hover: Color32::from_rgb(246, 252, 249),
        card_bg_selected: Color32::from_rgb(232, 246, 239),
        card_border: Color32::from_rgb(192, 214, 202),
        card_shadow: rgba(14, 46, 32, 24),
        grid_minor: Color32::from_rgb(206, 224, 214),
        grid_major: Color32::from_rgb(178, 202, 190),
        hud_bg: rgba(252, 254, 253, 238),
        hud_border: Color32::from_rgb(192, 214, 202),
        pill_bg: rgba(255, 255, 255, 245),
        text_primary: Color32::from_rgb(14, 38, 28),
        text_secondary: Color32::from_rgb(46, 74, 62),
        text_muted: Color32::from_rgb(96, 124, 110),
        brand_accent: Color32::from_rgb(16, 134, 92),
        cta_fill: Color32::from_rgb(16, 134, 92),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(14, 138, 82),
        negative: Color32::from_rgb(206, 46, 62),
        warning: Color32::from_rgb(186, 112, 14),
        info: Color32::from_rgb(24, 108, 196),
        purple: Color32::from_rgb(116, 56, 198),
        teal: Color32::from_rgb(14, 138, 128),
    },
    CanvasTheme {
        name: "20. Lavender Mist Light",
        category: ThemeCategory::Light,
        grid_style: GridStyle::Lines,
        canvas_bg: Color32::from_rgb(245, 243, 254),
        canvas_vignette: Color32::from_rgba_premultiplied(222, 216, 246, 22),
        panel_bg: Color32::from_rgb(250, 249, 255),
        header_bg: Color32::from_rgb(253, 252, 255),
        ticker_strip_bg: Color32::from_rgb(237, 234, 250),
        card_bg: Color32::from_rgb(255, 255, 255),
        card_bg_hover: Color32::from_rgb(249, 247, 255),
        card_bg_selected: Color32::from_rgb(239, 235, 255),
        card_border: Color32::from_rgb(206, 198, 232),
        card_shadow: rgba(32, 22, 68, 24),
        grid_minor: Color32::from_rgb(228, 224, 244),
        grid_major: Color32::from_rgb(204, 198, 230),
        hud_bg: rgba(253, 252, 255, 238),
        hud_border: Color32::from_rgb(206, 198, 232),
        pill_bg: rgba(255, 255, 255, 245),
        text_primary: Color32::from_rgb(26, 20, 56),
        text_secondary: Color32::from_rgb(64, 56, 98),
        text_muted: Color32::from_rgb(112, 104, 146),
        brand_accent: Color32::from_rgb(109, 40, 217),
        cta_fill: Color32::from_rgb(109, 40, 217),
        cta_text: Color32::WHITE,
        positive: Color32::from_rgb(18, 138, 82),
        negative: Color32::from_rgb(208, 44, 68),
        warning: Color32::from_rgb(186, 110, 14),
        info: Color32::from_rgb(37, 99, 235),
        purple: Color32::from_rgb(124, 58, 237),
        teal: Color32::from_rgb(15, 132, 128),
    },
];

pub fn get_theme(idx: usize) -> &'static CanvasTheme {
    &THEMES[idx % THEME_COUNT]
}

/// Applies the full semantic theme palette and refined widget spacing/rounding to `egui::Context`.
pub fn apply_theme(ctx: &egui::Context, theme: &CanvasTheme) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(14.0);

    let mut visuals = if theme.is_light() {
        Visuals::light()
    } else {
        Visuals::dark()
    };

    visuals.panel_fill = theme.panel_bg;
    visuals.window_fill = theme.panel_bg;
    visuals.faint_bg_color = theme.card_bg;
    visuals.extreme_bg_color = if theme.is_light() {
        Color32::WHITE
    } else {
        theme.canvas_bg
    };
    visuals.window_rounding = Rounding::same(12.0);
    visuals.menu_rounding = Rounding::same(10.0);
    visuals.window_stroke = Stroke::new(1.0_f32, theme.card_border);
    visuals.window_shadow = Shadow {
        offset: egui::vec2(0.0, 8.0),
        blur: 22.0,
        spread: 0.0,
        color: theme.card_shadow,
    };

    visuals.override_text_color = Some(theme.text_primary);
    visuals.hyperlink_color = theme.info;
    visuals.warn_fg_color = theme.warning;
    visuals.error_fg_color = theme.negative;

    let r = Rounding::same(7.0);
    visuals.widgets.noninteractive.bg_fill = theme.card_bg;
    visuals.widgets.noninteractive.weak_bg_fill = theme.card_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, theme.card_border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, theme.text_secondary);
    visuals.widgets.noninteractive.rounding = r;

    visuals.widgets.inactive.bg_fill = theme.card_bg;
    visuals.widgets.inactive.weak_bg_fill = theme.card_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, theme.card_border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, theme.text_primary);
    visuals.widgets.inactive.rounding = r;

    visuals.widgets.hovered.bg_fill = theme.card_bg_hover;
    visuals.widgets.hovered.weak_bg_fill = theme.card_bg_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.3_f32, theme.brand_accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, theme.text_primary);
    visuals.widgets.hovered.rounding = r;

    visuals.widgets.active.bg_fill = theme.card_bg_selected;
    visuals.widgets.active.weak_bg_fill = theme.card_bg_selected;
    visuals.widgets.active.bg_stroke = Stroke::new(1.6_f32, theme.brand_accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.4_f32, theme.text_primary);
    visuals.widgets.active.rounding = r;

    visuals.selection.bg_fill = theme.brand_accent.linear_multiply(if theme.is_light() {
        0.22
    } else {
        0.32
    });
    visuals.selection.stroke = Stroke::new(1.2_f32, theme.brand_accent);

    style.visuals = visuals;
    ctx.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twenty_distinct_themes_cover_black_dark_and_light() {
        assert_eq!(THEMES.len(), 20);
        let black_cnt = THEMES
            .iter()
            .filter(|t| t.category == ThemeCategory::PureBlack)
            .count();
        let dark_cnt = THEMES
            .iter()
            .filter(|t| t.category == ThemeCategory::Dark)
            .count();
        let light_cnt = THEMES
            .iter()
            .filter(|t| t.category == ThemeCategory::Light)
            .count();
        assert!(black_cnt >= 3);
        assert!(dark_cnt >= 8);
        assert!(light_cnt >= 8);
    }
}
