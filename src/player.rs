use std::sync::{Arc, Mutex, Weak};

use crate::favorites::{FavoriteStation, FavoritesStore};
use crate::media_keys::MediaKeysBridge;
use crate::mpv::protocol::{MpvEvent, PlaybackState};
use crate::mpv::{AudioBackend, MpvController, MpvError, RepaintCallback, check_ytdlp_available};
use crate::queue::{PlayQueue, QueueItem, RemoveOutcome};
use crate::url::parse_youtube_url;

type BackendFactory = Arc<dyn Fn(Option<RepaintCallback>) -> Result<Box<dyn AudioBackend>, MpvError> + Send + Sync>;

#[derive(Debug, Clone)]
pub struct UiSnapshot {
    pub playback: PlaybackState,
    pub items: Vec<QueueItem>,
    pub current_index: Option<usize>,
    pub current_is_favorite: bool,
    pub favorites: Vec<FavoriteStation>,
    pub repeat_one: bool,
    pub has_next: bool,
    pub has_previous: bool,
    pub mpv_ready: bool,
    pub ytdlp_ready: bool,
    pub last_error: Option<String>,
    pub status_notice: Option<String>,
}

struct AppState {
    queue: PlayQueue,
    favorites: FavoritesStore,
    last_error: Option<String>,
    status_notice: Option<String>,
    awaiting_file_start: bool,
}

pub struct PlayerService {
    backend: Mutex<Option<Box<dyn AudioBackend>>>,
    factory: BackendFactory,
    state: Mutex<AppState>,
    media_keys: Mutex<Option<MediaKeysBridge>>,
    ytdlp_ready: bool,
    repaint: RepaintCallback,
    on_backend_change: Mutex<Option<RepaintCallback>>,
}

impl PlayerService {
    pub fn new(repaint: RepaintCallback) -> Arc<Self> {
        let factory: BackendFactory = Arc::new(|cb| {
            MpvController::start(cb).map(|ctrl| Box::new(ctrl) as Box<dyn AudioBackend>)
        });
        Self::with_dependencies(
            factory,
            FavoritesStore::load_default(),
            check_ytdlp_available(),
            repaint,
        )
    }

    pub fn with_dependencies(
        factory: BackendFactory,
        favorites: FavoritesStore,
        ytdlp_ready: bool,
        repaint: RepaintCallback,
    ) -> Arc<Self> {
        Arc::new_cyclic(|weak: &Weak<Self>| {
            let weak_cb = Weak::clone(weak);
            let repaint_cb = Arc::clone(&repaint);
            let on_change: RepaintCallback = Arc::new(move || {
                if let Some(svc) = weak_cb.upgrade() {
                    svc.process_backend_events();
                    svc.sync_media_keys();
                }
                repaint_cb();
            });

            let mut initial_error = None;
            let backend = match factory(Some(Arc::clone(&on_change))) {
                Ok(b) => Some(b),
                Err(err) => {
                    initial_error = Some(format!(
                        "Moteur audio indisponible : {err}. Vérifie que mpv est installé."
                    ));
                    None
                }
            };

            if initial_error.is_none() && !ytdlp_ready {
                initial_error = Some(
                    "yt-dlp est introuvable. Installe yt-dlp pour lire les liens YouTube."
                        .to_owned(),
                );
            }

            Self {
                backend: Mutex::new(backend),
                factory,
                state: Mutex::new(AppState {
                    queue: PlayQueue::new(),
                    favorites,
                    last_error: initial_error,
                    status_notice: None,
                    awaiting_file_start: false,
                }),
                media_keys: Mutex::new(None),
                ytdlp_ready,
                repaint,
                on_backend_change: Mutex::new(Some(on_change)),
            }
        })
    }

    pub fn attach_media_keys(&self, bridge: MediaKeysBridge) {
        if let Ok(mut guard) = self.media_keys.lock() {
            *guard = Some(bridge);
        }
        self.sync_media_keys();
    }

