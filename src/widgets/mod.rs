pub mod icons;

use std::f32::consts::PI;

use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Response, RichText, Sense, Stroke, Vec2,
};

use crate::theme::ThemePalette;

pub use self::icons::{IconKind, draw_icon};

pub fn app_badge(ui: &mut egui::Ui, size: f32, palette: &ThemePalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same((size * 0.28) as u8),
        palette.accent,
    );
    draw_icon(
        painter,
        rect.shrink(size * 0.24),
        IconKind::Play,
        Color32::WHITE,
    );
}

pub fn ghost_button(ui: &mut egui::Ui, label: &str, color: Color32) -> Response {
    let btn = egui::Button::new(RichText::new(label).size(11.5).color(color))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE);
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn primary_play_button(
    ui: &mut egui::Ui,
    is_playing: bool,
    is_loading: bool,
    palette: &ThemePalette,
) -> Response {
    let diameter = 42.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() || response.hovered() {
            palette.accent_hover
        } else {
            palette.accent
        };

        let painter = ui.painter();
        if response.hovered() {
            painter.circle_filled(rect.center(), diameter * 0.54, palette.accent_soft);
        }
        painter.circle_filled(rect.center(), diameter * 0.5, fill);

        if is_loading {
            let t = ui.input(|i| i.time) as f32;
            let angle = (t * 4.5) % (2.0 * PI);
            let r = 8.0;
            let segments = 14;
            let sweep = PI * 1.35;
            for i in 0..segments {
                let a0 = angle + (i as f32 / segments as f32) * sweep;
                let a1 = angle + ((i + 1) as f32 / segments as f32) * sweep;
                let p0 = rect.center() + Vec2::new(a0.cos() * r, a0.sin() * r);
                let p1 = rect.center() + Vec2::new(a1.cos() * r, a1.sin() * r);
                painter.line_segment([p0, p1], Stroke::new(2.2, Color32::WHITE));
            }
        } else if is_playing {
            draw_icon(painter, rect.shrink(11.0), IconKind::Pause, Color32::WHITE);
        } else {
            draw_icon(painter, rect.shrink(10.0), IconKind::Play, Color32::WHITE);
        }
    }

    response
}

pub fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    kind: IconKind,
    color: Color32,
    active: bool,
    enabled: bool,
    palette: &ThemePalette,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    if enabled {
        response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if active {
            palette.accent_soft
        } else if response.is_pointer_button_down_on() {
            palette.control_active
        } else if response.hovered() {
            palette.control_hover
        } else {
            Color32::TRANSPARENT
        };

        if bg != Color32::TRANSPARENT {
            painter.rect_filled(rect, CornerRadius::same((size * 0.3) as u8), bg);
        }

        let icon_color = if !enabled {
            palette.text_muted.gamma_multiply(0.45)
        } else if active {
            palette.accent
        } else {
            color
        };

        draw_icon(painter, rect.shrink(size * 0.24), kind, icon_color);
    }

    response
}

pub struct SliderInteraction {
    pub value: f64,
    pub dragging: bool,
    pub committed: bool,
}

pub fn slim_slider(
    ui: &mut egui::Ui,
    value: f64,
    min: f64,
    max: f64,
    width: f32,
    accent: Color32,
    track_bg: Color32,
) -> SliderInteraction {
    let height = 18.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width.max(40.0), height), Sense::click_and_drag());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    let span = (max - min).max(f64::EPSILON);
    let mut current = value.clamp(min, max);
    let mut committed = false;

    if (response.dragged() || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let t = ((pointer.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0) as f64;
        current = min + t * span;
        if response.clicked() {
            committed = true;
        }
    }
    if response.drag_stopped() {
        committed = true;
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let active = response.hovered() || response.dragged();
        let track_h = if active { 5.5 } else { 4.0 };
        let cy = rect.center().y;
        let track_rect = Rect::from_min_max(
            Pos2::new(rect.left(), cy - track_h * 0.5),
            Pos2::new(rect.right(), cy + track_h * 0.5),
        );
        let radius = CornerRadius::same((track_h * 0.5).ceil() as u8);
        painter.rect_filled(track_rect, radius, track_bg);

        let frac = ((current - min) / span).clamp(0.0, 1.0) as f32;
        let fill_x = rect.left() + rect.width() * frac;
        if fill_x > rect.left() + 0.5 {
            let fill_rect = Rect::from_min_max(
                Pos2::new(rect.left(), track_rect.top()),
                Pos2::new(fill_x, track_rect.bottom()),
            );
            painter.rect_filled(fill_rect, radius, accent);
        }

        let thumb_r = if response.dragged() {
            6.5
        } else if response.hovered() {
            5.5
        } else {
            4.2
        };
        let thumb_center = Pos2::new(
            fill_x.clamp(rect.left() + thumb_r, rect.right() - thumb_r),
            cy,
        );
        painter.circle_filled(thumb_center, thumb_r, Color32::WHITE);
        painter.circle_stroke(thumb_center, thumb_r, Stroke::new(1.5, accent));
    }

    SliderInteraction {
        value: current,
        dragging: response.dragged(),
        committed,
    }
}
