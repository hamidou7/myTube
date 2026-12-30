use std::sync::{Arc, Mutex, Weak};

use crate::mpv::protocol::{MpvEvent, PlaybackState};
use crate::mpv::{MpvController, RepaintCallback, check_ytdlp_available};
use crate::queue::{PlayQueue, QueueItem, RemoveOutcome};
use crate::url::parse_youtube_url;

#[derive(Debug, Clone)]
pub struct UiSnapshot {
    pub playback: PlaybackState,
    pub items: Vec<QueueItem>,
    pub current_index: Option<usize>,
    pub repeat_one: bool,
    pub has_next: bool,
    pub has_previous: bool,
    pub mpv_ready: bool,
    pub ytdlp_ready: bool,
    pub last_error: Option<String>,
    pub status_notice: Option<String>,
}

pub struct PlayerService {
    mpv: Mutex<Option<MpvController>>,
    queue: Mutex<PlayQueue>,
    last_error: Mutex<Option<String>>,
    status_notice: Mutex<Option<String>>,
    ytdlp_ready: bool,
    repaint: RepaintCallback,
}

impl PlayerService {
    pub fn new(repaint: RepaintCallback) -> Arc<Self> {
        let ytdlp_ready = check_ytdlp_available();
        let initial_error = Mutex::new(None);
        let service = Arc::new_cyclic(|weak: &Weak<Self>| {
            let weak_cb = Weak::clone(weak);
            let repaint_cb = Arc::clone(&repaint);
            let on_change: RepaintCallback = Arc::new(move || {
                if let Some(svc) = weak_cb.upgrade() {
                    svc.process_mpv_events();
                }
                repaint_cb();
            });

            let mpv_result = MpvController::start(Some(on_change));
            let mpv = match mpv_result {
                Ok(ctrl) => Some(ctrl),
                Err(err) => {
                    if let Ok(mut guard) = initial_error.lock() {
                        *guard = Some(format!(
                            "Moteur audio indisponible : {err}. Vérifie que mpv est installé."
                        ));
                    }
                    None
                }
            };

            Self {
                mpv: Mutex::new(mpv),
                queue: Mutex::new(PlayQueue::new()),
                last_error: initial_error,
                status_notice: Mutex::new(None),
                ytdlp_ready,
                repaint,
            }
        });

        if !service.ytdlp_ready {
            service.set_error(
                "yt-dlp est introuvable. Installe yt-dlp pour lire les liens YouTube.",
            );
        }

        service
    }

    pub fn snapshot(&self) -> UiSnapshot {
        let (playback, mpv_ready) = match self.mpv.lock() {
            Ok(guard) => match guard.as_ref() {
                Some(ctrl) => (ctrl.snapshot(), true),
                None => (PlaybackState::default(), false),
            },
            Err(_) => (PlaybackState::default(), false),
        };

        let (items, current_index, repeat_one, has_next, has_previous) = match self.queue.lock() {
            Ok(q) => (
                q.items().to_vec(),
                q.current_index(),
                q.repeat_one(),
                q.has_next(),
                q.has_previous(),
            ),
            Err(_) => (Vec::new(), None, false, false, false),
        };

        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());
        let status_notice = self.status_notice.lock().ok().and_then(|g| g.clone());

