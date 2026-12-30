pub mod ipc;
pub mod protocol;

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use crate::playback::{
    AudioBackend, BackendError, BackendEvent, DEFAULT_VOLUME, PlaybackState, RepaintCallback,
};

use self::ipc::{IpcEndpoint, IpcStream};
use self::protocol::{
    MpvMessage, OBSERVED_PROPERTIES, StateTracker, cmd_loadfile, cmd_observe_property,
    cmd_playlist_next, cmd_playlist_previous, cmd_quit, cmd_request_logs, cmd_seek_absolute,
    cmd_set_mute, cmd_set_pause, cmd_set_repeat, cmd_set_volume, cmd_stop, cmd_toggle_pause,
    parse_mpv_line,
};

pub struct MpvController {
    child: Mutex<Child>,
    writer: Mutex<IpcStream>,
    endpoint: IpcEndpoint,
    tracker: Arc<Mutex<StateTracker>>,
    events_rx: Mutex<mpsc::Receiver<BackendEvent>>,
    shutting_down: Arc<AtomicBool>,
}

impl MpvController {
    pub fn start(on_change: Option<RepaintCallback>) -> Result<Self, BackendError> {
        Self::start_with_args(on_change, &[])
    }

    pub fn start_with_args(
        on_change: Option<RepaintCallback>,
        extra_args: &[&str],
    ) -> Result<Self, BackendError> {
        let mpv_bin = find_executable("mpv").ok_or(BackendError::NotFound)?;
        let ytdlp_bin = find_executable("yt-dlp");
        let endpoint = IpcEndpoint::unique();

        let mut command = Command::new(&mpv_bin);
        command
            .arg("--no-video")
            .arg("--no-terminal")
            .arg("--idle=yes")
            .arg("--force-window=no")
            .arg("--keep-open=no")
            .arg("--ytdl=yes")
            .arg("--ytdl-format=bestaudio/best")
            .arg(format!("--volume={DEFAULT_VOLUME}"))
            .arg(format!("--input-ipc-server={}", endpoint.mpv_arg()))
            .args(extra_args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        if let Some(ytdlp) = &ytdlp_bin {
            command.arg(format!(
                "--script-opts=ytdl_hook-ytdl_path={}",
                ytdlp.to_string_lossy()
            ));
        }

        if let Some(augmented_path) = augmented_path_env() {
            command.env("PATH", augmented_path);
        }

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = command.spawn()?;
        let stream = wait_for_ipc(&endpoint, &mut child, Duration::from_secs(4))?;
        let reader_stream = stream.try_clone()?;

        let tracker = Arc::new(Mutex::new(StateTracker::default()));
        let shutting_down = Arc::new(AtomicBool::new(false));
        let (events_tx, events_rx) = mpsc::channel();

        let mut writer = stream;
        let mut setup = cmd_request_logs();
        for &(id, name) in OBSERVED_PROPERTIES {
            setup.push_str(&cmd_observe_property(id, name));
        }
        if let Err(err) = writer.write_all(setup.as_bytes()) {
            let _ = child.kill();
            let _ = child.wait();
            endpoint.cleanup();
            return Err(BackendError::WriteFailed(err.to_string()));
        }

        spawn_reader_thread(
            reader_stream,
            Arc::clone(&tracker),
            Arc::clone(&shutting_down),
            events_tx,
            on_change,
        );

        Ok(Self {
            child: Mutex::new(child),
            writer: Mutex::new(writer),
            endpoint,
            tracker,
            events_rx: Mutex::new(events_rx),
            shutting_down,
        })
    }

    fn send_raw(&self, payload: &str) -> Result<(), BackendError> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| BackendError::WriteFailed("IPC writer lock poisoned".to_owned()))?;
        writer
            .write_all(payload.as_bytes())
            .and_then(|()| writer.flush())
            .map_err(|e| BackendError::WriteFailed(e.to_string()))
    }
}

impl AudioBackend for MpvController {
    fn snapshot(&self) -> PlaybackState {
        self.tracker
            .lock()
            .map(|guard| guard.state.clone())
            .unwrap_or_default()
    }

    fn drain_events(&self) -> Vec<BackendEvent> {
        let mut drained = Vec::new();
        if let Ok(rx) = self.events_rx.lock() {
            while let Ok(ev) = rx.try_recv() {
                drained.push(ev);
            }
        }
        drained
    }

    fn load(&self, url: &str) -> Result<(), BackendError> {
        self.send_raw(&cmd_loadfile(url))
    }

    fn set_pause(&self, paused: bool) -> Result<(), BackendError> {
        self.send_raw(&cmd_set_pause(paused))
    }

