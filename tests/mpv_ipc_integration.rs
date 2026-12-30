use std::thread;
use std::time::Duration;

use mytube::mpv::protocol::PlaybackStatus;
use mytube::mpv::{AudioBackend, MpvController, check_ytdlp_available, find_executable};

#[test]
fn mpv_ipc_starts_accepts_commands_and_shuts_down_cleanly() {
    assert!(
        find_executable("mpv").is_some(),
        "mpv must be installed to run mpv_ipc_integration"
    );
    assert!(
        check_ytdlp_available(),
        "yt-dlp must be installed to run mpv_ipc_integration"
    );

    let controller = MpvController::start(None).expect("mpv should start and accept IPC");

    controller
        .set_volume(65.0)
        .expect("set_volume command should succeed");
    controller
        .set_mute(true)
        .expect("set_mute command should succeed");
    controller
        .set_mute(false)
        .expect("unmute command should succeed");

    thread::sleep(Duration::from_millis(150));

    let state = controller.snapshot();
    assert_eq!(state.status, PlaybackStatus::Idle);
    assert!((state.volume - 65.0).abs() < 1.0);
    assert!(!state.muted);

    controller.shutdown();
}
