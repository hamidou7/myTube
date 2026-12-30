use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use crate::clipboard;
use crate::engine::{BackendFactory, Engine, ErrorCallback};
use crate::favorites::{FavoriteStation, FavoritesStore};
use crate::media_keys::MediaKeysBridge;
use crate::mpv::{MpvController, check_ytdlp_available};
use crate::playback::{AudioBackend, BackendError, BackendEvent, PlaybackState, RepaintCallback};
use crate::queue::{PlayQueue, QueueItem, RemoveOutcome};
use crate::session::{Session, SessionItem, SessionStore};
use crate::url::{PLAYLIST_FALLBACK_PREFIX, YouTubeLink, parse_youtube_url};

/// Au-delà, c'est sans doute le réseau ou yt-dlp : inutile d'épuiser la file.
const MAX_CONSECUTIVE_FAILURES: u32 = 3;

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
    session: SessionStore,
    last_error: Option<String>,
    status_notice: Option<String>,
    /// Vrai entre une demande de lecture et le `FileStarted` correspondant : les
    /// événements reçus entre-temps concernent la piste précédente.
    awaiting_file_start: bool,
    consecutive_failures: u32,
}

pub struct PlayerService {
    engine: Arc<Engine>,
    state: Mutex<AppState>,
    media_keys: Mutex<Option<MediaKeysBridge>>,
    ytdlp_ready: bool,
    repaint: RepaintCallback,
}

impl PlayerService {
    pub fn new(repaint: RepaintCallback) -> Arc<Self> {
        let factory: BackendFactory = Arc::new(|cb| {
            MpvController::start(cb).map(|ctrl| Box::new(ctrl) as Box<dyn AudioBackend>)
        });
        Self::with_dependencies(
            factory,
            FavoritesStore::load_default(),
            SessionStore::load_default(),
            check_ytdlp_available(),
            repaint,
        )
    }

    pub fn with_dependencies(
        factory: BackendFactory,
        mut favorites: FavoritesStore,
        (session_store, session): (SessionStore, Session),
        ytdlp_ready: bool,
        repaint: RepaintCallback,
    ) -> Arc<Self> {
        let service = Arc::new_cyclic(|weak: &Weak<Self>| {
            let on_change: RepaintCallback = {
                let weak = Weak::clone(weak);
                Arc::new(move || {
                    if let Some(service) = weak.upgrade() {
                        service.process_backend_events();
                        service.refresh();
                    }
                })
            };
            let on_start_failed: ErrorCallback = {
                let weak = Weak::clone(weak);
                Arc::new(move |err| {
                    if let Some(service) = weak.upgrade() {
                        service.set_error(format!("Impossible de redémarrer mpv : {err}"));
                    }
                })
            };

            let mut queue = PlayQueue::new();
            for item in session.items {
                queue.enqueue(item.url, item.title, item.is_playlist);
            }
            if let Some(index) = session.current {
                queue.select(index);
            }
            queue.set_repeat_one(session.repeat_one);

            let last_error = favorites.take_load_warning();
            Self {
                engine: Arc::new(Engine::new(factory, on_change, on_start_failed)),
                state: Mutex::new(AppState {
                    queue,
                    favorites,
                    session: session_store,
                    last_error,
                    status_notice: None,
                    awaiting_file_start: false,
                    consecutive_failures: 0,
                }),
                media_keys: Mutex::new(None),
                ytdlp_ready,
                repaint,
            }
        });

        let _ = service.engine.set_volume(session.volume);
        let _ = service.engine.set_repeat(session.repeat_one);
        if let Err(err) = service.engine.start() {
            service.set_error(format!(
                "Moteur audio indisponible : {err}. Vérifie que mpv est installé."
            ));
        } else if !ytdlp_ready {
            service
                .set_error("yt-dlp est introuvable. Installe yt-dlp pour lire les liens YouTube.");
        }
        service
    }

