use serde_json::{Value, json};

use crate::playback::{BackendEvent, PlaybackState, PlaybackStatus};

const PROP_PAUSE: u64 = 1;
const PROP_TIME_POS: u64 = 2;
const PROP_DURATION: u64 = 3;
const PROP_VOLUME: u64 = 4;
const PROP_MUTE: u64 = 5;
const PROP_MEDIA_TITLE: u64 = 6;
const PROP_IDLE_ACTIVE: u64 = 7;
const PROP_PAUSED_FOR_CACHE: u64 = 8;
const PROP_PLAYLIST_POS: u64 = 9;
const PROP_PLAYLIST_COUNT: u64 = 10;
const PROP_IS_LIVE: u64 = 11;
const PROP_FILENAME: u64 = 12;

pub const OBSERVED_PROPERTIES: &[(u64, &str)] = &[
    (PROP_PAUSE, "pause"),
    (PROP_TIME_POS, "time-pos"),
    (PROP_DURATION, "duration"),
    (PROP_VOLUME, "volume"),
    (PROP_MUTE, "mute"),
    // Avant `media-title`, qui prend cette valeur tant qu'il n'y a pas de titre.
    (PROP_FILENAME, "filename"),
    (PROP_MEDIA_TITLE, "media-title"),
    (PROP_IDLE_ACTIVE, "idle-active"),
    (PROP_PAUSED_FOR_CACHE, "paused-for-cache"),
    (PROP_PLAYLIST_POS, "playlist-pos"),
    (PROP_PLAYLIST_COUNT, "playlist-count"),
    (PROP_IS_LIVE, "metadata/by-key/ytdl_is_live"),
];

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
    /// mpv n'a plus rien à lire.
    Idle,
    Log {
        prefix: String,
        level: String,
        text: String,
    },
    Other,
}

pub fn cmd_observe_property(id: u64, name: &str) -> String {
    serialize_command(json!(["observe_property", id, name]))
}