    fn toggle_pause(&self) -> Result<(), BackendError> {
        self.send_raw(&cmd_toggle_pause())
    }

    fn stop(&self) -> Result<(), BackendError> {
        self.send_raw(&cmd_stop())
    }

    fn seek(&self, seconds: f64) -> Result<(), BackendError> {
        self.send_raw(&cmd_seek_absolute(seconds))
    }

    fn set_volume(&self, volume: f64) -> Result<(), BackendError> {
        self.send_raw(&cmd_set_volume(volume))
    }

    fn set_mute(&self, muted: bool) -> Result<(), BackendError> {
        self.send_raw(&cmd_set_mute(muted))
    }

    fn set_repeat(&self, repeat: bool) -> Result<(), BackendError> {
        self.send_raw(&cmd_set_repeat(repeat))
    }

    fn playlist_next(&self) -> Result<(), BackendError> {
        self.send_raw(&cmd_playlist_next())
    }

    fn playlist_previous(&self) -> Result<(), BackendError> {
        self.send_raw(&cmd_playlist_previous())
    }

    fn shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        let _ = self.send_raw(&cmd_quit());
        if let Ok(mut child) = self.child.lock() {
            let deadline = Instant::now() + Duration::from_millis(400);
            while Instant::now() < deadline {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        self.endpoint.cleanup();
    }
}

impl Drop for MpvController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn check_ytdlp_available() -> bool {
    find_executable("yt-dlp").is_some()
}

pub fn find_executable(name: &str) -> Option<PathBuf> {
    let exe_name = if cfg!(windows) && !name.ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };

    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join(&exe_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    for extra_dir in extra_search_dirs() {
        let candidate = extra_dir.join(&exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

fn extra_search_dirs() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/opt/local/bin"),
        ]
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

fn augmented_path_env() -> Option<OsString> {
    let extras = extra_search_dirs();
    if extras.is_empty() {
        return None;
    }
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for extra in extras {
        if !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    std::env::join_paths(dirs).ok()
}

fn wait_for_ipc(
    endpoint: &IpcEndpoint,
    child: &mut Child,
    timeout: Duration,
) -> Result<IpcStream, BackendError> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            endpoint.cleanup();
            return Err(BackendError::ExitedEarly);
        }
        if let Ok(stream) = endpoint.connect() {
            return Ok(stream);
        }
        thread::sleep(Duration::from_millis(40));
    }
    let _ = child.kill();
    let _ = child.wait();
    endpoint.cleanup();
    Err(BackendError::ConnectTimeout)
}

fn spawn_reader_thread(
    stream: IpcStream,
    tracker: Arc<Mutex<StateTracker>>,
    shutting_down: Arc<AtomicBool>,
    events_tx: mpsc::Sender<BackendEvent>,
    on_change: Option<RepaintCallback>,
) {
    thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    if !shutting_down.load(Ordering::SeqCst) {
                        let _ = events_tx.send(BackendEvent::Disconnected);
                        if let Some(cb) = &on_change {
                            cb();
                        }
                    }
                    break;
                }
                Ok(_) => {
                    let Some(msg) = parse_mpv_line(&line) else {
                        continue;
                    };
                    if let MpvMessage::Log {
                        prefix,
                        level,
                        text,
                    } = &msg
                    {
                        log::warn!("mpv {level} [{prefix}] {text}");
                    }

                    let Ok(mut guard) = tracker.lock() else {
                        break;
                    };
                    let before = guard.state.clone();
                    let event = guard.apply(msg);
                    let changed = is_visible_change(&before, &guard.state);
                    drop(guard);

                    let notify = changed || event.is_some();
                    if let Some(ev) = event {
                        let _ = events_tx.send(ev);
                    }
                    if notify && let Some(cb) = &on_change {
                        cb();
                    }
                }
            }
        }
    });
}

/// mpv publie `time-pos` une dizaine de fois par seconde ; l'affichage n'a
/// besoin d'être réveillé que lorsque la seconde affichée change.
fn is_visible_change(before: &PlaybackState, after: &PlaybackState) -> bool {
    if before.position_secs.floor() != after.position_secs.floor() {
        return true;
    }
    let same_position = PlaybackState {
        position_secs: after.position_secs,
        ..before.clone()
    };
    same_position != *after
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_second_progress_does_not_wake_the_ui() {
        let at = |position_secs| PlaybackState {
            position_secs,
            ..Default::default()
        };
        assert!(!is_visible_change(&at(1.1), &at(1.9)));
        assert!(is_visible_change(&at(1.9), &at(2.0)));
        let muted = PlaybackState {
            muted: true,
            ..at(1.1)
        };
        assert!(is_visible_change(&at(1.1), &muted));
    }
}
