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

use thiserror::Error;

use self::ipc::{IpcEndpoint, IpcStream};
use self::protocol::{
    MpvEvent, OBSERVED_PROPERTIES, PlaybackState, apply_mpv_message, cmd_loadfile,
    cmd_observe_property, cmd_quit, cmd_seek_absolute, cmd_set_mute, cmd_set_pause,
    cmd_set_volume, cmd_stop, cmd_toggle_pause, parse_mpv_line,
};

#[derive(Debug, Error)]
pub enum MpvError {
    #[error("mpv executable was not found in PATH")]
    MpvNotFound,
    #[error("failed to launch mpv: {0}")]
    SpawnFailed(#[from] std::io::Error),
    #[error("mpv exited immediately before IPC became ready")]
    ExitedEarly,
    #[error("timed out waiting for mpv IPC connection")]
    IpcTimeout,
    #[error("failed to write command to mpv IPC: {0}")]
    WriteFailed(String),
}

pub type RepaintCallback = Arc<dyn Fn() + Send + Sync>;

pub trait AudioBackend: Send + Sync {
    fn snapshot(&self) -> PlaybackState;
    fn drain_events(&self) -> Vec<MpvEvent>;
    fn load(&self, url: &str) -> Result<(), MpvError>;
    fn set_pause(&self, paused: bool) -> Result<(), MpvError>;
    fn toggle_pause(&self) -> Result<(), MpvError>;
    fn stop(&self) -> Result<(), MpvError>;
    fn seek(&self, seconds: f64) -> Result<(), MpvError>;
    fn set_volume(&self, volume: f64) -> Result<(), MpvError>;
    fn set_mute(&self, muted: bool) -> Result<(), MpvError>;
    fn shutdown(&self);
}

pub struct MpvController {
    child: Mutex<Child>,
    writer: Mutex<IpcStream>,
    endpoint: IpcEndpoint,
    state: Arc<Mutex<PlaybackState>>,
    events_rx: Mutex<mpsc::Receiver<MpvEvent>>,
    shutting_down: Arc<AtomicBool>,
}

impl MpvController {
    pub fn start(on_change: Option<RepaintCallback>) -> Result<Self, MpvError> {
        let mpv_bin = find_executable("mpv").ok_or(MpvError::MpvNotFound)?;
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
            .arg("--volume=80")
            .arg(format!("--input-ipc-server={}", endpoint.mpv_arg()))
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

        let state = Arc::new(Mutex::new(PlaybackState::default()));
        let shutting_down = Arc::new(AtomicBool::new(false));
        let (events_tx, events_rx) = mpsc::channel();

        let mut writer = stream;
        for &(id, name) in OBSERVED_PROPERTIES {
            let cmd = cmd_observe_property(id, name);
            writer
                .write_all(cmd.as_bytes())
                .map_err(|e| MpvError::WriteFailed(e.to_string()))?;
        }
        writer
            .flush()
            .map_err(|e| MpvError::WriteFailed(e.to_string()))?;

        spawn_reader_thread(
            reader_stream,
            Arc::clone(&state),
            Arc::clone(&shutting_down),
            events_tx,
            on_change,
        );

        Ok(Self {
            child: Mutex::new(child),
            writer: Mutex::new(writer),
            endpoint,
            state,
            events_rx: Mutex::new(events_rx),
            shutting_down,
        })
    }

    fn send_raw(&self, payload: &str) -> Result<(), MpvError> {
        let mut writer = self
            .writer
            .lock()
            .map_err(|_| MpvError::WriteFailed("IPC writer lock poisoned".to_owned()))?;
        writer
            .write_all(payload.as_bytes())
            .and_then(|()| writer.flush())
            .map_err(|e| MpvError::WriteFailed(e.to_string()))
    }
}

impl AudioBackend for MpvController {
    fn snapshot(&self) -> PlaybackState {
        self.state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn drain_events(&self) -> Vec<MpvEvent> {
        let mut drained = Vec::new();
        if let Ok(rx) = self.events_rx.lock() {
            while let Ok(ev) = rx.try_recv() {
                drained.push(ev);
            }
        }
        drained
    }

    fn load(&self, url: &str) -> Result<(), MpvError> {
        self.send_raw(&cmd_loadfile(url))
    }

    fn set_pause(&self, paused: bool) -> Result<(), MpvError> {
        self.send_raw(&cmd_set_pause(paused))
    }

    fn toggle_pause(&self) -> Result<(), MpvError> {
        self.send_raw(&cmd_toggle_pause())
    }

    fn stop(&self) -> Result<(), MpvError> {
        self.send_raw(&cmd_stop())
    }

    fn seek(&self, seconds: f64) -> Result<(), MpvError> {
        self.send_raw(&cmd_seek_absolute(seconds))
    }

    fn set_volume(&self, volume: f64) -> Result<(), MpvError> {
        self.send_raw(&cmd_set_volume(volume))
    }

    fn set_mute(&self, muted: bool) -> Result<(), MpvError> {
        self.send_raw(&cmd_set_mute(muted))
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
) -> Result<IpcStream, MpvError> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            endpoint.cleanup();
            return Err(MpvError::ExitedEarly);
        }
        if let Ok(stream) = endpoint.connect() {
            return Ok(stream);
        }
        thread::sleep(Duration::from_millis(40));
    }
    let _ = child.kill();
    let _ = child.wait();
    endpoint.cleanup();
    Err(MpvError::IpcTimeout)
}

fn spawn_reader_thread(
    stream: IpcStream,
    state: Arc<Mutex<PlaybackState>>,
    shutting_down: Arc<AtomicBool>,
    events_tx: mpsc::Sender<MpvEvent>,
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
                        let _ = events_tx.send(MpvEvent::Disconnected);
                        if let Some(cb) = &on_change {
                            cb();
                        }
                    }
                    break;
                }
                Ok(_) => {
                    if let Some(msg) = parse_mpv_line(&line) {
                        let maybe_event = state
                            .lock()
                            .ok()
                            .and_then(|mut s| apply_mpv_message(&mut s, msg));
                        if let Some(ev) = maybe_event {
                            let _ = events_tx.send(ev);
                        }
                        if let Some(cb) = &on_change {
                            cb();
                        }
                    }
                }
            }
        }
    });
}
