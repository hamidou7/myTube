use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use mytube::favorites::FavoritesStore;
use mytube::mpv::protocol::{MpvEvent, PlaybackState};
use mytube::mpv::{AudioBackend, MpvError, RepaintCallback};
use mytube::player::{BackendFactory, PlayerService};

struct FakeAudioBackend {
    loaded: Arc<Mutex<Vec<String>>>,
    events: Arc<Mutex<Vec<MpvEvent>>>,
    playback: Arc<Mutex<PlaybackState>>,
    fail_next_load: Arc<AtomicBool>,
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
        if self.fail_next_load.swap(false, Ordering::SeqCst) {
            return Err(MpvError::WriteFailed("broken pipe".to_owned()));
        }
        self.loaded.lock().unwrap().push(url.to_owned());
        let mut pb = self.playback.lock().unwrap();
        pb.idle = false;
        pb.paused = false;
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
    playback: Arc<Mutex<PlaybackState>>,
    starts: Arc<AtomicUsize>,
    fail_next_load: Arc<AtomicBool>,
}

fn make_harness() -> Harness {
    let loaded = Arc::new(Mutex::new(Vec::new()));
    let events = Arc::new(Mutex::new(Vec::new()));
    let playback = Arc::new(Mutex::new(PlaybackState::default()));
    let starts = Arc::new(AtomicUsize::new(0));
    let fail_next_load = Arc::new(AtomicBool::new(false));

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
        }))
    });

    let repaint: RepaintCallback = Arc::new(|| {});
    let service =
        PlayerService::with_dependencies(factory, FavoritesStore::default(), true, repaint);

    Harness {
        service,
        loaded,
        events,
        playback,
        starts,
        fail_next_load,
    }
}

#[test]
fn auto_advances_on_track_finished() {
    let h = make_harness();
    h.service.enqueue_url("https://youtu.be/aaa").unwrap();
    h.service.enqueue_url("https://youtu.be/bbb").unwrap();
    assert_eq!(
        h.loaded.lock().unwrap().as_slice(),
        &["https://youtu.be/aaa"]
    );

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
    assert_eq!(h.starts.load(Ordering::SeqCst), 2);
    assert!(h.service.snapshot().mpv_ready);
    assert_eq!(
        h.loaded.lock().unwrap().as_slice(),
        &["https://youtu.be/ok2"]
    );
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
fn toggle_favorite_current_prefers_live_title_and_supports_play_and_enqueue() {
    let h = make_harness();
    h.service.play_url_now("https://youtu.be/lofi1").unwrap();
    h.playback.lock().unwrap().title = "Lofi Beats Radio".to_owned();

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
    h.events
        .lock()
        .unwrap()
        .push(MpvEvent::PlaybackError("network timeout".to_owned()));
    h.service.process_backend_events();

    let err = h.service.snapshot().last_error.unwrap();
    assert!(err.contains("network timeout"));

    h.service.clear_error();
    assert!(h.service.snapshot().last_error.is_none());
}
