#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;
use mytube::media_keys::MediaKeysBridge;
use mytube::mpv::RepaintCallback;
use mytube::player::PlayerService;
use mytube::tray::{TrayAction, TrayHandle, generate_icon_rgba};
use mytube::ui::MyTubeApp;
use tray_icon::menu::MenuEvent;

fn main() -> eframe::Result {
    let (rgba, width, height) = generate_icon_rgba(64);
    let app_icon = egui::IconData {
        rgba,
        width,
        height,
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("myTube")
            .with_inner_size([430.0, 520.0])
            .with_min_inner_size([360.0, 420.0])
            .with_icon(Arc::new(app_icon)),
        ..Default::default()
    };

    eframe::run_native(
        "myTube",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            cc.egui_ctx.set_visuals(mytube::ui::dark_visuals());

            let ctx_for_repaint = cc.egui_ctx.clone();
            let repaint: RepaintCallback = Arc::new(move || {
                ctx_for_repaint.request_repaint();
            });

            let player = PlayerService::new(repaint);
            let window_visible = Arc::new(AtomicBool::new(true));
            let quitting = Arc::new(AtomicBool::new(false));

            let tray = TrayHandle::create().ok();
            if let Some(tray_handle) = &tray {
                let ids = tray_handle.ids.clone();
                let player_for_menu = Arc::clone(&player);
                let visible_for_menu = Arc::clone(&window_visible);
                let quitting_for_menu = Arc::clone(&quitting);
                let ctx_for_menu = cc.egui_ctx.clone();

                MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
                    let Some(action) = ids.resolve(event.id()) else {
                        return;
                    };
                    match action {
                        TrayAction::ToggleWindow => {
                            let next_visible = !visible_for_menu.load(Ordering::SeqCst);
                            visible_for_menu.store(next_visible, Ordering::SeqCst);
                            ctx_for_menu
                                .send_viewport_cmd(egui::ViewportCommand::Visible(next_visible));
                            if next_visible {
                                ctx_for_menu.send_viewport_cmd(egui::ViewportCommand::Focus);
                            }
                            ctx_for_menu.request_repaint();
                        }
                        TrayAction::PasteAndPlay => {
                            let _ = player_for_menu.paste_and_play();
                        }
                        TrayAction::PlayPause => {
                            player_for_menu.toggle_pause();
                        }
                        TrayAction::Next => {
                            player_for_menu.next();
                        }
                        TrayAction::Stop => {
                            player_for_menu.stop();
                        }
                        TrayAction::Quit => {
                            quitting_for_menu.store(true, Ordering::SeqCst);
                            player_for_menu.shutdown();
                            ctx_for_menu.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                })));
            }

            let hwnd = extract_windows_hwnd(cc);
            let media_keys = MediaKeysBridge::init(Arc::clone(&player), hwnd);

            Ok(Box::new(MyTubeApp::new(
                player,
                tray,
                media_keys,
                window_visible,
                quitting,
            )))
        }),
    )
}

#[cfg(target_os = "windows")]
fn extract_windows_hwnd(cc: &eframe::CreationContext<'_>) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    }
}

#[cfg(not(target_os = "windows"))]
fn extract_windows_hwnd(_cc: &eframe::CreationContext<'_>) -> Option<*mut std::ffi::c_void> {
    None
}
