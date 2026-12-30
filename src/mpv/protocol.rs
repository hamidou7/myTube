use serde_json::{Value, json};

pub const PROP_PAUSE: u64 = 1;
pub const PROP_TIME_POS: u64 = 2;
pub const PROP_DURATION: u64 = 3;
pub const PROP_VOLUME: u64 = 4;
pub const PROP_MUTE: u64 = 5;
pub const PROP_MEDIA_TITLE: u64 = 6;
pub const PROP_IDLE_ACTIVE: u64 = 7;
pub const PROP_PAUSED_FOR_CACHE: u64 = 8;

pub const OBSERVED_PROPERTIES: &[(u64, &str)] = &[
    (PROP_PAUSE, "pause"),
    (PROP_TIME_POS, "time-pos"),
    (PROP_DURATION, "duration"),
    (PROP_VOLUME, "volume"),
    (PROP_MUTE, "mute"),
    (PROP_MEDIA_TITLE, "media-title"),
    (PROP_IDLE_ACTIVE, "idle-active"),
    (PROP_PAUSED_FOR_CACHE, "paused-for-cache"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    #[default]
    Idle,
    Loading,
    Playing,
    Paused,
    Buffering,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackState {
    pub status: PlaybackStatus,
    pub title: String,
    pub position_secs: f64,
    pub duration_secs: Option<f64>,
    pub volume: f64,
    pub muted: bool,
    pub paused: bool,
    pub buffering: bool,
    pub idle: bool,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Idle,
            title: String::new(),
            position_secs: 0.0,
            duration_secs: None,
            volume: 80.0,
            muted: false,
            paused: false,
            buffering: false,
            idle: true,
        }
    }
}

impl PlaybackState {
    pub fn refresh_status(&mut self) {
        if self.idle {
            self.status = PlaybackStatus::Idle;
        } else if self.buffering {
            self.status = PlaybackStatus::Buffering;
        } else if self.paused {
            self.status = PlaybackStatus::Paused;
        } else {
            self.status = PlaybackStatus::Playing;
        }
    }

