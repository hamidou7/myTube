use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use std::thread;
use std::time::{Duration, Instant};

use mytube::engine::BackendFactory;
use mytube::favorites::FavoritesStore;
use mytube::playback::{AudioBackend, BackendError, BackendEvent, PlaybackState, RepaintCallback};
use mytube::player::PlayerService;
use mytube::session::{Session, SessionItem, SessionStore};

struct FakeAudioBackend {
    loaded: Arc<Mutex<Vec<String>>>,
    events: Arc<Mutex<Vec<BackendEvent>>>,
    playback: Arc<Mutex<PlaybackState>>,
    fail_next_load: Arc<AtomicBool>,
    commands: Arc<Mutex<Vec<String>>>,
}

impl AudioBackend for FakeAudioBackend {
    fn snapshot(&self) -> PlaybackState {
        self.playback.lock().unwrap().clone()
    }

    fn drain_events(&self) -> Vec<BackendEvent> {
        let mut evs = self.events.lock().unwrap();
        std::mem::take(&mut *evs)
    }

    fn load(&self, url: &str) -> Result<(), BackendError> {
        if self.fail_next_load.swap(false, Ordering::SeqCst) {
            return Err(BackendError::WriteFailed("broken pipe".to_owned()));
        }
        self.loaded.lock().unwrap().push(url.to_owned());
        let mut pb = self.playback.lock().unwrap();
        pb.idle = false;
        pb.paused = false;
        Ok(())
    }

    fn set_pause(&self, paused: bool) -> Result<(), BackendError> {
        self.playback.lock().unwrap().paused = paused;
        Ok(())
    }

    fn toggle_pause(&self) -> Result<(), BackendError> {
        let mut pb = self.playback.lock().unwrap();
        pb.paused = !pb.paused;
        Ok(())
    }

    fn stop(&self) -> Result<(), BackendError> {
        self.playback.lock().unwrap().idle = true;
        Ok(())
    }

    fn seek(&self, seconds: f64) -> Result<(), BackendError> {
        self.playback.lock().unwrap().position_secs = seconds;
        Ok(())
    }

    fn set_volume(&self, volume: f64) -> Result<(), BackendError> {
        self.playback.lock().unwrap().volume = volume;
        Ok(())
    }

    fn set_mute(&self, muted: bool) -> Result<(), BackendError> {
        self.playback.lock().unwrap().muted = muted;
        Ok(())
    }

    fn set_repeat(&self, repeat: bool) -> Result<(), BackendError> {
        self.commands
            .lock()
            .unwrap()
            .push(format!("repeat {repeat}"));
        Ok(())
    }

    fn playlist_next(&self) -> Result<(), BackendError> {
        self.commands.lock().unwrap().push("playlist-next".into());
        Ok(())
    }

    fn playlist_previous(&self) -> Result<(), BackendError> {
        self.commands.lock().unwrap().push("playlist-prev".into());
        Ok(())
    }

    fn shutdown(&self) {}
}

struct Harness {
    service: Arc<PlayerService>,
    loaded: Arc<Mutex<Vec<String>>>,
    events: Arc<Mutex<Vec<BackendEvent>>>,
    playback: Arc<Mutex<PlaybackState>>,
    starts: Arc<AtomicUsize>,
    fail_next_load: Arc<AtomicBool>,
    commands: Arc<Mutex<Vec<String>>>,
}

impl Harness {
    fn emit(&self, events: impl IntoIterator<Item = BackendEvent>) {
        self.events.lock().unwrap().extend(events);
        self.service.process_backend_events();
    }

    /// Ce que mpv envoie lorsqu'une piste démarre normalement.
    fn emit_loaded(&self, title: &str) {
        self.emit([
            BackendEvent::FileStarted,
            BackendEvent::FileLoaded {
                title: Some(title.to_owned()),
            },
        ]);
    }

    fn loaded(&self) -> Vec<String> {
        self.loaded.lock().unwrap().clone()
    }

    fn wait_until_ready(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.service.snapshot().mpv_ready {
            assert!(Instant::now() < deadline, "backend did not restart");
            thread::sleep(Duration::from_millis(5));
        }
    }
}

fn make_harness() -> Harness {
    make_harness_with(Session::default())
}

