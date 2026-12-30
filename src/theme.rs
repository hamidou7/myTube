use eframe::egui::{self, Color32, CornerRadius, Stroke, Theme, ThemePreference, Visuals};

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub dark: bool,
    pub surface_bg: Color32,
    pub card_bg: Color32,
    pub card_border: Color32,
    pub input_bg: Color32,
    pub control_bg: Color32,
    pub control_hover: Color32,
    pub control_active: Color32,
    pub row_hover: Color32,
    pub row_active: Color32,
    pub segment_bg: Color32,
    pub segment_active: Color32,
    pub track_bg: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub gold: Color32,
    pub status_playing: Color32,
    pub status_loading: Color32,
    pub status_paused: Color32,
    pub error_bg: Color32,
    pub error_text: Color32,
}

impl ThemePalette {
    pub fn from_egui(ui: &egui::Ui) -> Self {
        if ui.visuals().dark_mode {
            Self::dark()
        } else {
            Self::light()
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            surface_bg: Color32::from_rgb(245, 245, 247),
            card_bg: Color32::from_rgb(255, 255, 255),
            card_border: Color32::from_rgb(229, 229, 234),
            input_bg: Color32::from_rgb(242, 242, 247),
            control_bg: Color32::from_rgb(236, 236, 241),
            control_hover: Color32::from_rgb(225, 225, 232),
            control_active: Color32::from_rgb(212, 212, 220),
            row_hover: Color32::from_rgb(244, 244, 248),
            row_active: Color32::from_rgb(255, 241, 240),
            segment_bg: Color32::from_rgb(232, 232, 238),
            segment_active: Color32::from_rgb(255, 255, 255),
            track_bg: Color32::from_rgb(224, 224, 230),
            text_primary: Color32::from_rgb(28, 28, 30),
            text_secondary: Color32::from_rgb(99, 99, 102),
            text_muted: Color32::from_rgb(142, 142, 147),
            accent: Color32::from_rgb(232, 56, 52),
            accent_hover: Color32::from_rgb(212, 43, 39),
            accent_soft: Color32::from_rgb(254, 234, 233),
            gold: Color32::from_rgb(212, 144, 0),
            status_playing: Color32::from_rgb(36, 138, 61),
            status_loading: Color32::from_rgb(198, 128, 0),
            status_paused: Color32::from_rgb(56, 114, 216),
            error_bg: Color32::from_rgb(254, 235, 235),
            error_text: Color32::from_rgb(176, 32, 32),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            surface_bg: Color32::from_rgb(22, 22, 26),
            card_bg: Color32::from_rgb(32, 33, 39),
            card_border: Color32::from_rgb(48, 50, 60),
            input_bg: Color32::from_rgb(24, 25, 30),
            control_bg: Color32::from_rgb(44, 46, 55),
            control_hover: Color32::from_rgb(56, 58, 70),
            control_active: Color32::from_rgb(68, 70, 84),
            row_hover: Color32::from_rgb(42, 44, 53),
            row_active: Color32::from_rgb(54, 34, 36),
            segment_bg: Color32::from_rgb(28, 29, 35),
            segment_active: Color32::from_rgb(48, 50, 60),
            track_bg: Color32::from_rgb(52, 54, 66),
            text_primary: Color32::from_rgb(244, 245, 248),
            text_secondary: Color32::from_rgb(176, 180, 192),
            text_muted: Color32::from_rgb(126, 131, 146),
            accent: Color32::from_rgb(238, 68, 62),
            accent_hover: Color32::from_rgb(255, 86, 80),
            accent_soft: Color32::from_rgb(64, 32, 34),
            gold: Color32::from_rgb(245, 195, 68),
            status_playing: Color32::from_rgb(74, 222, 128),
            status_loading: Color32::from_rgb(250, 204, 21),
            status_paused: Color32::from_rgb(120, 174, 255),
            error_bg: Color32::from_rgb(74, 28, 30),
            error_text: Color32::from_rgb(255, 190, 190),
        }
    }
}

pub fn apply_adaptive_theme(ctx: &egui::Context) {
    ctx.set_theme(ThemePreference::System);
    ctx.set_visuals_of(Theme::Light, build_visuals(ThemePalette::light(), Visuals::light()));
    ctx.set_visuals_of(Theme::Dark, build_visuals(ThemePalette::dark(), Visuals::dark()));
}

fn build_visuals(p: ThemePalette, mut v: Visuals) -> Visuals {
    v.panel_fill = p.surface_bg;
    v.window_fill = p.surface_bg;
    v.extreme_bg_color = p.input_bg;
    v.faint_bg_color = p.control_bg;

    v.widgets.noninteractive.bg_fill = p.card_bg;
    v.widgets.noninteractive.weak_bg_fill = p.card_bg;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.card_border);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    v.widgets.inactive.bg_fill = p.control_bg;
    v.widgets.inactive.weak_bg_fill = p.control_bg;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.corner_radius = CornerRadius::same(7);

    v.widgets.hovered.bg_fill = p.control_hover;
    v.widgets.hovered.weak_bg_fill = p.control_hover;
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.card_border);
    v.widgets.hovered.corner_radius = CornerRadius::same(7);

    v.widgets.active.bg_fill = p.control_active;
    v.widgets.active.weak_bg_fill = p.control_active;
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.text_primary);
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.corner_radius = CornerRadius::same(7);

    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v
}
