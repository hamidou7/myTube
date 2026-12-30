mod list_panel;
mod player_card;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, RichText, Sense,
    Stroke, Vec2,
};

use crate::playback::PlaybackStatus;
use crate::player::{PlayerService, UiSnapshot};
use crate::theme::ThemePalette;
use crate::tray::TrayHandle;
use crate::widgets::{IconButton, IconKind, app_badge, ghost_button};
use crate::window_ctrl;

use self::list_panel::{ListTab, initial_tab, render_lists};
use self::player_card::render_now_playing;

#[derive(Debug, Clone, Copy)]
enum UrlAction {
    PlayNow,
    Enqueue,
    AddFavorite,
}

pub struct MyTubeApp {
    player: Arc<PlayerService>,
    _tray: Option<TrayHandle>,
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
        window_visible: Arc<AtomicBool>,
        quitting: Arc<AtomicBool>,
    ) -> Self {
        let has_favorites = !player.snapshot().favorites.is_empty();
        Self {
            player,
            _tray: tray,
            url_input: String::new(),
            window_visible,
            quitting,
            seeking_value: None,
            active_tab: initial_tab(has_favorites),
        }
    }

    fn render_header(&mut self, ui: &mut egui::Ui, snapshot: &UiSnapshot, p: &ThemePalette) {
        centered_row(ui, 28.0, |ui| {
            app_badge(ui, 24.0, p);
            ui.add_space(2.0);
            ui.label(
                RichText::new("myTube")
                    .size(17.0)
                    .strong()
                    .color(p.text_primary),
            );

            let (dot_color, status_text) = status_indicator(snapshot.playback.status, p);
            ui.add_space(4.0);
            Frame::new()
                .fill(p.control_bg)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(8, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                        ui.painter()
                            .circle_filled(dot_rect.center(), 3.2, dot_color);
                        ui.label(
                            RichText::new(status_text)
                                .size(11.0)
                                .color(p.text_secondary),
                        );
                    });
                });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, "Quitter", p.text_secondary)
                    .on_hover_text("Arrêter la radio et fermer myTube")
                    .clicked()
                {
                    self.quitting.store(true, Ordering::SeqCst);
                    self.player.shutdown();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }

                if ghost_button(ui, "Masquer", p.text_secondary)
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

            centered_row(ui, 30.0, |ui| {
                let paste_w = 30.0;
                let input_w =
                    (ui.available_width() - paste_w - ui.spacing().item_spacing.x).max(120.0);

                let input_resp = ui.add_sized(
                    [input_w, 30.0],
                    egui::TextEdit::singleline(&mut self.url_input)
                        .hint_text("Coller un lien YouTube (vidéo, live, playlist)...")
                        .margin(Margin::symmetric(10, 6)),
                );

                let enter_pressed =
                    input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter_pressed && has_text {
                    self.submit_url(UrlAction::PlayNow);
                }

                if IconButton::new(
                    IconKind::Clipboard,
                    "Coller et lire le lien du presse-papiers",
                )
                .show(ui, p)
                .clicked()
                {
                    self.player.paste_and_play();
                }
            });

            // Sans lien saisi, la carte reste sur une ligne et laisse la place aux stations.
            if !has_text {
                return;
            }
            ui.add_space(7.0);
            ui.horizontal(|ui| {
                let play_btn =
                    egui::Button::new(RichText::new("Lire").strong().color(Color32::WHITE))
                        .fill(p.accent)
                        .corner_radius(CornerRadius::same(7));
                if ui
                    .add(play_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.submit_url(UrlAction::PlayNow);
                }

                let sec_btn = |label: &str| {
                    egui::Button::new(RichText::new(label).size(12.0).color(p.text_primary))
                        .fill(p.control_bg)
                        .corner_radius(CornerRadius::same(7))
                };

                if ui
                    .add(sec_btn("+ File"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.submit_url(UrlAction::Enqueue);
                }

                if ui
                    .add(sec_btn("+ Favori"))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    self.submit_url(UrlAction::AddFavorite);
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
                    ui.horizontal_top(|ui| {
                        let close_w = 22.0 + ui.spacing().item_spacing.x;
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - close_w).max(80.0));
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(RichText::new(err).size(11.5).color(p.error_text))
                                    .wrap(),
                            );
                        });
                        if IconButton::new(IconKind::Close, "Fermer le message")
                            .size(22.0)
                            .color(p.error_text)
                            .show(ui, p)
                            .clicked()
                        {
                            self.player.clear_error();
                        }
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

    /// Espace : lecture / pause. ⌘ ou Ctrl + flèches : piste précédente / suivante.
    /// Inactif dès qu'un widget a le focus, pour ne pas gêner la saisie.
    fn handle_shortcuts(&self, ctx: &egui::Context, snapshot: &UiSnapshot) {
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let (toggle, next, previous) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::Space),
                i.consume_key(Modifiers::COMMAND, Key::ArrowRight),
                i.consume_key(Modifiers::COMMAND, Key::ArrowLeft),
            )
        });
        if toggle {
            self.player.toggle_pause();
        }
        if next && snapshot.has_next {
            self.player.next();
        }
        if previous && snapshot.has_previous {
            self.player.previous();
        }
    }

    fn submit_url(&mut self, action: UrlAction) {
        let raw = self.url_input.trim().to_owned();
        if raw.is_empty() {
            return;
        }
        let result = match action {
            UrlAction::PlayNow => self.player.play_url_now(&raw),
            UrlAction::Enqueue => self.player.enqueue_url(&raw),
            UrlAction::AddFavorite => self.player.add_favorite_url(&raw),
        };
        match result {
            Ok(_) => {
                self.url_input.clear();
                if matches!(action, UrlAction::AddFavorite) {
                    self.active_tab = ListTab::Favorites;
                }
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

        let snapshot = self.player.snapshot();
        self.handle_shortcuts(&ctx, &snapshot);

        if matches!(
            snapshot.playback.status,
            PlaybackStatus::Playing | PlaybackStatus::Loading | PlaybackStatus::Buffering
        ) {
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
                render_now_playing(
                    ui,
                    &self.player,
                    &snapshot,
                    &mut self.seeking_value,
                    &palette,
                );
                self.render_url_bar(ui, &palette);
                render_lists(ui, &self.player, &snapshot, &mut self.active_tab, &palette);
            });
    }

    fn on_exit(&mut self) {
        self.player.shutdown();
    }
}

/// Ligne de hauteur fixe : `ui.horizontal` centre chaque élément sur la hauteur
/// atteinte jusque-là, ce qui décale les premiers quand un suivant est plus haut.
pub(crate) fn centered_row(ui: &mut egui::Ui, height: f32, content: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), height),
        Layout::left_to_right(Align::Center),
        content,
    );
}

pub(crate) fn card_frame(p: &ThemePalette) -> Frame {
    Frame::new()
        .fill(p.card_bg)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0, p.card_border))
        .inner_margin(Margin::same(12))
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
