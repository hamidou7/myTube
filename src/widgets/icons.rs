use std::f32::consts::PI;

use eframe::egui::epaint::PathShape;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};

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
            painter.rect_filled(rect.shrink(w * 0.18), CornerRadius::same(2), color);
        }
        IconKind::Repeat => draw_repeat(painter, rect, color),
        IconKind::Volume | IconKind::Muted => {
            draw_speaker(painter, rect, color, kind == IconKind::Muted);
        }
        IconKind::StarFilled | IconKind::StarOutline => {
            draw_star(
                painter,
                c,
                w.min(h) * 0.48,
                color,
                kind == IconKind::StarFilled,
            );
        }
        IconKind::Plus => {
            let pad = w * 0.18;
            painter.line_segment(
                [
                    Pos2::new(c.x, rect.top() + pad),
                    Pos2::new(c.x, rect.bottom() - pad),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.left() + pad, c.y),
                    Pos2::new(rect.right() - pad, c.y),
                ],
                stroke,
            );
        }
        IconKind::Close => {
            let pad = w * 0.22;
            painter.line_segment(
                [
                    Pos2::new(rect.left() + pad, rect.top() + pad),
                    Pos2::new(rect.right() - pad, rect.bottom() - pad),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(rect.right() - pad, rect.top() + pad),
                    Pos2::new(rect.left() + pad, rect.bottom() - pad),
                ],
                stroke,
            );
        }
        IconKind::Clipboard => {
            let board = Rect::from_min_max(
                Pos2::new(rect.left() + w * 0.16, rect.top() + h * 0.18),
                Pos2::new(rect.right() - w * 0.16, rect.bottom() - h * 0.06),
            );
            painter.rect_stroke(
                board,
                CornerRadius::same(2),
                Stroke::new(1.5, color),
                StrokeKind::Inside,
            );
            let clip = Rect::from_min_max(
                Pos2::new(c.x - w * 0.18, rect.top() + h * 0.06),
                Pos2::new(c.x + w * 0.18, rect.top() + h * 0.24),
            );
            painter.rect_filled(clip, CornerRadius::same(1), color);
        }
    }
}

fn draw_repeat(painter: &egui::Painter, rect: Rect, color: Color32) {
    let w = rect.width();
    let h = rect.height();
    let r = rect.shrink2(Vec2::new(w * 0.08, h * 0.20));
    let s = Stroke::new(1.7, color);
    let arrow = w * 0.18;

    painter.line_segment(
        [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(r.right(), r.bottom()),
            Pos2::new(r.left(), r.bottom()),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(r.left(), r.top()),
            Pos2::new(r.left(), r.top() + h * 0.22),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(r.right(), r.bottom()),
            Pos2::new(r.right(), r.bottom() - h * 0.22),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(r.right() - arrow, r.top() - arrow * 0.7),
            Pos2::new(r.right(), r.top()),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(r.right() - arrow, r.top() + arrow * 0.7),
            Pos2::new(r.right(), r.top()),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(r.left() + arrow, r.bottom() - arrow * 0.7),
            Pos2::new(r.left(), r.bottom()),
        ],
        s,
    );
    painter.line_segment(
        [
            Pos2::new(r.left() + arrow, r.bottom() + arrow * 0.7),
            Pos2::new(r.left(), r.bottom()),
        ],
        s,
    );
}

fn draw_speaker(painter: &egui::Painter, rect: Rect, color: Color32, muted: bool) {
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();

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

    if muted {
        let x_s = Stroke::new(1.7, color);
        let xl = rect.left() + w * 0.66;
        let xr = rect.right() - w * 0.06;
        painter.line_segment(
            [Pos2::new(xl, c.y - h * 0.18), Pos2::new(xr, c.y + h * 0.18)],
            x_s,
        );
        painter.line_segment(
            [Pos2::new(xr, c.y - h * 0.18), Pos2::new(xl, c.y + h * 0.18)],
            x_s,
        );
    } else {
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
    }
}

fn draw_star(painter: &egui::Painter, center: Pos2, outer_r: f32, color: Color32, filled: bool) {
    let inner_r = outer_r * 0.42;
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let angle = -PI * 0.5 + (i as f32) * (PI / 5.0);
        let r = if i % 2 == 0 { outer_r } else { inner_r };
        pts.push(Pos2::new(
            center.x + angle.cos() * r,
            center.y + angle.sin() * r,
        ));
    }

    if filled {
        for i in 0..5 {
            let outer = pts[i * 2];
            let prev_inner = pts[(i * 2 + 9) % 10];
            let next_inner = pts[(i * 2 + 1) % 10];
            painter.add(PathShape::convex_polygon(
                vec![center, prev_inner, outer, next_inner],
                color,
                // Recouvre les jointures entre branches, sinon visibles.
                Stroke::new(0.8, color),
            ));
        }
    } else {
        let s = Stroke::new(1.4, color);
        for i in 0..10 {
            painter.line_segment([pts[i], pts[(i + 1) % 10]], s);
        }
    }
}
