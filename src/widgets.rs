use std::f32::consts::PI;

use eframe::egui::epaint::PathShape;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Vec2};

use crate::theme::ThemePalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Play,
    Pause,
    Previous,
    Next,
    Stop,
    Repeat,
    Volume,
    Muted,
    StarFilled,
    StarOutline,
    Plus,
    Close,
    Clipboard,
}

pub fn app_badge(ui: &mut egui::Ui, size: f32, palette: &ThemePalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same((size * 0.28) as u8), palette.accent);

    let cx = rect.center().x + size * 0.04;
    let cy = rect.center().y;
    let r = size * 0.25;
    let pts = vec![
        Pos2::new(cx - r * 0.72, cy - r * 0.92),
        Pos2::new(cx - r * 0.72, cy + r * 0.92),
        Pos2::new(cx + r * 0.95, cy),
    ];
    painter.add(PathShape::convex_polygon(pts, Color32::WHITE, Stroke::NONE));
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

        let inset = size * 0.24;
        draw_icon(painter, rect.shrink(inset), kind, icon_color);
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
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width.max(40.0), height), Sense::click_and_drag());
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
        let thumb_center = Pos2::new(fill_x.clamp(rect.left() + thumb_r, rect.right() - thumb_r), cy);
        painter.circle_filled(thumb_center, thumb_r, Color32::WHITE);
        painter.circle_stroke(thumb_center, thumb_r, Stroke::new(1.5, accent));
    }

    SliderInteraction {
        value: current,
        dragging: response.dragged(),
        committed,
    }
}

