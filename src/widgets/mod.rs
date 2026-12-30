pub mod icons;

use std::f32::consts::PI;
use std::time::Duration;

use eframe::egui::{
    self, Color32, CornerRadius, EventFilter, Key, Pos2, Rect, Response, RichText, Role, Sense,
    Stroke, StrokeKind, Vec2, WidgetInfo,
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

/// Contour des widgets dessinés à la main quand le clavier les cible.
pub fn paint_focus_ring(
    ui: &egui::Ui,
    rect: Rect,
    radius: CornerRadius,
    response: &Response,
    palette: &ThemePalette,
) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(2.0, palette.focus_ring),
            StrokeKind::Outside,
        );
    }
}

pub fn primary_play_button(
    ui: &mut egui::Ui,
    is_playing: bool,
    is_loading: bool,
    palette: &ThemePalette,
) -> Response {
    let diameter = 42.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
    let label = if is_playing { "Pause" } else { "Lecture" };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label);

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
            ui.ctx().request_repaint_after(Duration::from_millis(33));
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
        paint_focus_ring(ui, rect, CornerRadius::same(21), &response, palette);
    }

    response
}

/// Bouton icône. `label` sert à la fois d'infobulle et de nom accessible.
#[must_use]
pub struct IconButton<'a> {
    kind: IconKind,
    label: &'a str,
    size: f32,
    color: Option<Color32>,
    active: bool,
    enabled: bool,
}

impl<'a> IconButton<'a> {
    pub fn new(kind: IconKind, label: &'a str) -> Self {
        Self {
            kind,
            label,
            size: 30.0,
            color: None,
            active: false,
            enabled: true,
        }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn show(self, ui: &mut egui::Ui, palette: &ThemePalette) -> Response {
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(self.size), sense);
        response.widget_info(|| {
            WidgetInfo::selected(Role::Button, self.enabled, self.active, self.label)
        });
        if self.enabled {
            response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }

        if ui.is_rect_visible(rect) {
            let bg = if !self.enabled {
                Color32::TRANSPARENT
            } else if self.active {
                palette.accent_soft
            } else if response.is_pointer_button_down_on() {
                palette.control_active
            } else if response.hovered() {
                palette.control_hover
            } else {
                Color32::TRANSPARENT
            };
            let radius = CornerRadius::same((self.size * 0.3) as u8);
            ui.painter().rect_filled(rect, radius, bg);

            let icon_color = if !self.enabled {
                palette.text_muted.gamma_multiply(0.45)
            } else if self.active {
                palette.accent_text
            } else {
                self.color.unwrap_or(palette.text_secondary)
            };
            draw_icon(
                ui.painter(),
                rect.shrink(self.size * 0.24),
                self.kind,
                icon_color,
            );
            paint_focus_ring(ui, rect, radius, &response, palette);
        }

        response.on_hover_text(self.label)
    }
}

pub struct SliderSpec<'a> {
    pub label: &'a str,
    pub value: f64,
    pub max: f64,
    /// Pas appliqué par les flèches gauche et droite.
    pub step: f64,
    pub width: f32,
}

pub struct SliderInteraction {
    pub value: f64,
    pub dragging: bool,
    pub committed: bool,
}

pub fn slim_slider(
    ui: &mut egui::Ui,
    spec: &SliderSpec<'_>,
    palette: &ThemePalette,
) -> SliderInteraction {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(spec.width.max(40.0), 18.0),
        Sense::click_and_drag(),
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);

    let max = spec.max.max(f64::EPSILON);
    let mut current = spec.value.clamp(0.0, max);
    let mut committed = response.clicked() || response.drag_stopped();

    if (response.dragged() || committed)
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let t = ((pointer.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        current = f64::from(t) * max;
    }

    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        let steps = ui.input(|i| {
            f64::from(i.num_presses(Key::ArrowRight) as u32)
                - f64::from(i.num_presses(Key::ArrowLeft) as u32)
        });
        if steps != 0.0 {
            current = (current + steps * spec.step).clamp(0.0, max);
            committed = true;
        }
    }
    response.widget_info(|| WidgetInfo::slider(true, current, spec.label));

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
        painter.rect_filled(track_rect, radius, palette.track_bg);

        let frac = (current / max).clamp(0.0, 1.0) as f32;
        let fill_x = rect.left() + rect.width() * frac;
        if fill_x > rect.left() + 0.5 {
            let fill_rect = Rect::from_min_max(
                Pos2::new(rect.left(), track_rect.top()),
                Pos2::new(fill_x, track_rect.bottom()),
            );
            painter.rect_filled(fill_rect, radius, palette.accent);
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
        painter.circle_stroke(thumb_center, thumb_r, Stroke::new(1.5, palette.accent));
        paint_focus_ring(ui, rect, CornerRadius::same(6), &response, palette);
    }

    SliderInteraction {
        value: current,
        dragging: response.dragged(),
        committed,
    }
}
