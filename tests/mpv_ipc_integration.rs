//! Tests contre le vrai mpv : `mpv` et `yt-dlp` doivent être installés.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use mytube::mpv::{MpvController, check_ytdlp_available, find_executable};
use mytube::playback::{AudioBackend, BackendEvent, PlaybackStatus};

const SILENT: &[&str] = &["--ao=null", "--ytdl=no"];

fn start() -> MpvController {
    assert!(find_executable("mpv").is_some(), "mpv must be installed");
    MpvController::start_with_args(None, SILENT).expect("mpv should start and accept IPC")
}

fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn write_silence(path: &Path, millis: u32) {
    let rate = 8000_u32;
    let data_len = rate * millis / 1000 * 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + data_len).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * 2).to_le_bytes());
    wav.extend(2_u16.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(data_len.to_le_bytes());
    wav.resize(44 + data_len as usize, 0);
    fs::write(path, wav).unwrap();
}

#[test]
fn yt_dlp_is_detected() {
    assert!(check_ytdlp_available(), "yt-dlp must be installed");
}

#[test]
fn accepts_commands_while_idle_and_shuts_down() {
    let controller = start();
    // Laisse le lecteur se mettre en attente : c'est là qu'un pipe Windows
    // synchrone bloquerait l'écriture suivante.
    thread::sleep(Duration::from_millis(300));

    controller.set_volume(65.0).unwrap();
    controller.set_mute(true).unwrap();
    wait_for("volume and mute", || {
        let state = controller.snapshot();
        (state.volume - 65.0).abs() < 1.0 && state.muted
    });
    assert_eq!(controller.snapshot().status, PlaybackStatus::Idle);

    controller.shutdown();
}

#[test]
fn playlist_plays_every_track_then_finishes_once() {
    let dir = std::env::temp_dir().join(format!("mytube-it-playlist-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    write_silence(&dir.join("a.wav"), 400);
    write_silence(&dir.join("b.wav"), 400);
    let playlist = dir.join("list.m3u");
    fs::write(&playlist, "a.wav\nb.wav\n").unwrap();

    let controller = start();
    controller.load(&playlist.to_string_lossy()).unwrap();

    let mut events = Vec::new();
    wait_for("the end of the playlist", || {
        events.extend(controller.drain_events());
        events.contains(&BackendEvent::Finished)
    });
    thread::sleep(Duration::from_millis(300));
    events.extend(controller.drain_events());

    let loaded = events
        .iter()
        .filter(|e| matches!(e, BackendEvent::FileLoaded { .. }))
        .count();
    let finished = events
        .iter()
        .filter(|e| matches!(e, BackendEvent::Finished))
        .count();
    assert_eq!((loaded, finished), (2, 1), "{events:?}");

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn unreachable_url_reports_a_failure_without_a_title() {
    let controller = start();
    controller.load("http://127.0.0.1:1/watch?v=abc").unwrap();

    let mut events = Vec::new();
    wait_for("the failure", || {
        events.extend(controller.drain_events());
        events.iter().any(|e| matches!(e, BackendEvent::Failed(_)))
    });
    assert!(controller.snapshot().title.is_empty());
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, BackendEvent::TitleChanged(_)))
    );
}

fn is_running(pid: u32) -> bool {
    let output = if cfg!(windows) {
        Command::new("tasklist")
            .args(["/NH", "/FO", "CSV", "/FI", &format!("PID eq {pid}")])
            .output()
    } else {
        Command::new("ps")
            .args(["-o", "pid=", "-p", &pid.to_string()])
            .output()
    };
    let stdout = output.expect("process list should be available").stdout;
    String::from_utf8_lossy(&stdout).contains(&pid.to_string())
}

/// Joue le rôle de l'application dans `mpv_dies_with_a_killed_application`.
#[test]
#[ignore = "lancé par mpv_dies_with_a_killed_application"]
fn helper_application() {
    let controller = start();
    println!("\nMPV_PID={}", controller.process_id().unwrap());
    thread::sleep(Duration::from_secs(30));
}

#[test]
fn mpv_dies_with_a_killed_application() {
    let mut app = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "helper_application", "--nocapture"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = BufReader::new(app.stdout.take().unwrap())
        .lines()
        .map_while(Result::ok)
        .find_map(|line| line.strip_prefix("MPV_PID=")?.trim().parse::<u32>().ok())
        .expect("the helper should report the mpv pid");
    // Laisse mpv terminer son démarrage.
    thread::sleep(Duration::from_millis(500));
    assert!(is_running(pid));

    app.kill().unwrap();
    app.wait().unwrap();
    wait_for("mpv to exit", || !is_running(pid));
}