    pub fn is_live(&self) -> bool {
        !self.idle && self.duration_secs.is_none_or(|d| d <= 0.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MpvMessage {
    PropertyChanged {
        id: u64,
        data: Option<Value>,
    },
    StartFile,
    FileLoaded,
    EndFile {
        reason: String,
        file_error: Option<String>,
    },
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MpvEvent {
    FileStarted,
    TrackFinished,
    TitleChanged(String),
    PlaybackError(String),
    Disconnected,
}

pub fn cmd_observe_property(id: u64, name: &str) -> String {
    serialize_command(json!(["observe_property", id, name]))
}

pub fn cmd_loadfile(url: &str) -> String {
    serialize_command(json!(["loadfile", url, "replace"]))
}

pub fn cmd_set_pause(paused: bool) -> String {
    serialize_command(json!(["set_property", "pause", paused]))
}

pub fn cmd_toggle_pause() -> String {
    serialize_command(json!(["cycle", "pause"]))
}

pub fn cmd_stop() -> String {
    serialize_command(json!(["stop"]))
}

pub fn cmd_seek_absolute(seconds: f64) -> String {
    let clamped = seconds.max(0.0);
    serialize_command(json!(["seek", clamped, "absolute"]))
}

pub fn cmd_set_volume(volume: f64) -> String {
    let clamped = volume.clamp(0.0, 100.0);
    serialize_command(json!(["set_property", "volume", clamped]))
}

pub fn cmd_set_mute(muted: bool) -> String {
    serialize_command(json!(["set_property", "mute", muted]))
}

pub fn cmd_quit() -> String {
    serialize_command(json!(["quit"]))
}

fn serialize_command(command: Value) -> String {
    let mut payload = json!({ "command": command }).to_string();
    payload.push('\n');
    payload
}

pub fn parse_mpv_line(line: &str) -> Option<MpvMessage> {
    let parsed: Value = serde_json::from_str(line.trim()).ok()?;
    let event = parsed.get("event")?.as_str()?;

    match event {
        "property-change" => {
            let id = parsed.get("id")?.as_u64()?;
            let data = parsed.get("data").cloned();
            Some(MpvMessage::PropertyChanged { id, data })
        }
        "start-file" => Some(MpvMessage::StartFile),
        "file-loaded" => Some(MpvMessage::FileLoaded),
        "end-file" => {
            let reason = parsed
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let file_error = parsed
                .get("file_error")
                .and_then(Value::as_str)
                .map(str::to_owned);
            Some(MpvMessage::EndFile { reason, file_error })
        }
        _ => Some(MpvMessage::Other),
    }
}

pub fn apply_mpv_message(state: &mut PlaybackState, msg: MpvMessage) -> Option<MpvEvent> {
    match msg {
        MpvMessage::StartFile => {
            state.idle = false;
            state.position_secs = 0.0;
            state.duration_secs = None;
            state.status = PlaybackStatus::Loading;
            Some(MpvEvent::FileStarted)
        }
        MpvMessage::FileLoaded => {
            state.idle = false;
            state.refresh_status();
            None
        }
        MpvMessage::EndFile { reason, file_error } => {
            state.buffering = false;
            match reason.as_str() {
                "eof" => Some(MpvEvent::TrackFinished),
                "error" => {
                    state.idle = true;
                    state.status = PlaybackStatus::Idle;
                    let detail = file_error.unwrap_or_else(|| "unable to play stream".to_owned());
                    Some(MpvEvent::PlaybackError(detail))
                }
                _ => None,
            }
        }
        MpvMessage::PropertyChanged { id, data } => apply_property(state, id, data),
        MpvMessage::Other => None,
    }
}

fn apply_property(state: &mut PlaybackState, id: u64, data: Option<Value>) -> Option<MpvEvent> {
    match id {
        PROP_PAUSE => {
            if let Some(paused) = data.as_ref().and_then(Value::as_bool) {
                state.paused = paused;
                if state.status != PlaybackStatus::Loading {
                    state.refresh_status();
                }
            }
        }
        PROP_TIME_POS => {
            state.position_secs = data
                .as_ref()
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .max(0.0);
        }
        PROP_DURATION => {
            state.duration_secs = data
                .as_ref()
                .and_then(Value::as_f64)
                .filter(|d| d.is_finite() && *d > 0.0);
        }
        PROP_VOLUME => {
            if let Some(vol) = data.as_ref().and_then(Value::as_f64) {
                state.volume = vol.clamp(0.0, 100.0);
            }
        }
        PROP_MUTE => {
            if let Some(muted) = data.as_ref().and_then(Value::as_bool) {
                state.muted = muted;
            }
        }
        PROP_MEDIA_TITLE => {
            if let Some(title) = data.as_ref().and_then(Value::as_str) {
                let cleaned = title.trim();
                if !cleaned.is_empty() && state.title != cleaned {
                    state.title = cleaned.to_owned();
                    return Some(MpvEvent::TitleChanged(state.title.clone()));
                }
            }
        }
        PROP_IDLE_ACTIVE => {
            if let Some(idle) = data.as_ref().and_then(Value::as_bool) {
                state.idle = idle;
                if idle {
                    state.position_secs = 0.0;
                    state.duration_secs = None;
                    state.buffering = false;
                }
                state.refresh_status();
            }
        }
        PROP_PAUSED_FOR_CACHE => {
            if let Some(buffering) = data.as_ref().and_then(Value::as_bool) {
                state.buffering = buffering;
                if state.status != PlaybackStatus::Loading {
                    state.refresh_status();
                }
            }
        }
        _ => {}
    }
    None
}

pub fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "00:00".to_owned();
    }
    let total = seconds.floor() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_newline_delimited_commands() {
        let load = cmd_loadfile("https://youtu.be/abc");
        assert!(load.ends_with('\n'));
        let v: Value = serde_json::from_str(load.trim()).unwrap();
        assert_eq!(
            v["command"],
            json!(["loadfile", "https://youtu.be/abc", "replace"])
        );

        let vol = cmd_set_volume(140.0);
        let v: Value = serde_json::from_str(vol.trim()).unwrap();
        assert_eq!(v["command"], json!(["set_property", "volume", 100.0]));

        let seek = cmd_seek_absolute(-5.0);
        let v: Value = serde_json::from_str(seek.trim()).unwrap();
        assert_eq!(v["command"], json!(["seek", 0.0, "absolute"]));
    }

    #[test]
    fn parses_property_changes_and_updates_state() {
        let mut state = PlaybackState::default();

        let start = parse_mpv_line(r#"{"event":"start-file"}"#).unwrap();
        assert_eq!(
            apply_mpv_message(&mut state, start),
            Some(MpvEvent::FileStarted)
        );
        assert_eq!(state.status, PlaybackStatus::Loading);

        let loaded = parse_mpv_line(r#"{"event":"file-loaded"}"#).unwrap();
        assert_eq!(apply_mpv_message(&mut state, loaded), None);
        assert_eq!(state.status, PlaybackStatus::Playing);

        let title = parse_mpv_line(
            r#"{"event":"property-change","id":6,"name":"media-title","data":"Lofi Girl Radio"}"#,
        )
        .unwrap();
        assert_eq!(
            apply_mpv_message(&mut state, title),
            Some(MpvEvent::TitleChanged("Lofi Girl Radio".to_owned()))
        );

        let dur =
            parse_mpv_line(r#"{"event":"property-change","id":3,"name":"duration","data":185.4}"#)
                .unwrap();
        apply_mpv_message(&mut state, dur);
        assert_eq!(state.duration_secs, Some(185.4));
        assert!(!state.is_live());

        let paused =
            parse_mpv_line(r#"{"event":"property-change","id":1,"name":"pause","data":true}"#)
                .unwrap();
        apply_mpv_message(&mut state, paused);
        assert_eq!(state.status, PlaybackStatus::Paused);
    }

    #[test]
    fn handles_end_file_eof_and_error() {
        let mut state = PlaybackState::default();
        let eof = parse_mpv_line(r#"{"event":"end-file","reason":"eof"}"#).unwrap();
        assert_eq!(
            apply_mpv_message(&mut state, eof),
            Some(MpvEvent::TrackFinished)
        );

        let err = parse_mpv_line(
            r#"{"event":"end-file","reason":"error","file_error":"loading failed"}"#,
        )
        .unwrap();
        assert_eq!(
            apply_mpv_message(&mut state, err),
            Some(MpvEvent::PlaybackError("loading failed".to_owned()))
        );
        assert_eq!(state.status, PlaybackStatus::Idle);
    }

    #[test]
    fn formats_timestamps_cleanly() {
        assert_eq!(format_time(-2.0), "00:00");
        assert_eq!(format_time(0.0), "00:00");
        assert_eq!(format_time(65.9), "01:05");
        assert_eq!(format_time(3661.0), "1:01:01");
    }
}
