use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Role, Sense, Stroke,
    UiBuilder, Vec2, WidgetInfo,
};

use crate::player::{PlayerService, UiSnapshot};
use crate::theme::ThemePalette;
use crate::widgets::{IconButton, IconKind, draw_icon, ghost_button, paint_focus_ring};

use super::card_frame;
use super::player_card::favorite_icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListTab {
    Queue,
    Favorites,
}

pub fn initial_tab(has_favorites: bool) -> ListTab {
    if has_favorites {
        ListTab::Favorites
    } else {
        ListTab::Queue
    }
}

pub fn render_lists(
    ui: &mut egui::Ui,
    player: &PlayerService,
    snapshot: &UiSnapshot,
    active_tab: &mut ListTab,
    p: &ThemePalette,
) {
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
                    *active_tab == ListTab::Queue,
                    p,
                )
                .clicked()
                {
                    *active_tab = ListTab::Queue;
                }
                if segment_tab(
                    ui,
                    &format!("Favoris ({})", snapshot.favorites.len()),
                    *active_tab == ListTab::Favorites,
                    p,
                )
                .clicked()
                {
                    *active_tab = ListTab::Favorites;
                }
            });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if *active_tab == ListTab::Queue
                && !snapshot.items.is_empty()
                && ghost_button(ui, "Vider", p.text_muted).clicked()
            {
                player.clear_queue();
            }
        });
    });

    ui.add_space(6.0);

    match *active_tab {
        ListTab::Queue => render_queue_card(ui, player, snapshot, p),
        ListTab::Favorites => render_favorites_card(ui, player, snapshot, p),
    }
}

fn render_queue_card(
    ui: &mut egui::Ui,
    player: &PlayerService,
    snapshot: &UiSnapshot,
    p: &ThemePalette,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if snapshot.items.is_empty() {
            render_empty_state(
                ui,
                "La file d'attente est vide",
                "Colle un lien ci-dessus ou lance un de tes favoris.",
                p,
            );
            return;
        }

        let list_h = (ui.available_height() - 4.0).max(110.0);
        egui::ScrollArea::vertical()
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (idx, item) in snapshot.items.iter().enumerate() {
                    let is_current = snapshot.current_index == Some(idx);
                    let is_fav = snapshot.favorites.iter().any(|f| f.url == item.url);
                    let star = favorite_icon(is_fav, p);

                    let row = MediaRowSpec {
                        title: &item.title,
                        hover_text: &item.title,
                        highlighted: is_current,
                        leading: if is_current {
                            RowLeading::ActiveBar
                        } else {
                            RowLeading::None
                        },
                        primary_action: star,
                        remove_tooltip: "Retirer de la file",
                    };

                    match render_media_row(ui, &row, p) {
                        RowClick::Select => player.select_index(idx),
                        RowClick::PrimaryAction => {
                            player.toggle_favorite_item(&item.url, &item.title, item.is_playlist);
                        }
                        RowClick::Remove => player.remove_at(idx),
                        RowClick::None => {}
                    }
                }
            });
    });
}

fn render_favorites_card(
    ui: &mut egui::Ui,
    player: &PlayerService,
    snapshot: &UiSnapshot,
    p: &ThemePalette,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if snapshot.favorites.is_empty() {
            render_empty_state(
                ui,
                "Aucune station favorite",
                "Clique sur + Favori ou l'étoile pour enregistrer un lien.",
                p,
            );
            return;
        }

        let current_url = snapshot
            .current_index
            .and_then(|idx| snapshot.items.get(idx))
            .map(|i| i.url.as_str());

        let list_h = (ui.available_height() - 4.0).max(110.0);
        egui::ScrollArea::vertical()
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (idx, fav) in snapshot.favorites.iter().enumerate() {
                    let is_playing =
                        !snapshot.playback.idle && current_url == Some(fav.url.as_str());
                    let tooltip = format!("Cliquer pour lire\n{}", fav.url);

                    let row = MediaRowSpec {
                        title: &fav.title,
                        hover_text: &tooltip,
                        highlighted: is_playing,
                        leading: RowLeading::Star,
                        primary_action: (
                            IconKind::Plus,
                            p.text_secondary,
                            "Ajouter à la file d'attente",
                        ),
                        remove_tooltip: "Supprimer des favoris",
                    };

                    match render_media_row(ui, &row, p) {
                        RowClick::Select => player.play_favorite(idx),
                        RowClick::PrimaryAction => player.enqueue_favorite(idx),
                        RowClick::Remove => player.remove_favorite_at(idx),
                        RowClick::None => {}
                    }
                }
            });
    });
}

enum RowLeading {
    None,
    ActiveBar,
    Star,
}

enum RowClick {
    None,
    Select,
    PrimaryAction,
    Remove,
}

struct MediaRowSpec<'a> {
    title: &'a str,
    hover_text: &'a str,
    highlighted: bool,
    leading: RowLeading,
    primary_action: (IconKind, Color32, &'a str),
    remove_tooltip: &'a str,
}

fn render_media_row(ui: &mut egui::Ui, spec: &MediaRowSpec<'_>, p: &ThemePalette) -> RowClick {
    let size = Vec2::new(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, spec.highlighted, spec.title));
    let mut click = if response.clicked() {
        RowClick::Select
    } else {
        RowClick::None
    };
    if !ui.is_rect_visible(rect) {
        return click;
    }

    let radius = CornerRadius::same(7);
    // `contains_pointer` reste vrai au-dessus des boutons de la ligne.
    let row_bg = if spec.highlighted {
        p.row_active
    } else if response.contains_pointer() {
        p.row_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, radius, row_bg);
    paint_focus_ring(ui, rect.shrink(2.0), radius, &response, p);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(spec.hover_text);

    // `new_child` ne réserve pas d'espace : la ligne a déjà le sien.
    let mut content = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(8.0, 4.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut content;

    match spec.leading {
        RowLeading::None => {}
        RowLeading::ActiveBar => {
            let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 16.0), Sense::hover());
            ui.painter()
                .rect_filled(bar, CornerRadius::same(2), p.accent);
        }
        RowLeading::Star => {
            let (star, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            draw_icon(ui.painter(), star, IconKind::StarFilled, p.gold);
        }
    }

    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if IconButton::new(IconKind::Close, spec.remove_tooltip)
            .size(24.0)
            .color(p.text_muted)
            .show(ui, p)
            .clicked()
        {
            click = RowClick::Remove;
        }
        let (kind, color, label) = spec.primary_action;
        if IconButton::new(kind, label)
            .size(24.0)
            .color(color)
            .show(ui, p)
            .clicked()
        {
            click = RowClick::PrimaryAction;
        }

        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let color = if spec.highlighted {
                p.accent_text
            } else {
                p.text_primary
            };
            ui.add(
                egui::Label::new(RichText::new(spec.title).size(12.5).color(color))
                    .truncate()
                    .selectable(false),
            );
        });
    });

    click
}

fn render_empty_state(ui: &mut egui::Ui, title: &str, subtitle: &str, p: &ThemePalette) {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        ui.label(
            RichText::new(title)
                .size(13.0)
                .strong()
                .color(p.text_secondary),
        );
        ui.label(RichText::new(subtitle).size(11.5).color(p.text_muted));
        ui.add_space(18.0);
    });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_on_favorites_tab_when_saved_favorites_exist() {
        assert_eq!(initial_tab(true), ListTab::Favorites);
        assert_eq!(initial_tab(false), ListTab::Queue);
    }
}