pub fn draw_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();
    let stroke = Stroke::new(1.8, color);

    match kind {
        IconKind::Play => {
            let pts = vec![
                Pos2::new(rect.left() + w * 0.22, rect.top() + h * 0.10),
                Pos2::new(rect.left() + w * 0.22, rect.bottom() - h * 0.10),
                Pos2::new(rect.right() - w * 0.08, c.y),
            ];
            painter.add(PathShape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Pause => {
            let bar_w = w * 0.26;
            let gap = w * 0.18;
            let top = rect.top() + h * 0.12;
            let bot = rect.bottom() - h * 0.12;
            let left_bar = Rect::from_min_max(
                Pos2::new(c.x - gap * 0.5 - bar_w, top),
                Pos2::new(c.x - gap * 0.5, bot),
            );
            let right_bar = Rect::from_min_max(
                Pos2::new(c.x + gap * 0.5, top),
                Pos2::new(c.x + gap * 0.5 + bar_w, bot),
            );
            painter.rect_filled(left_bar, CornerRadius::same(2), color);
            painter.rect_filled(right_bar, CornerRadius::same(2), color);
        }
        IconKind::Previous => {
            let bar = Rect::from_min_max(
                Pos2::new(rect.left() + w * 0.10, rect.top() + h * 0.16),
                Pos2::new(rect.left() + w * 0.26, rect.bottom() - h * 0.16),
            );
            painter.rect_filled(bar, CornerRadius::same(1), color);
            let pts = vec![
                Pos2::new(rect.right() - w * 0.12, rect.top() + h * 0.16),
                Pos2::new(rect.left() + w * 0.30, c.y),
                Pos2::new(rect.right() - w * 0.12, rect.bottom() - h * 0.16),
            ];
            painter.add(PathShape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Next => {
            let pts = vec![
                Pos2::new(rect.left() + w * 0.12, rect.top() + h * 0.16),
                Pos2::new(rect.left() + w * 0.12, rect.bottom() - h * 0.16),
                Pos2::new(rect.right() - w * 0.30, c.y),
            ];
            painter.add(PathShape::convex_polygon(pts, color, Stroke::NONE));
            let bar = Rect::from_min_max(
                Pos2::new(rect.right() - w * 0.26, rect.top() + h * 0.16),
                Pos2::new(rect.right() - w * 0.10, rect.bottom() - h * 0.16),
            );
            painter.rect_filled(bar, CornerRadius::same(1), color);
        }
        IconKind::Stop => {
            let sq = rect.shrink(w * 0.18);
            painter.rect_filled(sq, CornerRadius::same(2), color);
        }
        IconKind::Repeat => {
            let r = rect.shrink2(Vec2::new(w * 0.08, h * 0.20));
            let s = Stroke::new(1.7, color);
            painter.line_segment([Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())], s);
            painter.line_segment(
                [Pos2::new(r.right(), r.bottom()), Pos2::new(r.left(), r.bottom())],
                s,
            );
            painter.line_segment([Pos2::new(r.left(), r.top()), Pos2::new(r.left(), r.top() + h * 0.22)], s);
            painter.line_segment(
                [Pos2::new(r.right(), r.bottom()), Pos2::new(r.right(), r.bottom() - h * 0.22)],
                s,
            );
            let arrow = w * 0.18;
            painter.line_segment(
                [Pos2::new(r.right() - arrow, r.top() - arrow * 0.7), Pos2::new(r.right(), r.top())],
                s,
            );
            painter.line_segment(
                [Pos2::new(r.right() - arrow, r.top() + arrow * 0.7), Pos2::new(r.right(), r.top())],
                s,
            );
            painter.line_segment(
                [Pos2::new(r.left() + arrow, r.bottom() - arrow * 0.7), Pos2::new(r.left(), r.bottom())],
                s,
            );
            painter.line_segment(
                [Pos2::new(r.left() + arrow, r.bottom() + arrow * 0.7), Pos2::new(r.left(), r.bottom())],
                s,
            );
        }
        IconKind::Volume | IconKind::Muted => {
            let body = Rect::from_min_max(
                Pos2::new(rect.left() + w * 0.06, c.y - h * 0.18),
                Pos2::new(rect.left() + w * 0.30, c.y + h * 0.18),
            );
            painter.rect_filled(body, CornerRadius::same(1), color);
            let cone = vec![
                Pos2::new(rect.left() + w * 0.28, c.y - h * 0.18),
                Pos2::new(rect.left() + w * 0.54, rect.top() + h * 0.14),
                Pos2::new(rect.left() + w * 0.54, rect.bottom() - h * 0.14),
                Pos2::new(rect.left() + w * 0.28, c.y + h * 0.18),
            ];
            painter.add(PathShape::convex_polygon(cone, color, Stroke::NONE));

            if kind == IconKind::Volume {
                let wave = Stroke::new(1.6, color);
                painter.line_segment(
                    [
                        Pos2::new(rect.left() + w * 0.70, c.y - h * 0.16),
                        Pos2::new(rect.left() + w * 0.70, c.y + h * 0.16),
                    ],
                    wave,
                );
                painter.line_segment(
                    [
                        Pos2::new(rect.left() + w * 0.88, c.y - h * 0.28),
                        Pos2::new(rect.left() + w * 0.88, c.y + h * 0.28),
                    ],
                    wave,
                );
            } else {
                let x_s = Stroke::new(1.7, color);
                let xl = rect.left() + w * 0.66;
                let xr = rect.right() - w * 0.06;
                painter.line_segment([Pos2::new(xl, c.y - h * 0.18), Pos2::new(xr, c.y + h * 0.18)], x_s);
                painter.line_segment([Pos2::new(xr, c.y - h * 0.18), Pos2::new(xl, c.y + h * 0.18)], x_s);
            }
        }
        IconKind::StarFilled | IconKind::StarOutline => {
            draw_star(painter, c, w.min(h) * 0.48, color, kind == IconKind::StarFilled);
        }
        IconKind::Plus => {
            let pad = w * 0.18;
            painter.line_segment([Pos2::new(c.x, rect.top() + pad), Pos2::new(c.x, rect.bottom() - pad)], stroke);
            painter.line_segment([Pos2::new(rect.left() + pad, c.y), Pos2::new(rect.right() - pad, c.y)], stroke);
        }
        IconKind::Close => {
            let pad = w * 0.22;
            painter.line_segment(
                [Pos2::new(rect.left() + pad, rect.top() + pad), Pos2::new(rect.right() - pad, rect.bottom() - pad)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(rect.right() - pad, rect.top() + pad), Pos2::new(rect.left() + pad, rect.bottom() - pad)],
                stroke,
            );
        }
        IconKind::Clipboard => {
            let board = Rect::from_min_max(
                Pos2::new(rect.left() + w * 0.16, rect.top() + h * 0.18),
                Pos2::new(rect.right() - w * 0.16, rect.bottom() - h * 0.06),
            );
            painter.rect_stroke(board, CornerRadius::same(2), Stroke::new(1.5, color), StrokeKind::Inside);
            let clip = Rect::from_min_max(
                Pos2::new(c.x - w * 0.18, rect.top() + h * 0.06),
                Pos2::new(c.x + w * 0.18, rect.top() + h * 0.24),
            );
            painter.rect_filled(clip, CornerRadius::same(1), color);
        }
    }
}

fn draw_star(painter: &egui::Painter, center: Pos2, outer_r: f32, color: Color32, filled: bool) {
    let inner_r = outer_r * 0.42;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let angle = -PI * 0.5 + (i as f32) * (PI / 5.0);
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        pts.push(Pos2::new(center.x + angle.cos() * r, center.y + angle.sin() * r));
    }

    if filled {
        for i in 0..5 {
            let outer = pts[i * 2];
            let prev_inner = pts[(i * 2 + 9) % 10];
            let next_inner = pts[(i * 2 + 1) % 10];
            painter.add(PathShape::convex_polygon(
                vec![center, prev_inner, outer, next_inner],
                color,
                Stroke::NONE,
            ));
        }
    } else {
        let s = Stroke::new(1.4, color);
        for i in 0..10 {
            painter.line_segment([pts[i], pts[(i + 1) % 10]], s);
        }
    }
}