    fn state(&self) -> MutexGuard<'_, AppState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn attach_media_keys(&self, bridge: MediaKeysBridge) {
        *self
            .media_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(bridge);
        self.sync_media_keys();
    }

    pub fn snapshot(&self) -> UiSnapshot {
        let playback = self.engine.snapshot();
        let mpv_ready = self.engine.is_ready();
        let st = self.state();
        let in_playlist = !st.awaiting_file_start;

        UiSnapshot {
            has_next: st.queue.has_next() || (in_playlist && playback.has_next_in_playlist()),
            has_previous: st.queue.has_previous()
                || (in_playlist && playback.has_previous_in_playlist()),
            playback,
            items: st.queue.items().to_vec(),
            current_index: st.queue.current_index(),
            current_is_favorite: st
                .queue
                .current()
                .is_some_and(|item| st.favorites.contains_url(&item.url)),
            favorites: st.favorites.items().to_vec(),
            repeat_one: st.queue.repeat_one(),
            mpv_ready,
            ytdlp_ready: self.ytdlp_ready,
            last_error: st.last_error.clone(),
            status_notice: st.status_notice.clone(),
        }
    }

    // --- Liens et favoris ---------------------------------------------------

    pub fn play_url_now(&self, raw: &str) -> Result<String, String> {
        let link = parse_link(raw)?;
        self.play_resolved_now(link.normalized_url, link.fallback_title, link.is_playlist)
    }

    pub fn enqueue_url(&self, raw: &str) -> Result<String, String> {
        let link = parse_link(raw)?;
        self.enqueue_resolved(link.normalized_url, link.fallback_title, link.is_playlist)
    }

    pub fn add_favorite_url(&self, raw: &str) -> Result<String, String> {
        let link = parse_link(raw)?;
        let title = link.fallback_title;
        {
            let mut st = self.state();
            if st.favorites.contains_url(&link.normalized_url) {
                st.status_notice = Some("Ce lien est déjà dans tes favoris".to_owned());
            } else {
                st.favorites
                    .upsert(link.normalized_url, title.clone(), link.is_playlist)
                    .map_err(|e| format!("Impossible de sauvegarder le favori : {e}"))?;
                st.status_notice = Some(format!("Ajouté aux favoris : {title}"));
            }
            st.last_error = None;
        }
        self.refresh();
        Ok(title)
    }

    pub fn paste_and_play(&self) {
        if let Err(err) = clipboard::read_text().and_then(|text| self.play_url_now(&text)) {
            self.set_error(err);
            self.refresh();
        }
    }

    pub fn toggle_favorite_current(&self) {
        let Some(item) = self.state().queue.current().cloned() else {
            return;
        };
        self.toggle_favorite_item(&item.url, &item.title, item.is_playlist);
    }

    pub fn toggle_favorite_item(&self, url: &str, title: &str, is_playlist: bool) {
        {
            let mut st = self.state();
            let outcome = if st.favorites.contains_url(url) {
                st.favorites
                    .remove_by_url(url)
                    .map(|_| format!("Retiré des favoris : {title}"))
            } else {
                st.favorites
                    .upsert(url, title, is_playlist)
                    .map(|_| format!("Ajouté aux favoris : {title}"))
            };
            match outcome {
                Ok(notice) => {
                    st.last_error = None;
                    st.status_notice = Some(notice);
                }
                Err(err) => {
                    st.last_error = Some(format!("Impossible de sauvegarder les favoris : {err}"));
                }
            }
        }
        self.refresh();
    }

    pub fn play_favorite(&self, index: usize) {
        let station = self.state().favorites.items().get(index).cloned();
        if let Some(fav) = station
            && let Err(err) = self.play_resolved_now(fav.url, fav.title, fav.is_playlist)
        {
            self.set_error(err);
            self.refresh();
        }
    }

    pub fn enqueue_favorite(&self, index: usize) {
        let station = self.state().favorites.items().get(index).cloned();
        if let Some(fav) = station
            && let Err(err) = self.enqueue_resolved(fav.url, fav.title, fav.is_playlist)
        {
            self.set_error(err);
            self.refresh();
        }
    }

    pub fn remove_favorite_at(&self, index: usize) {
        {
            let mut st = self.state();
            match st.favorites.remove_at(index) {
                Ok(Some(removed)) => {
                    st.status_notice = Some(format!("Favori supprimé : {}", removed.title));
                }
                Ok(None) => {}
                Err(err) => {
                    st.last_error =
                        Some(format!("Impossible de mettre à jour les favoris : {err}"));
                }
            }
        }
        self.refresh();
    }

    // --- Transport ------------------------------------------------------------

    pub fn select_index(&self, index: usize) {
        let url = self.state().queue.select(index).map(|i| i.url.clone());
        self.play_if_some(url);
    }

    pub fn toggle_pause(&self) {
        if self.engine.snapshot().idle {
            self.play_current();
        } else {
            self.command(|b| b.toggle_pause());
        }
    }

    pub fn play(&self) {
        if self.engine.snapshot().idle {
            self.play_current();
        } else {
            self.command(|b| b.set_pause(false));
        }
    }

    pub fn pause(&self) {
        self.command(|b| b.set_pause(true));
    }

    pub fn stop(&self) {
        let result = self.engine.stop();
        self.set_notice("Lecture arrêtée");
        self.report(result);
    }

    pub fn next(&self) {
        if self.in_playlist(PlaybackState::has_next_in_playlist) {
            self.command(|b| b.playlist_next());
            return;
        }
        let url = self.state().queue.advance().map(|i| i.url.clone());
        self.play_if_some(url);
    }

    pub fn previous(&self) {
        if self.in_playlist(PlaybackState::has_previous_in_playlist) {
            self.command(|b| b.playlist_previous());
            return;
        }
        let url = self.state().queue.previous().map(|i| i.url.clone());
        self.play_if_some(url);
    }

    pub fn seek(&self, seconds: f64) {
        self.command(|b| b.seek(seconds));
    }

    pub fn set_volume(&self, volume: f64) {
        let result = self.engine.set_volume(volume);
        self.report(result);
    }

    pub fn toggle_mute(&self) {
        self.command(|b| b.set_mute(!b.snapshot().muted));
    }

    pub fn set_repeat_one(&self, repeat: bool) {
        self.state().queue.set_repeat_one(repeat);
        let result = self.engine.set_repeat(repeat);
        self.save_session();
        self.report(result);
    }

    pub fn remove_at(&self, index: usize) {
        let (outcome, current_url) = {
            let mut st = self.state();
            let outcome = st.queue.remove(index);
            (outcome, st.queue.current().map(|i| i.url.clone()))
        };
        self.save_session();

        match outcome {
            RemoveOutcome::RemovedCurrent { next_index } => match (next_index, current_url) {
                (Some(_), Some(url)) if !self.engine.snapshot().idle => self.play_loaded(&url),
                _ => self.stop(),
            },
            RemoveOutcome::NotFound | RemoveOutcome::RemovedInactive => self.refresh(),
        }
    }

    pub fn clear_queue(&self) {
        self.state().queue.clear();
        self.save_session();
        let result = self.engine.stop();
        self.set_notice("File vidée");
        self.report(result);
    }

    // --- Événements du moteur ---------------------------------------------------

    pub fn process_backend_events(&self) {
        for event in self.engine.drain_events() {
            match event {
                BackendEvent::FileStarted => self.state().awaiting_file_start = false,
                BackendEvent::FileLoaded { title } => {
                    {
                        let mut st = self.state();
                        if st.awaiting_file_start {
                            continue;
                        }
                        st.consecutive_failures = 0;
                        if let Some(title) = title {
                            apply_title(&mut st, &title);
                        }
                    }
                    self.save_session();
                }
                BackendEvent::TitleChanged(title) => {
                    let mut st = self.state();
                    if !st.awaiting_file_start {
                        apply_title(&mut st, &title);
                    }
                }
                BackendEvent::Finished => self.on_finished(),
                BackendEvent::Failed(reason) => self.on_failed(&reason),
                BackendEvent::Disconnected => {
                    self.engine.discard();
                    self.set_error(
                        "Le moteur audio mpv s'est arrêté. Il redémarrera automatiquement à la prochaine lecture.",
                    );
                }
            }
        }
    }

    fn on_finished(&self) {
        let next_url = {
            let mut st = self.state();
            if st.awaiting_file_start {
                return;
            }
            let next = if st.queue.repeat_one() {
                st.queue.current()
            } else {
                st.queue.advance()
            };
            next.map(|i| i.url.clone())
        };
        if let Some(url) = next_url {
            self.load_or_report(&url);
        }
    }

    fn on_failed(&self, reason: &str) {
        log::error!("échec de lecture : {reason}");
        let next_url = {
            let mut st = self.state();
            if st.awaiting_file_start {
                return;
            }
            st.consecutive_failures += 1;
            let next = if st.consecutive_failures < MAX_CONSECUTIVE_FAILURES {
                st.queue.advance().map(|i| i.url.clone())
            } else {
                None
            };
            st.last_error = Some(if next.is_some() {
                format!("Piste illisible, passage à la suivante ({reason})")
            } else {
                format!("Erreur de lecture ({reason}). Vérifie le lien ou mets à jour yt-dlp.")
            });
            next
        };
        if let Some(url) = next_url {
            self.load_or_report(&url);
        }
    }

    pub fn sync_media_keys(&self) {
        let playback = self.engine.snapshot();
        let title = if !playback.idle && !playback.title.is_empty() {
            playback.title.clone()
        } else {
            self.state()
                .queue
                .current()
                .map(|i| i.title.clone())
                .unwrap_or_default()
        };

        let mut guard = self
            .media_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(bridge) = guard.as_mut() {
            bridge.sync(&title, &playback);
        }
    }

    pub fn save_session(&self) {
        let volume = self.engine.volume();
        let st = self.state();
        let session = Session {
            volume,
            repeat_one: st.queue.repeat_one(),
            current: st.queue.current_index(),
            items: st
                .queue
                .items()
                .iter()
                .map(|item| SessionItem {
                    url: item.url.clone(),
                    title: item.title.clone(),
                    is_playlist: item.is_playlist,
                })
                .collect(),
        };
        if let Err(err) = st.session.save(&session) {
            log::error!("session non sauvegardée : {err}");
        }
    }

    pub fn shutdown(&self) {
        self.save_session();
        self.engine.shutdown();
    }

    pub fn set_error(&self, msg: impl Into<String>) {
        self.state().last_error = Some(msg.into());
    }

    pub fn clear_error(&self) {
        self.state().last_error = None;
    }

    fn set_notice(&self, msg: impl Into<String>) {
        self.state().status_notice = Some(msg.into());
    }

    // --- Interne ------------------------------------------------------------------

    fn refresh(&self) {
        self.sync_media_keys();
        (self.repaint)();
    }

    fn report(&self, result: Result<(), BackendError>) {
        if let Err(err) = result {
            log::error!("{err}");
            self.set_error(format!("Erreur du moteur audio : {err}"));
        }
        self.refresh();
    }

    fn command(&self, op: impl FnOnce(&dyn AudioBackend) -> Result<(), BackendError>) {
        let result = self.engine.with(op);
        self.report(result);
    }

    fn in_playlist(&self, check: fn(&PlaybackState) -> bool) -> bool {
        !self.state().awaiting_file_start && check(&self.engine.snapshot())
    }

    fn play_current(&self) {
        let url = {
            let mut st = self.state();
            if st.queue.current().is_none() {
                st.queue.advance();
            }
            st.queue.current().map(|i| i.url.clone())
        };
        self.play_if_some(url);
    }

    fn play_if_some(&self, url: Option<String>) {
        if let Some(url) = url {
            self.play_loaded(&url);
        }
    }

    /// Lecture demandée par l'utilisateur : repart d'un état sans erreur.
    fn play_loaded(&self, url: &str) {
        {
            let mut st = self.state();
            st.last_error = None;
            st.consecutive_failures = 0;
        }
        self.load_or_report(url);
    }

    fn load_or_report(&self, url: &str) {
        let result = self.load(url);
        self.save_session();
        self.report(result);
    }

    fn load(&self, url: &str) -> Result<(), BackendError> {
        self.state().awaiting_file_start = true;
        self.engine.load(url)
    }

    fn play_resolved_now(
        &self,
        url: String,
        title: String,
        is_playlist: bool,
    ) -> Result<String, String> {
        self.state()
            .queue
            .play_now(url.as_str(), title.as_str(), is_playlist);
        self.start_requested(&url, &title)?;
        Ok(title)
    }

    fn enqueue_resolved(
        &self,
        url: String,
        title: String,
        is_playlist: bool,
    ) -> Result<String, String> {
        let start_now = {
            let mut st = self.state();
            let index = st.queue.enqueue(url.as_str(), title.as_str(), is_playlist);
            let start_now = st.queue.current().is_none();
            if start_now {
                st.queue.select(index);
            }
            start_now
        };

        if start_now {
            self.start_requested(&url, &title)?;
        } else {
            self.set_notice(format!("Ajouté à la file : {title}"));
            self.clear_error();
            self.save_session();
            self.refresh();
        }
        Ok(title)
    }

    fn start_requested(&self, url: &str, title: &str) -> Result<(), String> {
        self.save_session();
        self.load(url).map_err(|e| e.to_string())?;
        {
            let mut st = self.state();
            st.last_error = None;
            st.consecutive_failures = 0;
            st.status_notice = Some(format!("Lecture : {title}"));
        }
        self.refresh();
        Ok(())
    }
}

