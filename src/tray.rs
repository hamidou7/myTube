use thiserror::Error;
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug, Error)]
pub enum TrayError {
    #[error("failed to build tray menu: {0}")]
    Menu(#[from] tray_icon::menu::Error),
    #[error("failed to build tray icon image: {0}")]
    Icon(#[from] tray_icon::BadIcon),
    #[error("failed to initialize system tray: {0}")]
    Tray(#[from] tray_icon::Error),
}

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
    pub fn create() -> Result<Self, TrayError> {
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
    let samples = 4_u32;
    let inv_samples = 1.0 / (samples * samples) as f32;

    for y in 0..size {
        for x in 0..size {
            let mut r_acc = 0.0_f32;
            let mut g_acc = 0.0_f32;
            let mut b_acc = 0.0_f32;
            let mut a_acc = 0.0_f32;

            for sy in 0..samples {
                for sx in 0..samples {
                    let nx = (x as f32 + (sx as f32 + 0.5) / samples as f32) / size as f32;
                    let ny = (y as f32 + (sy as f32 + 0.5) / samples as f32) / size as f32;
                    let dist = ((nx - 0.5).powi(2) + (ny - 0.5).powi(2)).sqrt();
                    if dist <= 0.45 {
                        a_acc += 1.0;
                        if point_in_play_triangle(nx, ny) {
                            r_acc += 255.0;
                            g_acc += 255.0;
                            b_acc += 255.0;
                        } else {
                            r_acc += 232.0;
                            g_acc += 56.0;
                            b_acc += 52.0;
                        }
                    }
                }
            }

            let idx = ((y * size + x) * 4) as usize;
            let alpha = a_acc * inv_samples;
            if alpha > 0.0 {
                let inv_a = 1.0 / a_acc;
                data[idx] = (r_acc * inv_a).round().clamp(0.0, 255.0) as u8;
                data[idx + 1] = (g_acc * inv_a).round().clamp(0.0, 255.0) as u8;
                data[idx + 2] = (b_acc * inv_a).round().clamp(0.0, 255.0) as u8;
                data[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    (data, size, size)
}

fn point_in_play_triangle(nx: f32, ny: f32) -> bool {
    let (ax, ay) = (0.39_f32, 0.29_f32);
    let (bx, by) = (0.39_f32, 0.71_f32);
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
    fn generates_antialiased_rgba_buffer() {
        let (rgba, w, h) = generate_icon_rgba(32);
        assert_eq!(w, 32);
        assert_eq!(h, 32);
        assert_eq!(rgba.len(), 32 * 32 * 4);

        let center_idx = ((16 * 32 + 16) * 4) as usize;
        assert_eq!(&rgba[center_idx..center_idx + 4], &[255, 255, 255, 255]);
        assert_eq!(rgba[3], 0);
    }
}
