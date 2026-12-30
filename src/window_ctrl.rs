use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;

#[cfg(target_os = "macos")]
pub fn hide_window(ctx: &egui::Context, visible_flag: &AtomicBool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    visible_flag.store(false, Ordering::SeqCst);
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));

    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.hide(None);
    } else {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }
}

#[cfg(target_os = "macos")]
pub fn show_window(ctx: &egui::Context, visible_flag: &AtomicBool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    visible_flag.store(true, Ordering::SeqCst);

    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.unhide(None);
        app.activate();
    }

    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

#[cfg(target_os = "macos")]
pub fn toggle_window(ctx: &egui::Context, visible_flag: &AtomicBool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let currently_hidden = MainThreadMarker::new()
        .map(|mtm| NSApplication::sharedApplication(mtm).isHidden())
        .unwrap_or_else(|| !visible_flag.load(Ordering::SeqCst));

    if currently_hidden {
        show_window(ctx, visible_flag);
    } else {
        hide_window(ctx, visible_flag);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn hide_window(ctx: &egui::Context, visible_flag: &AtomicBool) {
    visible_flag.store(false, Ordering::SeqCst);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
}

#[cfg(not(target_os = "macos"))]
pub fn show_window(ctx: &egui::Context, visible_flag: &AtomicBool) {
    visible_flag.store(true, Ordering::SeqCst);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

#[cfg(not(target_os = "macos"))]
pub fn toggle_window(ctx: &egui::Context, visible_flag: &AtomicBool) {
    if visible_flag.load(Ordering::SeqCst) {
        hide_window(ctx, visible_flag);
    } else {
        show_window(ctx, visible_flag);
    }
}
