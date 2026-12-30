use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke, Vec2};

use crate::media_keys::MediaKeysBridge;
use crate::mpv::protocol::{PlaybackStatus, format_time};
use crate::player::{PlayerService, UiSnapshot};
use crate::tray::TrayHandle;

const ACCENT: Color32 = Color32::from_rgb(232, 56, 52);
const GOLD: Color32 = Color32::from_rgb(245, 195, 68);
const SURFACE_BG: Color32 = Color32::from_rgb(24, 24, 28);
const CARD_BG: Color32 = Color32::from_rgb(34, 34, 40);
const TEXT_MUTED: Color32 = Color32::from_rgb(156, 160, 170);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListTab {
    Queue,
    Favorites,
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
        Self {
            player,
            _tray: tray,
            media_keys,
            url_input: String::new(),
            window_visible,
            quitting,
            seeking_value: None,
            active_tab: ListTab::Queue,
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("myTube").size(19.0).strong().color(Color32::WHITE));
            ui.label(RichText::new("Radio YouTube").size(12.0).color(TEXT_MUTED));

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Quitter").clicked() {
                    self.quitting.store(true, Ordering::SeqCst);
                    self.player.shutdown();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }

                if ui
                    .small_button("Masquer")
                    .on_hover_text("Réduire dans la barre de menu sans couper le son")
                    .clicked()
                {
                    self.window_visible.store(false, Ordering::SeqCst);
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }

                let (badge_text, badge_color) = status_badge(snapshot.playback.status);
                ui.label(RichText::new(badge_text).size(11.0).strong().color(badge_color));
            });
        });
    }

    fn render_url_bar(&mut self, ui: &mut egui::Ui) {
        card_frame().show(ui, |ui| {
            ui.label(
                RichText::new("Coller un lien YouTube (vidéo, live ou playlist)")
                    .size(12.0)
                    .color(TEXT_MUTED),
            );
            ui.add_space(4.0);

            let input_resp = ui.add(
                egui::TextEdit::singleline(&mut self.url_input)
                    .hint_text("https://www.youtube.com/watch?v=...")
                    .desired_width(f32::INFINITY),
            );

            let enter_pressed =
                input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let play_btn =
                    egui::Button::new(RichText::new("Lire maintenant").color(Color32::WHITE))
                        .fill(ACCENT);
                if ui.add(play_btn).clicked() || enter_pressed {
                    self.submit_play_now();
                }

                if ui.button("+ File").clicked() {
                    self.submit_enqueue();
                }

                if ui
                    .button("Coller & lire")
                    .on_hover_text("Lit directement le lien YouTube copié dans le presse-papiers")
                    .clicked()
                {
                    let _ = self.player.paste_and_play();
                }
            });
        });
    }

    fn render_now_playing(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        card_frame().show(ui, |ui| {
            let current_title = current_display_title(snapshot);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&current_title)
                        .size(14.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                if snapshot.current_index.is_some() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (label, color) = if snapshot.current_is_favorite {
                            ("★ Favori", GOLD)
                        } else {
                            ("☆ Favori", TEXT_MUTED)
                        };
                        if ui
                            .small_button(RichText::new(label).color(color))
                            .on_hover_text("Sauvegarder / retirer cette station des favoris")
                            .clicked()
                        {
                            self.player.toggle_favorite_current();
                        }
                    });
                }
            });
            ui.add_space(6.0);

            let pb = &snapshot.playback;
            if let Some(duration) = pb.duration_secs {
                let mut pos = self.seeking_value.unwrap_or(pb.position_secs).min(duration);
                let slider = egui::Slider::new(&mut pos, 0.0..=duration)
                    .show_value(false)
                    .trailing_fill(true);
                let response = ui.add_sized([ui.available_width(), 18.0], slider);
                if response.dragged() {
                    self.seeking_value = Some(pos);
                } else if response.drag_stopped() || response.changed() {
                    self.seeking_value = None;
                    self.player.seek(pos);
                }

                ui.horizontal(|ui| {
                    ui.label(RichText::new(format_time(pos)).size(11.0).color(TEXT_MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format_time(duration))
                                .size(11.0)
                                .color(TEXT_MUTED),
                        );
                    });
                });
            } else if pb.is_live() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("● LIVE").size(11.0).strong().color(ACCENT));
                    ui.label(
                        RichText::new(format_time(pb.position_secs))
                            .size(11.0)
                            .color(TEXT_MUTED),
                    );
                });
            } else {
                ui.label(
                    RichText::new("Aucune piste en cours")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(snapshot.has_previous, egui::Button::new("<<"))
                    .on_hover_text("Piste précédente")
                    .clicked()
                {
                    self.player.previous();
                }

                let play_label = match pb.status {
                    PlaybackStatus::Playing | PlaybackStatus::Buffering => "Pause",
                    PlaybackStatus::Loading => "Chargement...",
                    PlaybackStatus::Paused | PlaybackStatus::Idle => "Lecture",
                };
                if ui
                    .add_sized([86.0, 26.0], egui::Button::new(play_label))
                    .clicked()
                {
                    self.player.toggle_pause();
                }

                if ui
                    .add_enabled(snapshot.has_next, egui::Button::new(">>"))
                    .on_hover_text("Piste suivante")
                    .clicked()
                {
                    self.player.next();
                }

                if ui.button("Stop").clicked() {
                    self.player.stop();
                }

                let mut repeat = snapshot.repeat_one;
                if ui.toggle_value(&mut repeat, "Boucle").changed() {
                    self.player.set_repeat_one(repeat);
                }
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let mute_label = if pb.muted { "Muet" } else { "Son" };
                if ui.small_button(mute_label).clicked() {
                    self.player.toggle_mute();
                }

                let mut vol = pb.volume;
                let vol_resp = ui.add(
                    egui::Slider::new(&mut vol, 0.0..=100.0)
                        .show_value(false)
                        .trailing_fill(true),
                );
                if vol_resp.changed() {
                    self.player.set_volume(vol);
                }
                ui.label(
                    RichText::new(format!("{}%", vol.round() as u32))
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
            });
        });
    }

    fn render_lists(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        ui.horizontal(|ui| {
            let queue_label = format!("File d'attente ({})", snapshot.items.len());
            if ui
                .selectable_label(self.active_tab == ListTab::Queue, RichText::new(queue_label).strong())
                .clicked()
            {
                self.active_tab = ListTab::Queue;
            }

            let fav_label = format!("★ Favoris ({})", snapshot.favorites.len());
            if ui
                .selectable_label(
                    self.active_tab == ListTab::Favorites,
                    RichText::new(fav_label).strong(),
                )
                .clicked()
            {
                self.active_tab = ListTab::Favorites;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.active_tab == ListTab::Queue
                    && !snapshot.items.is_empty()
                    && ui.small_button("Vider").clicked()
                {
                    self.player.clear_queue();
                }
            });
        });
        ui.add_space(4.0);

        match self.active_tab {
            ListTab::Queue => self.render_queue_card(ui, snapshot),
            ListTab::Favorites => self.render_favorites_card(ui, snapshot),
        }
    }

    fn render_queue_card(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        card_frame().show(ui, |ui| {
            if snapshot.items.is_empty() {
                ui.label(
                    RichText::new("Colle un lien YouTube ci-dessus ou lance un favori.")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
                return;
            }

            egui::ScrollArea::vertical()
                .max_height(210.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, item) in snapshot.items.iter().enumerate() {
                        let is_current = snapshot.current_index == Some(idx);
                        let is_fav = snapshot.favorites.iter().any(|f| f.url == item.url);

                        ui.horizontal(|ui| {
                            let prefix = if is_current { ">" } else { " " };
                            let label_color = if is_current { ACCENT } else { Color32::LIGHT_GRAY };
                            let text = RichText::new(format!("{prefix} {}. {}", idx + 1, item.title))
                                .size(12.5)
                                .color(label_color);

                            if ui.selectable_label(is_current, text).clicked() {
                                self.player.select_index(idx);
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("x").on_hover_text("Retirer").clicked() {
                                        self.player.remove_at(idx);
                                    }
                                    let (star, color) =
                                        if is_fav { ("★", GOLD) } else { ("☆", TEXT_MUTED) };
                                    if ui
                                        .small_button(RichText::new(star).color(color))
                                        .on_hover_text("Ajouter / retirer des favoris")
                                        .clicked()
                                    {
                                        self.player.toggle_favorite_item(
                                            &item.url,
                                            &item.title,
                                            item.is_playlist,
                                        );
                                    }
                                },
                            );
                        });
                    }
                });
        });
    }

    fn render_favorites_card(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        card_frame().show(ui, |ui| {
            if snapshot.favorites.is_empty() {
                ui.label(
                    RichText::new(
                        "Aucun favori sauvegardé. Clique sur ☆ Favori sur une piste ou un live.",
                    )
                    .size(12.0)
                    .color(TEXT_MUTED),
                );
                return;
            }

            egui::ScrollArea::vertical()
                .max_height(210.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, fav) in snapshot.favorites.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let text = RichText::new(format!("★ {}", fav.title))
                                .size(12.5)
                                .color(Color32::LIGHT_GRAY);
                            if ui
                                .selectable_label(false, text)
                                .on_hover_text(&fav.url)
                                .clicked()
                            {
                                self.player.play_favorite(idx);
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("x").on_hover_text("Supprimer").clicked() {
                                        self.player.remove_favorite_at(idx);
                                    }
                                    if ui
                                        .small_button("+")
                                        .on_hover_text("Ajouter à la file d'attente")
                                        .clicked()
                                    {
                                        self.player.enqueue_favorite(idx);
                                    }
                                },
                            );
                        });
                    }
                });
        });
    }

    fn render_banners(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot) {
        if let Some(err) = &snapshot.last_error {
            Frame::new()
                .fill(Color32::from_rgb(72, 26, 26))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(err)
                                .size(11.5)
                                .color(Color32::from_rgb(255, 190, 190)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("OK").clicked() {
                                self.player.clear_error();
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        } else if let Some(notice) = &snapshot.status_notice {
            ui.label(RichText::new(notice).size(11.0).color(TEXT_MUTED));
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
}

impl eframe::App for MyTubeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.window_visible.store(false, Ordering::SeqCst);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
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

        let panel_frame = Frame::new()
            .fill(SURFACE_BG)
            .inner_margin(Margin::same(14));

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);

                self.render_header(ui, &snapshot);
                ui.add_space(6.0);
                self.render_banners(ui, &snapshot);
                self.render_url_bar(ui);
                ui.add_space(6.0);
                self.render_now_playing(ui, &snapshot);
                ui.add_space(8.0);
                self.render_lists(ui, &snapshot);
            });
    }

    fn on_exit(&mut self) {
        self.player.shutdown();
    }
}

fn card_frame() -> Frame {
    Frame::new()
        .fill(CARD_BG)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0, Color32::from_rgb(48, 48, 56)))
        .inner_margin(Margin::same(10))
}

fn status_badge(status: PlaybackStatus) -> (&'static str, Color32) {
    match status {
        PlaybackStatus::Idle => ("En veille", TEXT_MUTED),
        PlaybackStatus::Loading => ("Chargement...", Color32::from_rgb(245, 190, 75)),
        PlaybackStatus::Buffering => ("Mise en tampon...", Color32::from_rgb(245, 190, 75)),
        PlaybackStatus::Playing => ("En lecture", Color32::from_rgb(80, 210, 120)),
        PlaybackStatus::Paused => ("En pause", Color32::from_rgb(130, 180, 250)),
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