    pub fn snapshot(&self) -> UiSnapshot {
        let (playback, mpv_ready) = match self.backend.lock() {
            Ok(guard) => match guard.as_ref() {
                Some(b) => (b.snapshot(), true),
                None => (PlaybackState::default(), false),
            },
            Err(_) => (PlaybackState::default(), false),
        };

        let Ok(st) = self.state.lock() else {
            return UiSnapshot {
                playback,
                items: Vec::new(),
                current_index: None,
                current_is_favorite: false,
                favorites: Vec::new(),
                repeat_one: false,
                has_next: false,
                has_previous: false,
                mpv_ready,
                ytdlp_ready: self.ytdlp_ready,
                last_error: None,
                status_notice: None,
            };
        };

        let current_url = st.queue.current().map(|i| i.url.as_str());
        let current_is_favorite = current_url.is_some_and(|u| st.favorites.contains_url(u));

        UiSnapshot {
            playback,
            items: st.queue.items().to_vec(),
            current_index: st.queue.current_index(),
            current_is_favorite,
            favorites: st.favorites.items().to_vec(),
            repeat_one: st.queue.repeat_one(),
            has_next: st.queue.has_next(),
            has_previous: st.queue.has_previous(),
            mpv_ready,
            ytdlp_ready: self.ytdlp_ready,
            last_error: st.last_error.clone(),
            status_notice: st.status_notice.clone(),
        }
    }

    pub fn play_url_now(&self, raw: &str) -> Result<String, String> {
        let parsed = parse_youtube_url(raw).map_err(|e| e.to_string())?;
        self.play_resolved_now(
            parsed.normalized_url,
            parsed.fallback_title,
            parsed.is_playlist,
        )
    }

    pub fn enqueue_url(&self, raw: &str) -> Result<String, String> {
        let parsed = parse_youtube_url(raw).map_err(|e| e.to_string())?;
        self.enqueue_resolved(
            parsed.normalized_url,
            parsed.fallback_title,
            parsed.is_playlist,
        )
    }

    pub fn add_favorite_url(&self, raw: &str) -> Result<String, String> {
        let parsed = parse_youtube_url(raw).map_err(|e| e.to_string())?;
        {
            let mut st = self
                .state
                .lock()
                .map_err(|_| "stockage des favoris indisponible".to_owned())?;
            st.favorites
                .upsert(
                    parsed.normalized_url,
                    parsed.fallback_title.clone(),
                    parsed.is_playlist,
                )
                .map_err(|e| format!("Impossible de sauvegarder le favori : {e}"))?;
            st.last_error = None;
            st.status_notice = Some(format!("Ajouté aux favoris : {}", parsed.fallback_title));
        }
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

    pub fn toggle_favorite_current(&self) {
        let live_title = self
            .backend
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|b| b.snapshot().title))
            .filter(|t| !t.trim().is_empty());