fn make_harness_with(session: Session) -> Harness {
    let loaded = Arc::new(Mutex::new(Vec::new()));
    let events = Arc::new(Mutex::new(Vec::new()));
    let playback = Arc::new(Mutex::new(PlaybackState::default()));
    let starts = Arc::new(AtomicUsize::new(0));
    let fail_next_load = Arc::new(AtomicBool::new(false));

    let commands = Arc::new(Mutex::new(Vec::new()));

    let commands_c = Arc::clone(&commands);
    let loaded_c = Arc::clone(&loaded);
    let events_c = Arc::clone(&events);
    let playback_c = Arc::clone(&playback);
    let starts_c = Arc::clone(&starts);
    let fail_c = Arc::clone(&fail_next_load);

    let factory: BackendFactory = Arc::new(move |_| {
        starts_c.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(FakeAudioBackend {
            loaded: Arc::clone(&loaded_c),
            events: Arc::clone(&events_c),
            playback: Arc::clone(&playback_c),
            fail_next_load: Arc::clone(&fail_c),
            commands: Arc::clone(&commands_c),
        }))
    });

    let repaint: RepaintCallback = Arc::new(|| {});
    let service = PlayerService::with_dependencies(
        factory,
        FavoritesStore::default(),
        (SessionStore::default(), session),
        true,
        repaint,
    );

    Harness {
        service,
        loaded,
        events,
        playback,
        starts,
        fail_next_load,
        commands,
    }
}

#[test]
fn auto_advances_when_the_engine_is_finished() {
    let h = make_harness();
    h.service.enqueue_url("https://youtu.be/aaa").unwrap();
    h.service.enqueue_url("https://youtu.be/bbb").unwrap();
    assert_eq!(h.loaded(), ["https://youtu.be/aaa"]);

    h.emit_loaded("A");
    h.emit([BackendEvent::Finished]);
    assert_eq!(h.loaded(), ["https://youtu.be/aaa", "https://youtu.be/bbb"]);
}

#[test]
fn end_of_the_previous_track_does_not_skip_the_one_just_requested() {
    let h = make_harness();
    h.service.enqueue_url("https://youtu.be/aaa").unwrap();
    h.service.enqueue_url("https://youtu.be/bbb").unwrap();
    h.emit_loaded("A");

    h.service.play_url_now("https://youtu.be/now").unwrap();
    h.emit([BackendEvent::Finished]);
    assert_eq!(h.loaded(), ["https://youtu.be/aaa", "https://youtu.be/now"]);
}

#[test]
fn unplayable_tracks_are_skipped_until_the_failure_limit() {
    let h = make_harness();
    for id in ["a1", "a2", "a3", "a4", "a5"] {
        h.service
            .enqueue_url(&format!("https://youtu.be/{id}"))
            .unwrap();
    }
    let fail = || {
        h.emit([
            BackendEvent::FileStarted,
            BackendEvent::Failed("Video unavailable".to_owned()),
        ]);
    };

    fail();
    assert_eq!(h.loaded().len(), 2);
    let error = h.service.snapshot().last_error.unwrap();
    assert!(error.contains("Video unavailable"));

    fail();
    fail();
    assert_eq!(h.loaded().len(), 3, "should stop after three failures");
}

#[test]
fn repeat_replays_the_track_but_next_still_skips_it() {
    let h = make_harness();
    h.service.enqueue_url("https://youtu.be/aaa").unwrap();
    h.service.enqueue_url("https://youtu.be/bbb").unwrap();
    h.service.set_repeat_one(true);
    assert_eq!(
        h.commands.lock().unwrap().last().map(String::as_str),
        Some("repeat true")
    );

    h.emit_loaded("A");
    h.emit([BackendEvent::Finished]);
    h.service.next();
    assert_eq!(
        h.loaded(),
        [
            "https://youtu.be/aaa",
            "https://youtu.be/aaa",
            "https://youtu.be/bbb"
        ]
    );
}

#[test]
fn next_moves_inside_a_playlist_before_leaving_it() {
    let h = make_harness();
    h.service
        .play_url_now("https://www.youtube.com/playlist?list=PL1")
        .unwrap();
    h.service.enqueue_url("https://youtu.be/bbb").unwrap();
    h.emit_loaded("Piste 1");
    {
        let mut pb = h.playback.lock().unwrap();
        pb.playlist_pos = Some(0);
        pb.playlist_count = 2;
    }

    h.service.next();
    assert_eq!(h.commands.lock().unwrap().last().unwrap(), "playlist-next");
    assert_eq!(h.loaded().len(), 1);

    h.playback.lock().unwrap().playlist_pos = Some(1);
    h.service.next();
    assert_eq!(h.loaded().last().unwrap(), "https://youtu.be/bbb");
}

#[test]
fn playlist_keeps_a_stable_name_while_its_tracks_change() {
    let h = make_harness();
    let url = "https://www.youtube.com/playlist?list=PL1";
    h.service.add_favorite_url(url).unwrap();
    h.service.play_url_now(url).unwrap();

    h.emit_loaded("Piste 1");
    h.emit_loaded("Piste 2");
    let snap = h.service.snapshot();
    assert_eq!(snap.items[0].title, "Playlist · Piste 1");
    assert_eq!(snap.favorites[0].title, "Playlist · Piste 1");
}

