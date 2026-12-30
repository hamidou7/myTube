use std::sync::Arc;
use std::time::Duration;

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};

use crate::mpv::protocol::{PlaybackState, PlaybackStatus};
use crate::player::PlayerService;

pub struct MediaKeysBridge {
    controls: MediaControls,
    last_title: String,
    last_status: PlaybackStatus,
}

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

        let mut controls = MediaControls::new(config).ok()?;
        controls
            .attach(move |event: MediaControlEvent| match event {
                MediaControlEvent::Play => player.set_pause(false),
                MediaControlEvent::Pause => player.set_pause(true),
                MediaControlEvent::Toggle => player.toggle_pause(),
                MediaControlEvent::Next => player.next(),
                MediaControlEvent::Previous => player.previous(),
                MediaControlEvent::Stop => player.stop(),
                MediaControlEvent::SetPosition(pos) => player.seek(pos.0.as_secs_f64()),
                _ => {}
            })
            .ok()?;

        Some(Self {
            controls,
            last_title: String::new(),
            last_status: PlaybackStatus::Idle,
        })
    }

    pub fn sync(&mut self, title: &str, state: &PlaybackState) {
        if title != self.last_title {
            let duration = state.duration_secs.map(Duration::from_secs_f64);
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
        }

        if state.status != self.last_status {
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
        }
    }
}