        let current = self
            .state
            .lock()
            .ok()
            .and_then(|st| st.queue.current().cloned());
        let Some(item) = current else {
            return;
        };
        let title = live_title.unwrap_or(item.title);
        self.toggle_favorite_item(&item.url, &title, item.is_playlist);
    }

    pub fn toggle_favorite_item(&self, url: &str, title: &str, is_playlist: bool) {
        if let Ok(mut st) = self.state.lock() {
            let outcome = if st.favorites.contains_url(url) {
                st.favorites.remove_by_url(url).map(|_| false)
            } else {
                st.favorites.upsert(url, title, is_playlist).map(|_| true)
            };

            match outcome {
                Ok(true) => {
                    st.last_error = None;
                    st.status_notice = Some(format!("Ajouté aux favoris : {title}"));
                }
                Ok(false) => {
                    st.last_error = None;
                    st.status_notice = Some(format!("Retiré des favoris : {title}"));
                }
                Err(err) => {
                    st.last_error = Some(format!("Impossible de sauvegarder les favoris : {err}"));
                }
            }
        }
        (self.repaint)();
    }

    pub fn play_favorite(&self, index: usize) {
        let station = self
            .state
            .lock()
            .ok()
            .and_then(|st| st.favorites.items().get(index).cloned());
        if let Some(fav) = station
            && let Err(err) = self.play_resolved_now(fav.url, fav.title, fav.is_playlist)
        {
            self.set_error(err);
            (self.repaint)();
        }
    }

    pub fn enqueue_favorite(&self, index: usize) {
        let station = self
            .state
            .lock()
            .ok()
            .and_then(|st| st.favorites.items().get(index).cloned());
        if let Some(fav) = station
            && let Err(err) = self.enqueue_resolved(fav.url, fav.title, fav.is_playlist)
        {
            self.set_error(err);
            (self.repaint)();
        }
    }

    pub fn remove_favorite_at(&self, index: usize) {
        if let Ok(mut st) = self.state.lock() {
            match st.favorites.remove_at(index) {
                Ok(Some(removed)) => {
                    st.status_notice = Some(format!("Favori supprimé : {}", removed.title));
                }
                Ok(None) => {}
                Err(err) => {
                    st.last_error = Some(format!("Impossible de mettre à jour les favoris : {err}"));
                }
            }
        }
        (self.repaint)();
    }

    pub fn select_index(&self, index: usize) {
        let url = self
            .state
            .lock()
            .ok()
            .and_then(|mut st| st.queue.select(index).map(|i| i.url.clone()));
        if let Some(url) = url {
            self.load_or_report(&url);
        }
    }

    pub fn toggle_pause(&self) {
        let idle = self
            .backend
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|b| b.snapshot().idle))
            .unwrap_or(true);

        if idle {
            let to_play = self.state.lock().ok().and_then(|mut st| {
                st.queue
                    .current()
                    .map(|i| i.url.clone())
                    .or_else(|| st.queue.advance().map(|i| i.url.clone()))
            });
            if let Some(url) = to_play {
                self.load_or_report(&url);
            }
        } else {
            self.with_backend(|b| b.toggle_pause());
        }
    }

    pub fn set_pause(&self, paused: bool) {
        self.with_backend(|b| b.set_pause(paused));
    }

    pub fn stop(&self) {
        self.with_backend(|b| b.stop());
        self.set_notice("Lecture arrêtée");
        (self.repaint)();
    }

    pub fn next(&self) {
        let next_url = self
            .state
            .lock()
            .ok()
            .and_then(|mut st| st.queue.advance().map(|i| i.url.clone()));
        if let Some(url) = next_url {
            self.load_or_report(&url);
        }
    }

    pub fn previous(&self) {
        let prev_url = self
            .state
            .lock()
            .ok()
            .and_then(|mut st| st.queue.previous().map(|i| i.url.clone()));
        if let Some(url) = prev_url {
            self.load_or_report(&url);
        }
    }

    pub fn seek(&self, seconds: f64) {
        self.with_backend(|b| b.seek(seconds));
    }

    pub fn set_volume(&self, volume: f64) {
        self.with_backend(|b| b.set_volume(volume));
    }

    pub fn toggle_mute(&self) {
        self.with_backend(|b| {
            let muted = b.snapshot().muted;
            b.set_mute(!muted)
        });
    }

    pub fn set_repeat_one(&self, repeat: bool) {
        if let Ok(mut st) = self.state.lock() {
            st.queue.set_repeat_one(repeat);
        }
        (self.repaint)();
    }

    pub fn remove_at(&self, index: usize) {
        let outcome = self.state.lock().ok().map(|mut st| {
            let res = st.queue.remove(index);
            let next_url = st.queue.current().map(|i| i.url.clone());
            (res, next_url)
        });

        if let Some((RemoveOutcome::RemovedCurrent { next_index }, next_url)) = outcome {
            match (next_index, next_url) {
                (Some(_), Some(url)) => self.load_or_report(&url),
                _ => self.stop(),
            }
        } else {
            (self.repaint)();
        }
    }

    pub fn clear_queue(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.queue.clear();
            st.status_notice = Some("File vidée".to_owned());
        }
        self.with_backend(|b| b.stop());
    }

    pub fn process_backend_events(&self) {
        let events = self
            .backend
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|b| b.drain_events()))
            .unwrap_or_default();

        for event in events {
            match event {
                MpvEvent::FileStarted => {
                    if let Ok(mut st) = self.state.lock() {
                        st.awaiting_file_start = false;
                    }
                }
                MpvEvent::TitleChanged(title) => {
                    if let Ok(mut st) = self.state.lock() {
                        if st.awaiting_file_start {
                            continue;
                        }
                        st.queue.update_current_title(&title);
                        if let Some((url, is_playlist)) =
                            st.queue.current().map(|i| (i.url.clone(), i.is_playlist))
                            && st.favorites.contains_url(&url)
                        {
                            let _ = st.favorites.upsert(url, title, is_playlist);
                        }
                    }
                }
                MpvEvent::TrackFinished => {
                    let next_url = self
                        .state
                        .lock()
                        .ok()
                        .and_then(|mut st| st.queue.advance().map(|i| i.url.clone()));
                    if let Some(url) = next_url {
                        self.load_or_report(&url);
                    }
                }
                MpvEvent::PlaybackError(reason) => {
                    self.set_error(format!(
                        "Erreur de lecture ({reason}). Vérifie le lien ou mets à jour yt-dlp."
                    ));
                }
                MpvEvent::Disconnected => {
                    if let Ok(mut guard) = self.backend.lock() {
                        *guard = None;
                    }
                    self.set_error(
                        "Le moteur audio mpv s'est arrêté. Il redémarrera automatiquement à la prochaine lecture.",
                    );
                }
            }
        }
    }

    pub fn sync_media_keys(&self) {
        let playback = self
            .backend
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|b| b.snapshot()))
            .unwrap_or_default();

        let title = if !playback.idle && !playback.title.is_empty() {
            playback.title.clone()
        } else {
            self.state
                .lock()
                .ok()
                .and_then(|st| st.queue.current().map(|i| i.title.clone()))
                .unwrap_or_default()
        };

        if let Ok(mut guard) = self.media_keys.lock()
            && let Some(bridge) = guard.as_mut()
        {
            bridge.sync(&title, &playback);
        }
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.backend.lock()
            && let Some(backend) = guard.take()
        {
            backend.shutdown();
        }
    }

    pub fn set_error(&self, msg: impl Into<String>) {
        if let Ok(mut st) = self.state.lock() {
            st.last_error = Some(msg.into());
        }
    }

    pub fn clear_error(&self) {
        if let Ok(mut st) = self.state.lock() {
            st.last_error = None;
        }
    }

    fn set_notice(&self, msg: impl Into<String>) {
        if let Ok(mut st) = self.state.lock() {
            st.status_notice = Some(msg.into());
        }
    }

    fn with_backend(&self, op: impl FnOnce(&dyn AudioBackend) -> Result<(), MpvError>) {
        let err_msg = match self.backend.lock() {
            Ok(guard) => guard
                .as_ref()
                .and_then(|b| op(b.as_ref()).err().map(|e| e.to_string())),
            Err(_) => Some("moteur audio indisponible".to_owned()),
        };
        if let Some(msg) = err_msg {
            self.set_error(msg);
        }
        self.sync_media_keys();
        (self.repaint)();
    }

    fn load_or_report(&self, url: &str) {
        if let Err(err) = self.load_into_backend(url) {
            self.set_error(err);
        } else {
            self.clear_error();
        }
        self.sync_media_keys();
        (self.repaint)();
    }

    fn play_resolved_now(
        &self,
        url: String,
        title: String,
        is_playlist: bool,
    ) -> Result<String, String> {
        let url_to_play = {
            let mut st = self
                .state
                .lock()
                .map_err(|_| "file d'attente indisponible".to_owned())?;
            st.queue.play_now(url, title.clone(), is_playlist).url.clone()
        };

        self.load_into_backend(&url_to_play)?;
        if let Ok(mut st) = self.state.lock() {
            st.last_error = None;
            st.status_notice = Some(format!("Lecture : {title}"));
        }
        self.sync_media_keys();
        (self.repaint)();
        Ok(title)
    }

    fn enqueue_resolved(
        &self,
        url: String,
        title: String,
        is_playlist: bool,
    ) -> Result<String, String> {
        let start_immediately = {
            let mut st = self
                .state
                .lock()
                .map_err(|_| "file d'attente indisponible".to_owned())?;
            let idx = st.queue.enqueue(url, title.clone(), is_playlist);
            if st.queue.current().is_none() {
                st.queue.select(idx).map(|item| item.url.clone())
            } else {
                None
            }
        };

        if let Some(next_url) = start_immediately {
            self.load_into_backend(&next_url)?;
            self.set_notice(format!("Lecture : {title}"));
        } else {
            self.set_notice(format!("Ajouté à la file : {title}"));
        }

        self.clear_error();
        self.sync_media_keys();
        (self.repaint)();
        Ok(title)
    }

    fn load_into_backend(&self, url: &str) -> Result<(), String> {
        if let Ok(mut st) = self.state.lock() {
            st.awaiting_file_start = true;
        }

        let mut guard = self
            .backend
            .lock()
            .map_err(|_| "moteur audio indisponible".to_owned())?;

        if guard.is_none() {
            let cb = self
                .on_backend_change
                .lock()
                .ok()
                .and_then(|g| g.clone());
            let restarted = (self.factory)(cb).map_err(|e| {
                format!("Impossible de redémarrer mpv : {e}")
            })?;
            *guard = Some(restarted);
        }

        let backend = guard
            .as_ref()
            .ok_or_else(|| "mpv n'est pas démarré".to_owned())?;
        if let Err(err) = backend.load(url) {
            *guard = None;
            return Err(err.to_string());
        }
        let _ = backend.set_pause(false);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct FakeAudioBackend {
        loaded: Arc<Mutex<Vec<String>>>,
        events: Arc<Mutex<Vec<MpvEvent>>>,
        playback: Arc<Mutex<PlaybackState>>,
    }

    impl AudioBackend for FakeAudioBackend {
        fn snapshot(&self) -> PlaybackState {
            self.playback.lock().unwrap().clone()
        }

        fn drain_events(&self) -> Vec<MpvEvent> {
            let mut evs = self.events.lock().unwrap();
            std::mem::take(&mut *evs)
        }

        fn load(&self, url: &str) -> Result<(), MpvError> {
            self.loaded.lock().unwrap().push(url.to_owned());
            let mut pb = self.playback.lock().unwrap();
            pb.idle = false;
            Ok(())
        }

        fn set_pause(&self, paused: bool) -> Result<(), MpvError> {
            self.playback.lock().unwrap().paused = paused;
            Ok(())
        }

        fn toggle_pause(&self) -> Result<(), MpvError> {
            let mut pb = self.playback.lock().unwrap();
            pb.paused = !pb.paused;
            Ok(())
        }

        fn stop(&self) -> Result<(), MpvError> {
            self.playback.lock().unwrap().idle = true;
            Ok(())
        }

        fn seek(&self, seconds: f64) -> Result<(), MpvError> {
            self.playback.lock().unwrap().position_secs = seconds;
            Ok(())
        }

        fn set_volume(&self, volume: f64) -> Result<(), MpvError> {
            self.playback.lock().unwrap().volume = volume;
            Ok(())
        }

        fn set_mute(&self, muted: bool) -> Result<(), MpvError> {
            self.playback.lock().unwrap().muted = muted;
            Ok(())
        }

        fn shutdown(&self) {}
    }

    struct Harness {
        service: Arc<PlayerService>,
        loaded: Arc<Mutex<Vec<String>>>,
        events: Arc<Mutex<Vec<MpvEvent>>>,
        starts: Arc<AtomicUsize>,
    }

    fn make_harness() -> Harness {
        let loaded = Arc::new(Mutex::new(Vec::new()));
        let events = Arc::new(Mutex::new(Vec::new()));
        let playback = Arc::new(Mutex::new(PlaybackState::default()));
        let starts = Arc::new(AtomicUsize::new(0));

        let loaded_c = Arc::clone(&loaded);
        let events_c = Arc::clone(&events);
        let playback_c = Arc::clone(&playback);
        let starts_c = Arc::clone(&starts);

        let factory: BackendFactory = Arc::new(move |_| {
            starts_c.fetch_add(1, Ordering::SeqCst);
            Ok(Box::new(FakeAudioBackend {
                loaded: Arc::clone(&loaded_c),
                events: Arc::clone(&events_c),
                playback: Arc::clone(&playback_c),
            }))
        });

        let repaint: RepaintCallback = Arc::new(|| {});
        let service = PlayerService::with_dependencies(
            factory,
            FavoritesStore::default(),
            true,
            repaint,
        );

        Harness {
            service,
            loaded,
            events,
            starts,
        }
    }

    #[test]
    fn auto_advances_on_track_finished() {
        let h = make_harness();
        h.service.enqueue_url("https://youtu.be/aaa").unwrap();
        h.service.enqueue_url("https://youtu.be/bbb").unwrap();
        assert_eq!(h.loaded.lock().unwrap().as_slice(), &["https://youtu.be/aaa"]);

        h.events.lock().unwrap().push(MpvEvent::TrackFinished);
        h.service.process_backend_events();
        assert_eq!(
            h.loaded.lock().unwrap().as_slice(),
            &["https://youtu.be/aaa", "https://youtu.be/bbb"]
        );
    }

    #[test]
    fn ignores_stale_title_before_file_started_and_updates_favorite_after() {
        let h = make_harness();
        h.service.add_favorite_url("https://youtu.be/bbb").unwrap();
        h.service.play_url_now("https://youtu.be/bbb").unwrap();

        h.events
            .lock()
            .unwrap()
            .push(MpvEvent::TitleChanged("Stale Track A".to_owned()));
        h.service.process_backend_events();
        assert_eq!(h.service.snapshot().favorites[0].title, "YouTube (bbb)");

        {
            let mut evs = h.events.lock().unwrap();
            evs.push(MpvEvent::FileStarted);
            evs.push(MpvEvent::TitleChanged("Real Track B".to_owned()));
        }
        h.service.process_backend_events();
        let snap = h.service.snapshot();
        assert_eq!(snap.items[0].title, "Real Track B");
        assert_eq!(snap.favorites[0].title, "Real Track B");
    }

    #[test]
    fn restarts_backend_lazily_after_disconnect() {
        let h = make_harness();
        assert_eq!(h.starts.load(Ordering::SeqCst), 1);

        h.events.lock().unwrap().push(MpvEvent::Disconnected);
        h.service.process_backend_events();
        assert!(!h.service.snapshot().mpv_ready);

        h.service.play_url_now("https://youtu.be/ccc").unwrap();
        assert_eq!(h.starts.load(Ordering::SeqCst), 2);
        assert!(h.service.snapshot().mpv_ready);
    }

    #[test]
    fn removing_active_track_loads_next_or_stops() {
        let h = make_harness();
        h.service.enqueue_url("https://youtu.be/111").unwrap();
        h.service.enqueue_url("https://youtu.be/222").unwrap();

        h.service.remove_at(0);
        assert_eq!(
            h.loaded.lock().unwrap().as_slice(),
            &["https://youtu.be/111", "https://youtu.be/222"]
        );

        h.service.remove_at(0);
        assert!(h.service.snapshot().items.is_empty());
        assert!(h.service.snapshot().playback.idle);
    }
}
