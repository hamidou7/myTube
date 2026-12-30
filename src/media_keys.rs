use std::sync::Arc;
use std::time::{Duration, Instant};

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};

use crate::playback::{PlaybackState, PlaybackStatus};
use crate::player::PlayerService;

pub struct MediaKeysBridge {
    controls: MediaControls,
    last_title: String,
    last_duration: Option<f64>,
    last_status: PlaybackStatus,
    last_position: (f64, Instant),
}

/// Écart au-delà duquel la position affichée par le système est recalée.
const POSITION_TOLERANCE_SECS: f64 = 2.0;

impl MediaKeysBridge {
    pub fn init(
        player: Arc<PlayerService>,
        #[allow(unused_variables)] hwnd: Option<*mut std::ffi::c_void>,
    ) -> Option<Self> {
        let config = PlatformConfig {
            dbus_name: "mytube",
            display_name: "myTube",
            hwnd,
        };

        // Le service possède ce pont : une référence forte créerait un cycle.
        let player = Arc::downgrade(&player);
        let mut controls = MediaControls::new(config).ok()?;
        controls
            .attach(move |event: MediaControlEvent| {
                let Some(player) = player.upgrade() else {
                    return;
                };
                match event {
                    MediaControlEvent::Play => player.play(),
                    MediaControlEvent::Pause => player.pause(),
                    MediaControlEvent::Toggle => player.toggle_pause(),
                    MediaControlEvent::Next => player.next(),
                    MediaControlEvent::Previous => player.previous(),
                    MediaControlEvent::Stop => player.stop(),
                    MediaControlEvent::SetPosition(pos) => player.seek(pos.0.as_secs_f64()),
                    _ => {}
                }
            })
            .ok()?;

        Some(Self {
            controls,
            last_title: String::new(),
            last_duration: None,
            last_status: PlaybackStatus::Idle,
            last_position: (0.0, Instant::now()),
        })
    }

    pub fn sync(&mut self, title: &str, state: &PlaybackState) {
        let duration_secs = state.duration_secs.filter(|_| !state.is_live());
        if title != self.last_title || duration_secs != self.last_duration {
            let duration = duration_secs.map(Duration::from_secs_f64);
            let _ = self.controls.set_metadata(MediaMetadata {
                title: if title.is_empty() {
                    Some("myTube")
                } else {
                    Some(title)
                },
                artist: Some("YouTube Radio"),
                album: Some("myTube"),
                duration,
                cover_url: None,
            });
            self.last_title = title.to_owned();
            self.last_duration = duration_secs;
        }

        if state.status != self.last_status || self.position_drifted(state) {
            let progress = Some(MediaPosition(Duration::from_secs_f64(
                state.position_secs.max(0.0),
            )));
            let playback = match state.status {
                PlaybackStatus::Idle => MediaPlayback::Stopped,
                PlaybackStatus::Paused => MediaPlayback::Paused { progress },
                PlaybackStatus::Playing | PlaybackStatus::Loading | PlaybackStatus::Buffering => {
                    MediaPlayback::Playing { progress }
                }
            };
            let _ = self.controls.set_playback(playback);
            self.last_status = state.status;
            self.last_position = (state.position_secs, Instant::now());
        }
    }

    /// Le système extrapole la position lui-même : on ne la renvoie qu'après un saut.
    fn position_drifted(&self, state: &PlaybackState) -> bool {
        let (position, at) = self.last_position;
        let expected = if state.status == PlaybackStatus::Playing {
            position + at.elapsed().as_secs_f64()
        } else {
            position
        };
        (state.position_secs - expected).abs() > POSITION_TOLERANCE_SECS
    }
}
