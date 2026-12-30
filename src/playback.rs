//! Types de lecture indépendants du moteur audio : c'est tout ce que l'interface
//! et `PlayerService` connaissent de `mpv`.

use std::sync::Arc;

use thiserror::Error;

pub const DEFAULT_VOLUME: f64 = 80.0;

pub type RepaintCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("mpv est introuvable dans le PATH")]
    NotFound,
    #[error("impossible de lancer mpv ({0})")]
    SpawnFailed(#[from] std::io::Error),
    #[error("mpv s'est arrêté dès son lancement")]
    ExitedEarly,
    #[error("mpv ne répond pas")]
    ConnectTimeout,
    #[error("un autre programme occupe le canal de commandes de mpv")]
    UntrustedPeer,
    #[error("mpv n'a pas reçu la commande ({0})")]
    WriteFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendEvent {
    /// Un fichier commence à charger (une playlist en émet un par piste).
    FileStarted,
    /// Le fichier est prêt, avec son titre s'il est déjà connu.
    FileLoaded {
        title: Option<String>,
    },
    TitleChanged(String),
    /// Tout ce qui avait été demandé est terminé, playlist comprise.
    Finished,
    /// La lecture demandée s'est terminée sur une erreur.
    Failed(String),
    Disconnected,
}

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
    /// Direct annoncé par yt-dlp. Un direct peut aussi avoir une durée : celle
    /// de la fenêtre de rattrapage.
    pub live: bool,
    /// Position et taille de la playlist interne au moteur.
    pub playlist_pos: Option<usize>,
    pub playlist_count: usize,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            status: PlaybackStatus::Idle,
            title: String::new(),
            position_secs: 0.0,
            duration_secs: None,
            volume: DEFAULT_VOLUME,
            muted: false,
            paused: false,
            buffering: false,
            idle: true,
            live: false,
            playlist_pos: None,
            playlist_count: 0,
        }
    }
}

impl PlaybackState {
    pub fn refresh_status(&mut self) {
        self.status = if self.idle {
            PlaybackStatus::Idle
        } else if self.buffering {
            PlaybackStatus::Buffering
        } else if self.paused {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Playing
        };
    }

    pub fn is_live(&self) -> bool {
        !matches!(self.status, PlaybackStatus::Idle | PlaybackStatus::Loading)
            && (self.live || self.duration_secs.is_none())
    }

    pub fn has_next_in_playlist(&self) -> bool {
        !self.idle
            && self
                .playlist_pos
                .is_some_and(|pos| pos + 1 < self.playlist_count)
    }

    pub fn has_previous_in_playlist(&self) -> bool {
        !self.idle && self.playlist_pos.is_some_and(|pos| pos > 0)
    }
}

pub trait AudioBackend: Send + Sync {
    fn snapshot(&self) -> PlaybackState;
    fn drain_events(&self) -> Vec<BackendEvent>;
    fn load(&self, url: &str) -> Result<(), BackendError>;
    fn set_pause(&self, paused: bool) -> Result<(), BackendError>;
    fn toggle_pause(&self) -> Result<(), BackendError>;
    fn stop(&self) -> Result<(), BackendError>;
    fn seek(&self, seconds: f64) -> Result<(), BackendError>;
    fn set_volume(&self, volume: f64) -> Result<(), BackendError>;
    fn set_mute(&self, muted: bool) -> Result<(), BackendError>;
    /// Répète la piste en cours, y compris à l'intérieur d'une playlist.
    fn set_repeat(&self, repeat: bool) -> Result<(), BackendError>;
    fn playlist_next(&self) -> Result<(), BackendError>;
    fn playlist_previous(&self) -> Result<(), BackendError>;
    fn shutdown(&self);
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
    fn formats_timestamps_cleanly() {
        assert_eq!(format_time(-2.0), "00:00");
        assert_eq!(format_time(0.0), "00:00");
        assert_eq!(format_time(65.9), "01:05");
        assert_eq!(format_time(3661.0), "1:01:01");
    }

    #[test]
    fn a_loading_file_is_not_reported_as_live() {
        let mut state = PlaybackState {
            idle: false,
            status: PlaybackStatus::Loading,
            ..Default::default()
        };
        assert!(!state.is_live());
        state.refresh_status();
        assert!(state.is_live());
        state.duration_secs = Some(12.0);
        assert!(!state.is_live());
        state.live = true;
        assert!(state.is_live());
    }
}