fn parse_link(raw: &str) -> Result<YouTubeLink, String> {
    parse_youtube_url(raw).map_err(|err| format!("Lien refusé : {err}."))
}

/// Reporte le titre annoncé par le moteur sur la file et sur le favori associé.
fn apply_title(st: &mut AppState, title: &str) {
    let Some(item) = st.queue.current().cloned() else {
        return;
    };
    // mpv se rabat sur la fin de l'URL tant que yt-dlp n'a pas donné de titre.
    if item.url.ends_with(title) {
        return;
    }

    if let Some(resolved) = resolve_title(&item.title, item.is_playlist, title) {
        st.queue.update_current_title(&resolved);
    }
    let favorite_title = st
        .favorites
        .title_of(&item.url)
        .and_then(|current| resolve_title(current, item.is_playlist, title));
    if let Some(resolved) = favorite_title
        && let Err(err) = st.favorites.upsert(item.url, resolved, item.is_playlist)
    {
        log::error!("titre du favori non sauvegardé : {err}");
    }
}

/// Une playlist garde son nom : elle ne suit pas la piste en cours. Seul son nom
/// provisoire est remplacé, une fois, à partir de la première piste lue.
fn resolve_title(current: &str, is_playlist: bool, track: &str) -> Option<String> {
    let resolved = if !is_playlist {
        track.to_owned()
    } else if current.starts_with(PLAYLIST_FALLBACK_PREFIX) {
        format!("Playlist · {track}")
    } else {
        return None;
    };
    (resolved != current).then_some(resolved)
}
