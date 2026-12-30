use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Vec2,
};

use crate::media_keys::MediaKeysBridge;
use crate::mpv::protocol::{PlaybackStatus, format_time};
use crate::player::{PlayerService, UiSnapshot};
use crate::theme::ThemePalette;
use crate::tray::TrayHandle;
use crate::widgets::{IconKind, app_badge, icon_button, primary_play_button, slim_slider};
use crate::window_ctrl;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListTab {
    Queue,
    Favorites,
}

fn initial_tab(has_favorites: bool) -> ListTab {
    if has_favorites {
        ListTab::Favorites
    } else {
        ListTab::Queue
    }
}

pub struct MyTubeApp {
    player: Arc<PlayerService>,
    _tray: Option<TrayHandle>,
    media_keys: Option<MediaKeysBridge>,
    url_input: String,
    window_visible: Arc<AtomicBool>,
    quitting: Arc<AtomicBool>,
    seeking_value: Option<f64>,
    active_tab: ListTab,
}

impl MyTubeApp {
    pub fn new(
        player: Arc<PlayerService>,
        tray: Option<TrayHandle>,
        media_keys: Option<MediaKeysBridge>,
        window_visible: Arc<AtomicBool>,
        quitting: Arc<AtomicBool>,
    ) -> Self {
        let has_favorites = !player.snapshot().favorites.is_empty();
        Self {
            player,
            _tray: tray,
            media_keys,
            url_input: String::new(),
            window_visible,
            quitting,
            seeking_value: None,
            active_tab: initial_tab(has_favorites),
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot, p: &ThemePalette) {
        ui.horizontal(|ui| {
            app_badge(ui, 24.0, p);
            ui.add_space(2.0);
            ui.label(RichText::new("myTube").size(17.0).strong().color(p.text_primary));

            let (dot_color, status_text) = status_indicator(snapshot.playback.status, p);
            ui.add_space(4.0);
            Frame::new()
                .fill(p.control_bg)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter().circle_filled(dot_rect.center(), 3.2, dot_color);
                        ui.label(RichText::new(status_text).size(11.0).color(p.text_secondary));
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let quit_btn = egui::Button::new(
                    RichText::new("Quitter").size(11.5).color(p.text_secondary),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE);
                if ui
                    .add(quit_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Arrêter la radio et fermer myTube")
                    .clicked()
                {
                    self.quitting.store(true, Ordering::SeqCst);
                    self.player.shutdown();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }

                let hide_btn = egui::Button::new(
                    RichText::new("Masquer").size(11.5).color(p.text_secondary),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::NONE);
                if ui
                    .add(hide_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Masquer en arrière-plan sans couper le son")
                    .clicked()
                {
                    window_ctrl::hide_window(ui.ctx(), &self.window_visible);
                }
            });
        });
    }

    fn render_url_bar(&mut self, ui: &mut egui::Ui, p: &ThemePalette) {
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let has_text = !self.url_input.trim().is_empty();

            ui.horizontal(|ui| {
                let paste_w = 30.0;
                let input_w = (ui.available_width() - paste_w - 6.0).max(120.0);

                let input_resp = ui.add_sized(
                    [input_w, 30.0],
                    egui::TextEdit::singleline(&mut self.url_input)
                        .hint_text("Coller un lien YouTube (vidéo, live, playlist)...")
                        .margin(Margin::symmetric(10, 6)),
                );

                let enter_pressed =
                    input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter_pressed && has_text {
                    self.submit_play_now();
                }

                if icon_button(
                    ui,
                    30.0,
                    IconKind::Clipboard,
                    p.text_secondary,
                    false,
                    true,
                    p,
                )
                .on_hover_text("Coller et lire le lien du presse-papiers")
                .clicked()
                {
                    let _ = self.player.paste_and_play();
                }
            });

            ui.add_space(7.0);
            ui.horizontal(|ui| {
                let play_fill = if has_text { p.accent } else { p.control_bg };
                let play_fg = if has_text { Color32::WHITE } else { p.text_muted };
                let play_btn = egui::Button::new(RichText::new("Lire").strong().color(play_fg))
                    .fill(play_fill)
                    .corner_radius(CornerRadius::same(7));
                if ui
                    .add_enabled(has_text, play_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.submit_play_now();
                }

                let sec_btn = |label: &str| {
                    let fg = if has_text { p.text_primary } else { p.text_muted };
                    egui::Button::new(RichText::new(label).size(12.0).color(fg))
                        .fill(p.control_bg)
                        .corner_radius(CornerRadius::same(7))
                };

                if ui
                    .add_enabled(has_text, sec_btn("+ File"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.submit_enqueue();
                }

                if ui
                    .add_enabled(has_text, sec_btn("+ Favori"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.submit_favorite();
                }
            });
        });
    }

    fn render_now_playing(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot, p: &ThemePalette) {
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let pb = &snapshot.playback;
            let current_title = current_display_title(snapshot);

            ui.horizontal(|ui| {
                let star_space = if snapshot.current_index.is_some() { 32.0 } else { 0.0 };
                let title_w = (ui.available_width() - star_space).max(100.0);

                ui.allocate_ui_with_layout(
                    Vec2::new(title_w, 22.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&current_title)
                                    .size(15.0)
                                    .strong()
                                    .color(p.text_primary),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&current_title);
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
                            self.player.toggle_favorite_current();
                        }
                    });
                }
            });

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
                let pos = self.seeking_value.unwrap_or(pb.position_secs).min(duration);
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
                    self.seeking_value = Some(slider.value);
                } else if slider.committed {
                    self.seeking_value = None;
                    self.player.seek(slider.value);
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

            ui.add_space(10.0);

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
                    self.player.set_repeat_one(!snapshot.repeat_one);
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
                    self.player.previous();
                }

                if primary_play_button(ui, is_playing, is_loading, p)
                    .on_hover_text(if is_playing { "Pause" } else { "Lecture" })
                    .clicked()
                {
                    self.player.toggle_pause();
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
                    self.player.next();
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
                    self.player.stop();
                }
            });

            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let vol_icon = if pb.muted || pb.volume <= 0.5 {
                    IconKind::Muted
                } else {
                    IconKind::Volume
                };
                if icon_button(ui, 26.0, vol_icon, p.text_secondary, pb.muted, true, p)
                    .on_hover_text(if pb.muted { "Réactiver le son" } else { "Couper le son" })
                    .clicked()
                {
                    self.player.toggle_mute();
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
                        self.player.toggle_mute();
                    }
                    self.player.set_volume(vol_slider.value);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let pct = if pb.muted { 0 } else { pb.volume.round() as u32 };
                    ui.label(
                        RichText::new(format!("{pct}%"))
                            .size(11.0)
                            .monospace()
                            .color(p.text_muted),
                    );
                });
            });
        });
    }

    fn render_lists(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot, p: &ThemePalette) {
        ui.horizontal(|ui| {
            Frame::new()
                .fill(p.segment_bg)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(3))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if segment_tab(
                        ui,
                        &format!("File ({})", snapshot.items.len()),
                        self.active_tab == ListTab::Queue,
                        p,
                    )
                    .clicked()
                    {
                        self.active_tab = ListTab::Queue;
                    }
                    if segment_tab(
                        ui,
                        &format!("Favoris ({})", snapshot.favorites.len()),
                        self.active_tab == ListTab::Favorites,
                        p,
                    )
                    .clicked()
                    {
                        self.active_tab = ListTab::Favorites;
                    }
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.active_tab == ListTab::Queue && !snapshot.items.is_empty() {
                    let clear_btn = egui::Button::new(
                        RichText::new("Vider").size(11.5).color(p.text_muted),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE);
                    if ui
                        .add(clear_btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.player.clear_queue();
                    }
                }
            });
        });

        ui.add_space(6.0);

        match self.active_tab {
            ListTab::Queue => self.render_queue_card(ui, snapshot, p),
            ListTab::Favorites => self.render_favorites_card(ui, snapshot, p),
        }
    }

    fn render_queue_card(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot, p: &ThemePalette) {
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if snapshot.items.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("La file d'attente est vide")
                            .size(13.0)
                            .strong()
                            .color(p.text_secondary),
                    );
                    ui.label(
                        RichText::new("Colle un lien ci-dessus ou lance un de tes favoris.")
                            .size(11.5)
                            .color(p.text_muted),
                    );
                    ui.add_space(18.0);
                });
                return;
            }

            let list_h = (ui.available_height() - 4.0).clamp(110.0, 260.0);
            egui::ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (idx, item) in snapshot.items.iter().enumerate() {
                        let is_current = snapshot.current_index == Some(idx);
                        let is_fav = snapshot.favorites.iter().any(|f| f.url == item.url);

                        let row_bg = if is_current {
                            p.row_active
                        } else {
                            Color32::TRANSPARENT
                        };

                        Frame::new()
                            .fill(row_bg)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    if is_current {
                                        let (bar, _) = ui.allocate_exact_size(
                                            Vec2::new(3.0, 16.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            bar,
                                            CornerRadius::same(2),
                                            p.accent,
                                        );
                                    }

                                    let actions_w = 56.0;
                                    let text_w = (ui.available_width() - actions_w).max(80.0);
                                    let title_color = if is_current {
                                        p.accent
                                    } else {
                                        p.text_primary
                                    };

                                    let clicked = ui
                                        .allocate_ui_with_layout(
                                            Vec2::new(text_w, 22.0),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                let lbl = egui::Label::new(
                                                    RichText::new(&item.title)
                                                        .size(12.5)
                                                        .color(title_color),
                                                )
                                                .truncate()
                                                .sense(Sense::click());
                                                ui.add(lbl)
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                    .on_hover_text(&item.title)
                                                    .clicked()
                                            },
                                        )
                                        .inner;

                                    if clicked {
                                        self.player.select_index(idx);
                                    }

                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        if icon_button(
                                            ui,
                                            24.0,
                                            IconKind::Close,
                                            p.text_muted,
                                            false,
                                            true,
                                            p,
                                        )
                                        .on_hover_text("Retirer de la file")
                                        .clicked()
                                        {
                                            self.player.remove_at(idx);
                                        }

                                        let (star_kind, star_color) = if is_fav {
                                            (IconKind::StarFilled, p.gold)
                                        } else {
                                            (IconKind::StarOutline, p.text_muted)
                                        };
                                        if icon_button(
                                            ui, 24.0, star_kind, star_color, false, true, p,
                                        )
                                        .on_hover_text("Ajouter / retirer des favoris")
                                        .clicked()
                                        {
                                            self.player.toggle_favorite_item(
                                                &item.url,
                                                &item.title,
                                                item.is_playlist,
                                            );
                                        }
                                    });
                                });
                            });
                    }
                });
        });
    }

    fn render_favorites_card(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &UiSnapshot,
        p: &ThemePalette,
    ) {
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if snapshot.favorites.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new("Aucune station favorite")
                            .size(13.0)
                            .strong()
                            .color(p.text_secondary),
                    );
                    ui.label(
                        RichText::new("Clique sur + Favori ou l'étoile pour enregistrer un lien.")
                            .size(11.5)
                            .color(p.text_muted),
                    );
                    ui.add_space(18.0);
                });
                return;
            }

            let current_url = snapshot
                .current_index
                .and_then(|idx| snapshot.items.get(idx))
                .map(|i| i.url.as_str());

            let list_h = (ui.available_height() - 4.0).clamp(110.0, 260.0);
            egui::ScrollArea::vertical()
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    for (idx, fav) in snapshot.favorites.iter().enumerate() {
                        let is_playing_this =
                            !snapshot.playback.idle && current_url == Some(fav.url.as_str());
                        let row_bg = if is_playing_this {
                            p.row_active
                        } else {
                            Color32::TRANSPARENT
                        };

                        Frame::new()
                            .fill(row_bg)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (star_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    crate::widgets::draw_icon(
                                        ui.painter(),
                                        star_r,
                                        IconKind::StarFilled,
                                        p.gold,
                                    );

                                    let actions_w = 56.0;
                                    let text_w = (ui.available_width() - actions_w).max(80.0);
                                    let text_color = if is_playing_this {
                                        p.accent
                                    } else {
                                        p.text_primary
                                    };

                                    let clicked = ui
                                        .allocate_ui_with_layout(
                                            Vec2::new(text_w, 22.0),
                                            Layout::left_to_right(Align::Center),
                                            |ui| {
                                                let lbl = egui::Label::new(
                                                    RichText::new(&fav.title)
                                                        .size(12.5)
                                                        .color(text_color),
                                                )
                                                .truncate()
                                                .sense(Sense::click());
                                                ui.add(lbl)
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                    .on_hover_text(format!(
                                                        "Cliquer pour lire\n{}",
                                                        fav.url
                                                    ))
                                                    .clicked()
                                            },
                                        )
                                        .inner;

                                    if clicked {
                                        self.player.play_favorite(idx);
                                    }

                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        if icon_button(
                                            ui,
                                            24.0,
                                            IconKind::Close,
                                            p.text_muted,
                                            false,
                                            true,
                                            p,
                                        )
                                        .on_hover_text("Supprimer des favoris")
                                        .clicked()
                                        {
                                            self.player.remove_favorite_at(idx);
                                        }

                                        if icon_button(
                                            ui,
                                            24.0,
                                            IconKind::Plus,
                                            p.text_secondary,
                                            false,
                                            true,
                                            p,
                                        )
                                        .on_hover_text("Ajouter à la file d'attente")
                                        .clicked()
                                        {
                                            self.player.enqueue_favorite(idx);
                                        }
                                    });
                                });
                            });
                    }
                });
        });
    }

    fn render_banners(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot, p: &ThemePalette) {
        if let Some(err) = &snapshot.last_error {
            Frame::new()
                .fill(p.error_bg)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let msg_w = (ui.available_width() - 32.0).max(80.0);
                        ui.allocate_ui(Vec2::new(msg_w, 18.0), |ui| {
                            ui.label(RichText::new(err).size(11.5).color(p.error_text));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, 22.0, IconKind::Close, p.error_text, false, true, p)
                                .clicked()
                            {
                                self.player.clear_error();
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        } else if let Some(notice) = &snapshot.status_notice {
            ui.add(
                egui::Label::new(RichText::new(notice).size(11.0).color(p.text_muted)).truncate(),
            );
            ui.add_space(4.0);
        }
    }

    fn submit_play_now(&mut self) {
        let raw = self.url_input.trim().to_owned();
        if raw.is_empty() {
            return;
        }
        match self.player.play_url_now(&raw) {
            Ok(_) => self.url_input.clear(),
            Err(err) => self.player.set_error(err),
        }
    }

    fn submit_enqueue(&mut self) {
        let raw = self.url_input.trim().to_owned();
        if raw.is_empty() {
            return;
        }
        match self.player.enqueue_url(&raw) {
            Ok(_) => self.url_input.clear(),
            Err(err) => self.player.set_error(err),
        }
    }

    fn submit_favorite(&mut self) {
        let raw = self.url_input.trim().to_owned();
        if raw.is_empty() {
            return;
        }
        match self.player.add_favorite_url(&raw) {
            Ok(_) => {
                self.url_input.clear();
                self.active_tab = ListTab::Favorites;
            }
            Err(err) => self.player.set_error(err),
        }
    }
}

impl eframe::App for MyTubeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            window_ctrl::hide_window(&ctx, &self.window_visible);
        }

        self.player.process_mpv_events();
        let snapshot = self.player.snapshot();

        if let Some(media) = &mut self.media_keys {
            let title = current_display_title(&snapshot);
            media.sync(&title, &snapshot.playback);
        }

        if snapshot.playback.status == PlaybackStatus::Playing
            || snapshot.playback.status == PlaybackStatus::Loading
            || snapshot.playback.status == PlaybackStatus::Buffering
        {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        let palette = ThemePalette::from_egui(ui);

        let panel_frame = Frame::new()
            .fill(palette.surface_bg)
            .inner_margin(Margin::same(16));

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                self.render_header(ui, &snapshot, &palette);
                ui.add_space(2.0);
                self.render_banners(ui, &snapshot, &palette);
                self.render_url_bar(ui, &palette);
                self.render_now_playing(ui, &snapshot, &palette);
                self.render_lists(ui, &snapshot, &palette);
            });
    }

    fn on_exit(&mut self) {
        self.player.shutdown();
    }
}

