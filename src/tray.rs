use anyhow::Result;
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleWindow,
    PasteAndPlay,
    PlayPause,
    Next,
    Stop,
    Quit,
}

#[derive(Clone)]
pub struct TrayMenuIds {
    toggle_window: MenuId,
    paste_and_play: MenuId,
    play_pause: MenuId,
    next: MenuId,
    stop: MenuId,
    quit: MenuId,
}

impl TrayMenuIds {
    pub fn resolve(&self, id: &MenuId) -> Option<TrayAction> {
        if id == &self.toggle_window {
            Some(TrayAction::ToggleWindow)
        } else if id == &self.paste_and_play {
            Some(TrayAction::PasteAndPlay)
        } else if id == &self.play_pause {
            Some(TrayAction::PlayPause)
        } else if id == &self.next {
            Some(TrayAction::Next)
        } else if id == &self.stop {
            Some(TrayAction::Stop)
        } else if id == &self.quit {
            Some(TrayAction::Quit)
        } else {
            None
        }
    }
}

pub struct TrayHandle {
    _tray: TrayIcon,
    pub ids: TrayMenuIds,
}

impl TrayHandle {
    pub fn create() -> Result<Self> {
        let menu = Menu::new();
        let toggle_window = MenuItem::new("Afficher / Masquer myTube", true, None);
        let paste_and_play = MenuItem::new("Coller et lire le lien", true, None);
        let play_pause = MenuItem::new("Lecture / Pause", true, None);
        let next = MenuItem::new("Piste suivante", true, None);
        let stop = MenuItem::new("Stop", true, None);
        let quit = MenuItem::new("Quitter myTube", true, None);

        menu.append(&toggle_window)?;
        menu.append(&paste_and_play)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&play_pause)?;
        menu.append(&next)?;
        menu.append(&stop)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;

        let ids = TrayMenuIds {
            toggle_window: toggle_window.id().clone(),
            paste_and_play: paste_and_play.id().clone(),
            play_pause: play_pause.id().clone(),
            next: next.id().clone(),
            stop: stop.id().clone(),
            quit: quit.id().clone(),
        };

        let (rgba, width, height) = generate_icon_rgba(32);
        let icon = Icon::from_rgba(rgba, width, height)?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("myTube — Radio YouTube")
            .with_icon(icon)
            .build()?;

        Ok(Self { _tray: tray, ids })
    }
}

pub fn generate_icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let mut data = vec![0_u8; (size * size * 4) as usize];
    let center = (size as f32 - 1.0) / 2.0;
    let radius = size as f32 * 0.44;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32;
            let fy = y as f32;
            let dx = fx - center;
            let dy = fy - center;
            let dist = (dx * dx + dy * dy).sqrt();

            let idx = ((y * size + x) * 4) as usize;
            if dist <= radius {
                let in_play = point_in_play_triangle(fx / size as f32, fy / size as f32);
                if in_play {
                    data[idx] = 255;
                    data[idx + 1] = 255;
                    data[idx + 2] = 255;
                    data[idx + 3] = 255;
                } else {
                    data[idx] = 232;
                    data[idx + 1] = 56;
                    data[idx + 2] = 52;
                    data[idx + 3] = 255;
                }
            }
        }
    }

    (data, size, size)
}

fn point_in_play_triangle(nx: f32, ny: f32) -> bool {
    let (ax, ay) = (0.40_f32, 0.30_f32);
    let (bx, by) = (0.40_f32, 0.70_f32);
    let (cx, cy) = (0.72_f32, 0.50_f32);

    let d1 = sign(nx, ny, ax, ay, bx, by);
    let d2 = sign(nx, ny, bx, by, cx, cy);
    let d3 = sign(nx, ny, cx, cy, ax, ay);

    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn sign(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    (px - x2) * (y1 - y2) - (x1 - x2) * (py - y2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_expected_rgba_buffer_dimensions() {
        let (rgba, w, h) = generate_icon_rgba(32);
        assert_eq!(w, 32);
        assert_eq!(h, 32);
        assert_eq!(rgba.len(), 32 * 32 * 4);

        let center_idx = ((16 * 32 + 16) * 4) as usize;
        assert_eq!(&rgba[center_idx..center_idx + 4], &[255, 255, 255, 255]);
        assert_eq!(rgba[3], 0);
    }
}