pub fn cmd_request_logs() -> String {
    serialize_command(json!(["request_log_messages", "warn"]))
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

pub fn cmd_set_repeat(repeat: bool) -> String {
    let value = if repeat { "inf" } else { "no" };
    serialize_command(json!(["set_property", "loop-file", value]))
}

pub fn cmd_playlist_next() -> String {
    serialize_command(json!(["playlist-next"]))
}

pub fn cmd_playlist_previous() -> String {
    serialize_command(json!(["playlist-prev"]))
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
    let text_field = |key: &str| parsed.get(key).and_then(Value::as_str).map(str::to_owned);

    match parsed.get("event")?.as_str()? {
        "property-change" => Some(MpvMessage::PropertyChanged {
            id: parsed.get("id")?.as_u64()?,
            data: parsed.get("data").cloned(),
        }),
        "start-file" => Some(MpvMessage::StartFile),
        "file-loaded" => Some(MpvMessage::FileLoaded),
        "end-file" => Some(MpvMessage::EndFile {
            reason: text_field("reason").unwrap_or_else(|| "unknown".to_owned()),
            file_error: text_field("file_error"),
        }),
        "idle" => Some(MpvMessage::Idle),
        "log-message" => Some(MpvMessage::Log {
            prefix: text_field("prefix").unwrap_or_default(),
            level: text_field("level").unwrap_or_default(),
            text: text_field("text").unwrap_or_default().trim().to_owned(),
        }),
        _ => Some(MpvMessage::Other),
    }
}

/// Traduit le flux d'événements mpv en `PlaybackState` + `BackendEvent`.
///
/// Pour une playlist, mpv envoie un `end-file` par piste. On retient donc la
/// raison de la dernière fin, et on ne la signale que lorsque mpv devient
/// inactif, c'est-à-dire quand il n'a plus rien à lire.
#[derive(Debug, Default)]
pub struct StateTracker {
    pub state: PlaybackState,
    pending_end: Option<BackendEvent>,
    /// Avant `file-loaded`, `media-title` n'est qu'un bout d'URL.
    raw_title: Option<String>,
    filename: Option<String>,
    file_loaded: bool,
    last_error_log: Option<String>,
}

impl StateTracker {
    pub fn apply(&mut self, msg: MpvMessage) -> Option<BackendEvent> {
        match msg {
            MpvMessage::StartFile => {
                self.pending_end = None;
                self.raw_title = None;
                self.file_loaded = false;
                self.last_error_log = None;
                self.state.idle = false;
                self.state.live = false;
                self.state.title.clear();
                self.state.position_secs = 0.0;
                self.state.duration_secs = None;
                self.state.status = PlaybackStatus::Loading;
                Some(BackendEvent::FileStarted)
            }
            MpvMessage::FileLoaded => {
                self.file_loaded = true;
                self.state.idle = false;
                let title = self
                    .raw_title
                    .take()
                    .filter(|t| Some(t) != self.filename.as_ref());
                self.state.title = title.clone().unwrap_or_default();
                self.state.refresh_status();
                Some(BackendEvent::FileLoaded { title })
            }
            MpvMessage::EndFile { reason, file_error } => {
                self.state.buffering = false;
                self.file_loaded = false;
                self.pending_end = match reason.as_str() {
                    "eof" => Some(BackendEvent::Finished),
                    "error" => Some(BackendEvent::Failed(
                        self.last_error_log
                            .take()
                            .or(file_error)
                            .unwrap_or_else(|| "flux illisible".to_owned()),
                    )),
                    _ => None,
                };
                None
            }
            MpvMessage::Idle => {
                self.enter_idle();
                self.pending_end.take()
            }
            MpvMessage::PropertyChanged { id, data } => self.apply_property(id, data.as_ref()),
            MpvMessage::Log {
                prefix,
                level,
                text,
            } => {
                if prefix == "ytdl_hook"
                    && matches!(level.as_str(), "error" | "fatal")
                    && let Some(reason) = text.strip_prefix("ERROR: ")
                {
                    self.last_error_log = Some(reason.to_owned());
                }
                None
            }
            MpvMessage::Other => None,
        }
    }

    fn enter_idle(&mut self) {
        self.state.idle = true;
        self.state.position_secs = 0.0;
        self.state.duration_secs = None;
        self.state.buffering = false;
        self.state.refresh_status();
    }

    fn apply_property(&mut self, id: u64, data: Option<&Value>) -> Option<BackendEvent> {
        let as_bool = data.and_then(Value::as_bool);
        let as_f64 = data.and_then(Value::as_f64);
        let state = &mut self.state;

        match id {
            PROP_PAUSE => {
                if let Some(paused) = as_bool {
                    state.paused = paused;
                    self.refresh_unless_loading();
                }
            }
            PROP_TIME_POS => state.position_secs = as_f64.unwrap_or(0.0).max(0.0),
            PROP_DURATION => {
                state.duration_secs = as_f64.filter(|d| d.is_finite() && *d > 0.0);
            }
            PROP_VOLUME => {
                if let Some(volume) = as_f64 {
                    state.volume = volume.clamp(0.0, 100.0);
                }
            }
            PROP_MUTE => {
                if let Some(muted) = as_bool {
                    state.muted = muted;
                }
            }
            PROP_MEDIA_TITLE => return self.apply_title(data.and_then(Value::as_str)),
            PROP_IDLE_ACTIVE => match as_bool {
                Some(true) => {
                    self.enter_idle();
                    return self.pending_end.take();
                }
                Some(false) => {
                    state.idle = false;
                    self.refresh_unless_loading();
                }
                None => {}
            },
            PROP_PAUSED_FOR_CACHE => {
                if let Some(buffering) = as_bool {
                    state.buffering = buffering;
                    self.refresh_unless_loading();
                }
            }
            PROP_PLAYLIST_POS => {
                state.playlist_pos = data
                    .and_then(Value::as_u64)
                    .and_then(|pos| usize::try_from(pos).ok());
            }
            PROP_PLAYLIST_COUNT => {
                state.playlist_count = data
                    .and_then(Value::as_u64)
                    .and_then(|count| usize::try_from(count).ok())
                    .unwrap_or(0);
            }
            PROP_FILENAME => self.filename = data.and_then(Value::as_str).map(str::to_owned),
            PROP_IS_LIVE => state.live = data.and_then(Value::as_str) == Some("true"),
            _ => {}
        }
        None
    }

    fn refresh_unless_loading(&mut self) {
        if self.state.status != PlaybackStatus::Loading {
            self.state.refresh_status();
        }
    }

    fn apply_title(&mut self, title: Option<&str>) -> Option<BackendEvent> {
        let title = title.map(strip_live_timestamp).filter(|t| !t.is_empty())?;
        self.raw_title = Some(title.to_owned());
        let is_placeholder = self.filename.as_deref() == Some(title);
        if self.file_loaded && !is_placeholder && self.state.title != title {
            self.state.title = title.to_owned();
            return Some(BackendEvent::TitleChanged(title.to_owned()));
        }
        None
    }
}

/// yt-dlp ajoute « AAAA-MM-JJ HH:MM » au titre des directs : sans intérêt ici, et
/// le nom des favoris changerait à chaque écoute.
fn strip_live_timestamp(title: &str) -> &str {
    const SHAPE: &[u8] = b" 0000-00-00 00:00";
    let title = title.trim();
    let Some(start) = title.len().checked_sub(SHAPE.len()) else {
        return title;
    };
    let is_timestamp =
        title.as_bytes()[start..]
            .iter()
            .zip(SHAPE)
            .all(|(&byte, &shape)| match shape {
                b'0' => byte.is_ascii_digit(),
                _ => byte == shape,
            });
    if is_timestamp {
        title[..start].trim_end()
    } else {
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(tracker: &mut StateTracker, lines: &[&str]) -> Vec<BackendEvent> {
        lines
            .iter()
            .filter_map(|line| tracker.apply(parse_mpv_line(line).unwrap()))
            .collect()
    }

    const START: &str = r#"{"event":"start-file"}"#;
    const LOADED: &str = r#"{"event":"file-loaded"}"#;
    const EOF: &str = r#"{"event":"end-file","reason":"eof"}"#;
    const IDLE: &str = r#"{"event":"idle"}"#;
    const IDLE_ACTIVE: &str =
        r#"{"event":"property-change","id":7,"name":"idle-active","data":true}"#;
    const IDLE_INACTIVE: &str =
        r#"{"event":"property-change","id":7,"name":"idle-active","data":false}"#;

    fn title(text: &str) -> String {
        format!(r#"{{"event":"property-change","id":6,"name":"media-title","data":"{text}"}}"#)
    }

    #[test]
    fn builds_valid_newline_delimited_commands() {
        let parse = |raw: String| -> Value {
            assert!(raw.ends_with('\n'));
            serde_json::from_str(raw.trim()).unwrap()
        };
        assert_eq!(
            parse(cmd_loadfile("https://youtu.be/abc"))["command"],
            json!(["loadfile", "https://youtu.be/abc", "replace"])
        );
        assert_eq!(
            parse(cmd_set_volume(140.0))["command"],
            json!(["set_property", "volume", 100.0])
        );
        assert_eq!(
            parse(cmd_seek_absolute(-5.0))["command"],
            json!(["seek", 0.0, "absolute"])
        );
        assert_eq!(
            parse(cmd_set_repeat(true))["command"],
            json!(["set_property", "loop-file", "inf"])
        );
    }

    #[test]
    fn tracks_status_through_load_and_pause() {
        let mut t = StateTracker::default();
        assert_eq!(feed(&mut t, &[START]), [BackendEvent::FileStarted]);
        feed(&mut t, &[IDLE_INACTIVE]);
        assert_eq!(t.state.status, PlaybackStatus::Loading);

        feed(&mut t, &[LOADED]);
        assert_eq!(t.state.status, PlaybackStatus::Playing);

        feed(
            &mut t,
            &[r#"{"event":"property-change","id":1,"name":"pause","data":true}"#],
        );
        assert_eq!(t.state.status, PlaybackStatus::Paused);
    }

    /// Séquence relevée sur mpv 0.42 avec une playlist de deux pistes.
    #[test]
    fn playlist_reports_finished_once_after_its_last_track() {
        let mut t = StateTracker::default();
        let events = feed(
            &mut t,
            &[
                START,
                IDLE_INACTIVE,
                r#"{"event":"end-file","reason":"redirect"}"#,
                START,
                LOADED,
                EOF,
                START,
                LOADED,
            ],
        );
        assert!(!events.contains(&BackendEvent::Finished));

        assert_eq!(
            feed(&mut t, &[EOF, IDLE, IDLE_ACTIVE]),
            [BackendEvent::Finished]
        );
        assert_eq!(t.state.status, PlaybackStatus::Idle);
    }

    #[test]
    fn stopping_is_not_reported_as_finished() {
        let mut t = StateTracker::default();
        feed(&mut t, &[START, LOADED]);
        let events = feed(
            &mut t,
            &[r#"{"event":"end-file","reason":"stop"}"#, IDLE, IDLE_ACTIVE],
        );
        assert!(events.is_empty());
    }

    /// Séquence relevée sur mpv 0.42 avec une URL injoignable.
    #[test]
    fn failed_load_never_exposes_the_url_as_a_title() {
        let mut t = StateTracker::default();
        let events = feed(
            &mut t,
            &[
                START,
                &title("watch?v=abc"),
                IDLE_INACTIVE,
                r#"{"event":"end-file","reason":"error","file_error":"loading failed"}"#,
                IDLE,
                IDLE_ACTIVE,
            ],
        );
        assert_eq!(
            events,
            [
                BackendEvent::FileStarted,
                BackendEvent::Failed("loading failed".to_owned())
            ]
        );
        assert!(t.state.title.is_empty());
    }

    #[test]
    fn title_is_published_once_the_file_is_loaded() {
        let mut t = StateTracker::default();
        let events = feed(
            &mut t,
            &[START, &title("Lofi Girl"), LOADED, &title("Lofi Girl 2")],
        );
        assert_eq!(
            events[1..],
            [
                BackendEvent::FileLoaded {
                    title: Some("Lofi Girl".to_owned())
                },
                BackendEvent::TitleChanged("Lofi Girl 2".to_owned())
            ]
        );
    }

    /// Valeurs relevées sur le direct de France 24.
    #[test]
    fn live_stream_with_a_rewind_window_is_still_live() {
        let mut t = StateTracker::default();
        feed(
            &mut t,
            &[
                START,
                &title("FRANCE 24 – EN DIRECT 2026-12-30 11:08"),
                LOADED,
                r#"{"event":"property-change","id":11,"name":"metadata/by-key/ytdl_is_live","data":"true"}"#,
                r#"{"event":"property-change","id":3,"name":"duration","data":2567.0}"#,
            ],
        );
        assert!(t.state.is_live());
        assert_eq!(t.state.title, "FRANCE 24 – EN DIRECT");

        feed(&mut t, &[START, LOADED]);
        assert!(!t.state.live);
    }

    /// Séquence relevée sur mpv 0.42 : le vrai titre suit `file-loaded`.
    #[test]
    fn filename_is_not_published_as_a_title() {
        let mut t = StateTracker::default();
        let events = feed(
            &mut t,
            &[
                START,
                r#"{"event":"property-change","id":12,"name":"filename","data":"live"}"#,
                &title("live"),
                LOADED,
                &title("France 24"),
            ],
        );
        assert_eq!(
            events[1..],
            [
                BackendEvent::FileLoaded { title: None },
                BackendEvent::TitleChanged("France 24".to_owned())
            ]
        );
    }

    #[test]
    fn only_a_trailing_timestamp_is_removed_from_titles() {
        assert_eq!(strip_live_timestamp("Info 2026-12-30 11:08"), "Info");
        assert_eq!(
            strip_live_timestamp("Concert 2026-12-30"),
            "Concert 2026-12-30"
        );
        assert_eq!(
            strip_live_timestamp("Été – à écouter ♥♥♥♥♥♥"),
            "Été – à écouter ♥♥♥♥♥♥"
        );
    }

    #[test]
    fn ytdlp_error_is_preferred_over_the_generic_one() {
        let mut t = StateTracker::default();
        let events = feed(
            &mut t,
            &[
                START,
                r#"{"event":"log-message","prefix":"ytdl_hook","level":"error","text":"ERROR: [youtube] abc: Video unavailable\n"}"#,
                r#"{"event":"log-message","prefix":"ytdl_hook","level":"error","text":"youtube-dl failed\n"}"#,
                r#"{"event":"end-file","reason":"error","file_error":"loading failed"}"#,
                IDLE,
            ],
        );
        assert_eq!(
            events[1],
            BackendEvent::Failed("[youtube] abc: Video unavailable".to_owned())
        );
    }
}