fn card_frame(p: &ThemePalette) -> Frame {
    Frame::new()
        .fill(p.card_bg)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0, p.card_border))
        .inner_margin(Margin::same(12))
}

fn segment_tab(ui: &mut egui::Ui, label: &str, active: bool, p: &ThemePalette) -> egui::Response {
    let fill = if active {
        p.segment_active
    } else {
        Color32::TRANSPARENT
    };
    let text_color = if active {
        p.text_primary
    } else {
        p.text_secondary
    };
    let stroke = if active && !p.dark {
        Stroke::new(1.0, p.card_border)
    } else {
        Stroke::NONE
    };

    let btn = egui::Button::new(RichText::new(label).size(12.0).strong().color(text_color))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(6))
        .min_size(Vec2::new(88.0, 24.0));
    ui.add(btn).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn status_indicator(status: PlaybackStatus, p: &ThemePalette) -> (Color32, &'static str) {
    match status {
        PlaybackStatus::Idle => (p.text_muted, "En veille"),
        PlaybackStatus::Loading => (p.status_loading, "Chargement"),
        PlaybackStatus::Buffering => (p.status_loading, "Tampon"),
        PlaybackStatus::Playing => (p.status_playing, "En lecture"),
        PlaybackStatus::Paused => (p.status_paused, "En pause"),
    }
}

fn current_display_title(snapshot: &UiSnapshot) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_on_favorites_tab_when_saved_favorites_exist() {
        assert_eq!(initial_tab(true), ListTab::Favorites);
        assert_eq!(initial_tab(false), ListTab::Queue);
    }
}
