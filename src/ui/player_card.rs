use eframe::egui::{self, Align, Layout, RichText, Sense, Vec2};

use crate::mpv::protocol::{PlaybackStatus, format_time};
use crate::player::{PlayerService, UiSnapshot};
use crate::theme::ThemePalette;
use crate::widgets::{IconKind, icon_button, primary_play_button, slim_slider};

use super::card_frame;

pub fn render_now_playing(
    ui: &mut egui::Ui,
    player: &PlayerService,
    snapshot: &UiSnapshot,
    seeking_value: &mut Option<f64>,
    p: &ThemePalette,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let pb = &snapshot.playback;
        let current_title = current_display_title(snapshot);

        render_title_row(ui, player, snapshot, &current_title, p);
        render_progress_row(ui, player, pb, seeking_value, p);

        ui.add_space(10.0);
        render_transport_row(ui, player, snapshot, p);

        ui.add_space(10.0);
        render_volume_row(ui, player, pb, p);
    });
}

fn render_title_row(
    ui: &mut egui::Ui,
    player: &PlayerService,
    snapshot: &UiSnapshot,
    title: &str,
    p: &ThemePalette,
) {
    ui.horizontal(|ui| {
        let star_space = if snapshot.current_index.is_some() {
            32.0
        } else {
            0.0
        };
        let title_w = (ui.available_width() - star_space).max(100.0);

        ui.allocate_ui_with_layout(
            Vec2::new(title_w, 22.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .size(15.0)
                            .strong()
                            .color(p.text_primary),
                    )
                    .truncate(),
                )
                .on_hover_text(title);
            },
        );

        if snapshot.current_index.is_some() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (kind, color) = if snapshot.current_is_favorite {
                    (IconKind::StarFilled, p.gold)
                } else {
                    (IconKind::StarOutline, p.text_muted)
                };
                if icon_button(ui, 28.0, kind, color, false, true, p)
                    .on_hover_text("Ajouter / retirer des favoris")
                    .clicked()
                {
                    player.toggle_favorite_current();
                }
            });
        }
    });
}

fn render_progress_row(
    ui: &mut egui::Ui,
    player: &PlayerService,
    pb: &crate::mpv::protocol::PlaybackState,
    seeking_value: &mut Option<f64>,
    p: &ThemePalette,
) {
    if pb.is_live() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
            ui.painter().circle_filled(dot_r.center(), 3.2, p.accent);
            ui.label(RichText::new("DIRECT").size(10.5).strong().color(p.accent));
            ui.label(
                RichText::new(format_time(pb.position_secs))
                    .size(11.0)
                    .monospace()
                    .color(p.text_muted),
            );
        });
    } else if let Some(duration) = pb.duration_secs {
        ui.add_space(4.0);
        let pos = seeking_value.unwrap_or(pb.position_secs).min(duration);
        let slider = slim_slider(
            ui,
            pos,
            0.0,
            duration,
            ui.available_width(),
            p.accent,
            p.track_bg,
        );
        if slider.dragging {
            *seeking_value = Some(slider.value);
        } else if slider.committed {
            *seeking_value = None;
            player.seek(slider.value);
        }

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format_time(slider.value))
                    .size(11.0)
                    .monospace()
                    .color(p.text_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format_time(duration))
                        .size(11.0)
                        .monospace()
                        .color(p.text_muted),
                );
            });
        });
    } else {
        ui.label(
            RichText::new("Aucune diffusion active")
                .size(12.0)
                .color(p.text_muted),
        );
    }
}

fn render_transport_row(
    ui: &mut egui::Ui,
    player: &PlayerService,
    snapshot: &UiSnapshot,
    p: &ThemePalette,
) {
    let pb = &snapshot.playback;
    let is_playing = matches!(
        pb.status,
        PlaybackStatus::Playing | PlaybackStatus::Buffering
    );
    let is_loading = pb.status == PlaybackStatus::Loading;

    ui.horizontal(|ui| {
        let controls_w = 30.0 * 4.0 + 42.0 + 12.0 * 4.0;
        let left_pad = ((ui.available_width() - controls_w) * 0.5).max(0.0);
        ui.add_space(left_pad);
        ui.spacing_mut().item_spacing.x = 12.0;

        if icon_button(
            ui,
            30.0,
            IconKind::Repeat,
            p.text_secondary,
            snapshot.repeat_one,
            true,
            p,
        )
        .on_hover_text("Répéter la piste en boucle")
        .clicked()
        {
            player.set_repeat_one(!snapshot.repeat_one);
        }

        if icon_button(
            ui,
            30.0,
            IconKind::Previous,
            p.text_primary,
            false,
            snapshot.has_previous,
            p,
        )
        .on_hover_text("Piste précédente")
        .clicked()
        {
            player.previous();
        }

        if primary_play_button(ui, is_playing, is_loading, p)
            .on_hover_text(if is_playing { "Pause" } else { "Lecture" })
            .clicked()
        {
            player.toggle_pause();
        }

        if icon_button(
            ui,
            30.0,
            IconKind::Next,
            p.text_primary,
            false,
            snapshot.has_next,
            p,
        )
        .on_hover_text("Piste suivante")
        .clicked()
        {
            player.next();
        }

        if icon_button(
            ui,
            30.0,
            IconKind::Stop,
            p.text_secondary,
            false,
            !pb.idle,
            p,
        )
        .on_hover_text("Arrêter la lecture")
        .clicked()
        {
            player.stop();
        }
    });
}

fn render_volume_row(
    ui: &mut egui::Ui,
    player: &PlayerService,
    pb: &crate::mpv::protocol::PlaybackState,
    p: &ThemePalette,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let vol_icon = if pb.muted || pb.volume <= 0.5 {
            IconKind::Muted
        } else {
            IconKind::Volume
        };
        if icon_button(ui, 26.0, vol_icon, p.text_secondary, pb.muted, true, p)
            .on_hover_text(if pb.muted {
                "Réactiver le son"
            } else {
                "Couper le son"
            })
            .clicked()
        {
            player.toggle_mute();
        }

        let slider_w = (ui.available_width() - 40.0).max(80.0);
        let vol_slider = slim_slider(
            ui,
            if pb.muted { 0.0 } else { pb.volume },
            0.0,
            100.0,
            slider_w,
            p.accent,
            p.track_bg,
        );
        if vol_slider.dragging || vol_slider.committed {
            if pb.muted && vol_slider.value > 0.0 {
                player.toggle_mute();
            }
            player.set_volume(vol_slider.value);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let pct = if pb.muted {
                0
            } else {
                pb.volume.round() as u32
            };
            ui.label(
                RichText::new(format!("{pct}%"))
                    .size(11.0)
                    .monospace()
                    .color(p.text_muted),
            );
        });
    });
}

pub fn current_display_title(snapshot: &UiSnapshot) -> String {
    if !snapshot.playback.idle && !snapshot.playback.title.is_empty() {
        return snapshot.playback.title.clone();
    }
    if let Some(idx) = snapshot.current_index
        && let Some(item) = snapshot.items.get(idx)
    {
        return item.title.clone();
    }
    "Prêt à écouter".to_owned()
}