        UiSnapshot {
            playback,
            items,
            current_index,
            repeat_one,
            has_next,
            has_previous,
            mpv_ready,
            ytdlp_ready: self.ytdlp_ready,
            last_error,
            status_notice,
        }
    }

    pub fn play_url_now(&self, raw: &str) -> Result<String, String> {
        let parsed = parse_youtube_url(raw).map_err(|e| e.to_string())?;
        let url_to_play = {
            let mut q = self
                .queue
                .lock()
                .map_err(|_| "file d'attente indisponible".to_owned())?;
            q.play_now(
                parsed.normalized_url.clone(),
                parsed.fallback_title.clone(),
                parsed.is_playlist,
            )
            .url
            .clone()
        };

        self.load_into_mpv(&url_to_play)?;
        self.clear_error();
        self.set_notice(format!("Lecture : {}", parsed.fallback_title));
        (self.repaint)();
        Ok(parsed.fallback_title)
    }

    pub fn enqueue_url(&self, raw: &str) -> Result<String, String> {
        let parsed = parse_youtube_url(raw).map_err(|e| e.to_string())?;
        let start_immediately = {
            let mut q = self
                .queue
                .lock()
                .map_err(|_| "file d'attente indisponible".to_owned())?;
            let idx = q.enqueue(
                parsed.normalized_url.clone(),
                parsed.fallback_title.clone(),
                parsed.is_playlist,
            );
            if q.current().is_none() {
                q.select(idx).map(|item| item.url.clone())
            } else {
                None
            }
        };

        if let Some(url) = start_immediately {
            self.load_into_mpv(&url)?;
            self.set_notice(format!("Lecture : {}", parsed.fallback_title));
        } else {
            self.set_notice(format!("Ajouté à la file : {}", parsed.fallback_title));
        }

        self.clear_error();
        (self.repaint)();
        Ok(parsed.fallback_title)
    }

    pub fn paste_and_play(&self) -> Result<String, String> {
        let mut clipboard = arboard::Clipboard::new()
            .map_err(|e| format!("Impossible d'accéder au presse-papiers : {e}"))?;
        let text = clipboard
            .get_text()
            .map_err(|_| "Le presse-papiers ne contient pas de texte.".to_owned())?;
        let result = self.play_url_now(&text);
        if let Err(err) = &result {
            self.set_error(err.clone());
            (self.repaint)();
        }
        result
    }

    pub fn select_index(&self, index: usize) {
        let url = self
            .queue
            .lock()
            .ok()
            .and_then(|mut q| q.select(index).map(|i| i.url.clone()));
        if let Some(url) = url {
            if let Err(err) = self.load_into_mpv(&url) {
                self.set_error(err);
            } else {
                self.clear_error();
            }
            (self.repaint)();
        }
    }

    pub fn toggle_pause(&self) {
        let idle = self
            .mpv
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|c| c.snapshot().idle))
            .unwrap_or(true);

        if idle {
            let to_play = self.queue.lock().ok().and_then(|mut q| {
                q.current()
                    .map(|i| i.url.clone())
                    .or_else(|| q.advance().map(|i| i.url.clone()))
            });
            if let Some(url) = to_play
                && let Err(err) = self.load_into_mpv(&url)
            {
                self.set_error(err);
            }
        } else if let Ok(guard) = self.mpv.lock()
            && let Some(ctrl) = guard.as_ref()
            && let Err(err) = ctrl.toggle_pause()
        {
            self.set_error(err.to_string());
        }
        (self.repaint)();
    }

    pub fn set_pause(&self, paused: bool) {
        if let Ok(guard) = self.mpv.lock()
            && let Some(ctrl) = guard.as_ref()
            && let Err(err) = ctrl.set_pause(paused)
        {
            self.set_error(err.to_string());
        }
        (self.repaint)();
    }

    pub fn stop(&self) {
        if let Ok(guard) = self.mpv.lock()
            && let Some(ctrl) = guard.as_ref()
            && let Err(err) = ctrl.stop()
        {
            self.set_error(err.to_string());
        }
        self.set_notice("Lecture arrêtée");
        (self.repaint)();
    }

    pub fn next(&self) {
        let next_url = self
            .queue
            .lock()
            .ok()
            .and_then(|mut q| q.advance().map(|i| i.url.clone()));
        if let Some(url) = next_url {
            if let Err(err) = self.load_into_mpv(&url) {
                self.set_error(err);
            } else {
                self.clear_error();
            }
        }
        (self.repaint)();
    }

    pub fn previous(&self) {
        let prev_url = self
            .queue
            .lock()
            .ok()
            .and_then(|mut q| q.previous().map(|i| i.url.clone()));
        if let Some(url) = prev_url {
            if let Err(err) = self.load_into_mpv(&url) {
                self.set_error(err);
            } else {
                self.clear_error();
            }
        }
        (self.repaint)();
    }

    pub fn seek(&self, seconds: f64) {
        if let Ok(guard) = self.mpv.lock()
            && let Some(ctrl) = guard.as_ref()
            && let Err(err) = ctrl.seek(seconds)
        {
            self.set_error(err.to_string());
        }
        (self.repaint)();
    }

    pub fn set_volume(&self, volume: f64) {
        if let Ok(guard) = self.mpv.lock()
            && let Some(ctrl) = guard.as_ref()
            && let Err(err) = ctrl.set_volume(volume)
        {
            self.set_error(err.to_string());
        }
        (self.repaint)();
    }

    pub fn toggle_mute(&self) {
        if let Ok(guard) = self.mpv.lock()
            && let Some(ctrl) = guard.as_ref()
        {
            let currently_muted = ctrl.snapshot().muted;
            if let Err(err) = ctrl.set_mute(!currently_muted) {
                self.set_error(err.to_string());
            }
        }
        (self.repaint)();
    }

    pub fn set_repeat_one(&self, repeat: bool) {
        if let Ok(mut q) = self.queue.lock() {
            q.set_repeat_one(repeat);
        }
        (self.repaint)();
    }

    pub fn remove_at(&self, index: usize) {
        let outcome = self
            .queue
            .lock()
            .ok()
            .map(|mut q| {
                let res = q.remove(index);
                let next_url = q.current().map(|i| i.url.clone());
                (res, next_url)
            });

        if let Some((RemoveOutcome::RemovedCurrent { next_index }, next_url)) = outcome {
            match (next_index, next_url) {
                (Some(_), Some(url)) => {
                    if let Err(err) = self.load_into_mpv(&url) {
                        self.set_error(err);
                    }
                }
                _ => self.stop(),
            }
        }
        (self.repaint)();
    }

    pub fn clear_queue(&self) {
        if let Ok(mut q) = self.queue.lock() {
            q.clear();
        }
        self.stop();
        self.set_notice("File vidée");
        (self.repaint)();
    }

    pub fn process_mpv_events(&self) {
        let events = self
            .mpv
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(MpvController::drain_events))
            .unwrap_or_default();

        for event in events {
            match event {
                MpvEvent::TitleChanged(title) => {
                    if let Ok(mut q) = self.queue.lock() {
                        q.update_current_title(&title);
                    }
                }
                MpvEvent::TrackFinished => {
                    let next_url = self
                        .queue
                        .lock()
                        .ok()
                        .and_then(|mut q| q.advance().map(|i| i.url.clone()));
                    if let Some(url) = next_url
                        && let Err(err) = self.load_into_mpv(&url)
                    {
                        self.set_error(err);
                    }
                }
                MpvEvent::PlaybackError(reason) => {
                    self.set_error(format!(
                        "Erreur de lecture ({reason}). Vérifie le lien ou mets à jour yt-dlp."
                    ));
                }
                MpvEvent::Disconnected => {
                    self.set_error("Connexion perdue avec le moteur audio mpv.");
                }
            }
        }
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.mpv.lock()
            && let Some(ctrl) = guard.take()
        {
            ctrl.shutdown();
        }
    }

    pub fn set_error(&self, msg: impl Into<String>) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = Some(msg.into());
        }
    }

    pub fn clear_error(&self) {
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = None;
        }
    }

    fn set_notice(&self, msg: impl Into<String>) {
        if let Ok(mut guard) = self.status_notice.lock() {
            *guard = Some(msg.into());
        }
    }

    fn load_into_mpv(&self, url: &str) -> Result<(), String> {
        let guard = self
            .mpv
            .lock()
            .map_err(|_| "moteur audio indisponible".to_owned())?;
        let ctrl = guard
            .as_ref()
            .ok_or_else(|| "mpv n'est pas démarré".to_owned())?;
        ctrl.load(url).map_err(|e| e.to_string())?;
        let _ = ctrl.set_pause(false);
        Ok(())
    }
}