#[test]
fn ignores_stale_and_placeholder_titles() {
    let h = make_harness();
    let url = "https://www.youtube.com/watch?v=bbb";
    h.service.add_favorite_url(url).unwrap();
    h.service.play_url_now(url).unwrap();

    h.emit([BackendEvent::TitleChanged("Stale Track A".to_owned())]);
    h.emit_loaded("watch?v=bbb");
    assert_eq!(h.service.snapshot().favorites[0].title, "YouTube (bbb)");

    h.emit([BackendEvent::TitleChanged("Real Track B".to_owned())]);
    let snap = h.service.snapshot();
    assert_eq!(snap.items[0].title, "Real Track B");
    assert_eq!(snap.favorites[0].title, "Real Track B");
}

#[test]
fn restarts_backend_in_background_after_disconnect() {
    let h = make_harness();
    h.service.set_volume(30.0);
    h.emit([BackendEvent::Disconnected]);
    assert!(!h.service.snapshot().mpv_ready);
    h.playback.lock().unwrap().volume = 80.0;

    h.service.play_url_now("https://youtu.be/ccc").unwrap();
    h.wait_until_ready();
    assert_eq!(h.starts.load(Ordering::SeqCst), 2);
    assert_eq!(h.loaded(), ["https://youtu.be/ccc"]);
    assert_eq!(h.service.snapshot().playback.volume, 30.0);
}

#[test]
fn backend_load_failure_invalidates_backend_and_recovers_on_retry() {
    let h = make_harness();
    h.fail_next_load.store(true, Ordering::SeqCst);

    let err = h
        .service
        .play_url_now("https://youtu.be/fail1")
        .unwrap_err();
    assert!(err.contains("broken pipe"));
    assert!(!h.service.snapshot().mpv_ready);

    h.service.play_url_now("https://youtu.be/ok2").unwrap();
    h.wait_until_ready();
    assert_eq!(h.starts.load(Ordering::SeqCst), 2);
    assert_eq!(h.loaded(), ["https://youtu.be/ok2"]);
}

#[test]
fn restored_session_waits_for_play_and_media_play_resumes_it() {
    let h = make_harness_with(Session {
        volume: 25.0,
        repeat_one: false,
        current: Some(0),
        items: vec![SessionItem {
            url: "https://youtu.be/saved".to_owned(),
            title: "Saved".to_owned(),
            is_playlist: false,
        }],
    });
    let snap = h.service.snapshot();
    assert_eq!(snap.items[0].title, "Saved");
    assert_eq!(snap.playback.volume, 25.0);
    assert!(h.loaded().is_empty());

    h.service.play();
    h.service.stop();
    h.service.play();
    assert_eq!(h.loaded().len(), 2);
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

#[test]
fn toggle_pause_resumes_from_idle_and_toggles_when_playing() {
    let h = make_harness();
    h.service.play_url_now("https://youtu.be/abc").unwrap();
    h.service.stop();
    assert!(h.service.snapshot().playback.idle);

    h.service.toggle_pause();
    assert!(!h.service.snapshot().playback.idle);
    assert_eq!(
        h.loaded.lock().unwrap().as_slice(),
        &["https://youtu.be/abc", "https://youtu.be/abc"]
    );

    h.service.toggle_pause();
    assert!(h.service.snapshot().playback.paused);
    h.service.toggle_pause();
    assert!(!h.service.snapshot().playback.paused);
}

#[test]
fn toggle_favorite_current_uses_the_track_title_and_supports_play_and_enqueue() {
    let h = make_harness();
    h.service.play_url_now("https://youtu.be/lofi1").unwrap();
    h.emit_loaded("Lofi Beats Radio");

    h.service.toggle_favorite_current();
    let snap = h.service.snapshot();
    assert!(snap.current_is_favorite);
    assert_eq!(snap.favorites.len(), 1);
    assert_eq!(snap.favorites[0].title, "Lofi Beats Radio");

    h.service.clear_queue();
    assert!(h.service.snapshot().items.is_empty());

    h.service.play_favorite(0);
    assert_eq!(h.service.snapshot().items[0].title, "Lofi Beats Radio");

    h.service.enqueue_favorite(0);
    assert_eq!(h.service.snapshot().items.len(), 2);

    h.service.play_favorite(99);
    assert_eq!(h.service.snapshot().items.len(), 2);

    h.service.toggle_favorite_current();
    assert!(!h.service.snapshot().current_is_favorite);
    assert!(h.service.snapshot().favorites.is_empty());
}

#[test]
fn playback_error_surfaces_message_and_clear_error_resets_it() {
    let h = make_harness();
    h.emit([BackendEvent::Failed("network timeout".to_owned())]);

    let err = h.service.snapshot().last_error.unwrap();
    assert!(err.contains("network timeout"));

    h.service.clear_error();
    assert!(h.service.snapshot().last_error.is_none());
}
