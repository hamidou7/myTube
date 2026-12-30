//! Cycle de vie du moteur audio : démarrage, redémarrage en arrière-plan, arrêt.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use crate::playback::{
    AudioBackend, BackendError, BackendEvent, DEFAULT_VOLUME, PlaybackState, PlaybackStatus,
    RepaintCallback,
};

pub type BackendFactory = Arc<
    dyn Fn(Option<RepaintCallback>) -> Result<Box<dyn AudioBackend>, BackendError> + Send + Sync,
>;

pub type ErrorCallback = Arc<dyn Fn(BackendError) + Send + Sync>;

struct Slot {
    backend: Option<Box<dyn AudioBackend>>,
    /// Un redémarrage est en cours dans un autre thread.
    starting: bool,
    /// Lien à lire dès que le moteur est prêt.
    pending: Option<String>,
    closed: bool,
    volume: f64,
    repeat: bool,
}

impl Slot {
    /// Un moteur neuf ignore les réglages de l'utilisateur : on les réapplique.
    fn install(&mut self, backend: Box<dyn AudioBackend>) -> Result<(), BackendError> {
        backend.set_volume(self.volume)?;
        backend.set_repeat(self.repeat)?;
        if let Some(url) = self.pending.take() {
            backend.load(&url)?;
            backend.set_pause(false)?;
        }
        self.backend = Some(backend);
        Ok(())
    }
}

pub struct Engine {
    slot: Mutex<Slot>,
    factory: BackendFactory,
    on_change: RepaintCallback,
    on_start_failed: ErrorCallback,
}

impl Engine {
    pub fn new(
        factory: BackendFactory,
        on_change: RepaintCallback,
        on_start_failed: ErrorCallback,
    ) -> Self {
        Self {
            slot: Mutex::new(Slot {
                backend: None,
                starting: false,
                pending: None,
                closed: false,
                volume: DEFAULT_VOLUME,
                repeat: false,
            }),
            factory,
            on_change,
            on_start_failed,
        }
    }

    fn slot(&self) -> MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn start(&self) -> Result<(), BackendError> {
        let backend = (self.factory)(Some(Arc::clone(&self.on_change)))?;
        self.slot().install(backend)
    }

    pub fn is_ready(&self) -> bool {
        self.slot().backend.is_some()
    }

    pub fn snapshot(&self) -> PlaybackState {
        let slot = self.slot();
        match &slot.backend {
            Some(backend) => backend.snapshot(),
            None => PlaybackState {
                volume: slot.volume,
                status: if slot.pending.is_some() {
                    PlaybackStatus::Loading
                } else {
                    PlaybackStatus::Idle
                },
                ..Default::default()
            },
        }
    }

    pub fn drain_events(&self) -> Vec<BackendEvent> {
        self.slot()
            .backend
            .as_ref()
            .map(|b| b.drain_events())
            .unwrap_or_default()
    }

    /// Exécute `op` si le moteur tourne ; sans moteur, il n'y a rien à piloter.
    pub fn with(
        &self,
        op: impl FnOnce(&dyn AudioBackend) -> Result<(), BackendError>,
    ) -> Result<(), BackendError> {
        self.slot()
            .backend
            .as_ref()
            .map_or(Ok(()), |b| op(b.as_ref()))
    }

    /// Lit `url`. Si le moteur est arrêté, il redémarre en arrière-plan pour ne
    /// pas figer l'interface ; seul le dernier lien demandé sera lu.
    pub fn load(self: &Arc<Self>, url: &str) -> Result<(), BackendError> {
        let mut slot = self.slot();
        if let Some(backend) = &slot.backend {
            let result = backend.load(url).and_then(|()| backend.set_pause(false));
            if result.is_err() {
                let broken = slot.backend.take();
                drop(slot);
                drop(broken);
            }
            return result;
        }

        slot.pending = Some(url.to_owned());
        if slot.starting || slot.closed {
            return Ok(());
        }
        slot.starting = true;
        drop(slot);

        let engine = Arc::clone(self);
        thread::spawn(move || engine.restart());
        Ok(())
    }

    fn restart(&self) {
        log::info!("redémarrage du moteur audio");
        let started = (self.factory)(Some(Arc::clone(&self.on_change)));

        let mut slot = self.slot();
        slot.starting = false;
        let result = match started {
            Ok(_) if slot.closed => return,
            Ok(backend) => slot.install(backend),
            Err(err) => Err(err),
        };
        slot.pending = None;
        drop(slot);

        if let Err(err) = result {
            (self.on_start_failed)(err);
        }
        (self.on_change)();
    }

    pub fn stop(&self) -> Result<(), BackendError> {
        self.slot().pending = None;
        self.with(|b| b.stop())
    }

    pub fn volume(&self) -> f64 {
        self.slot().volume
    }

    pub fn set_volume(&self, volume: f64) -> Result<(), BackendError> {
        self.slot().volume = volume.clamp(0.0, 100.0);
        self.with(|b| b.set_volume(volume))
    }

    pub fn set_repeat(&self, repeat: bool) -> Result<(), BackendError> {
        self.slot().repeat = repeat;
        self.with(|b| b.set_repeat(repeat))
    }

    /// Oublie un moteur mort ; le prochain `load` en relancera un.
    pub fn discard(&self) {
        let dead = self.slot().backend.take();
        drop(dead);
    }

    pub fn shutdown(&self) {
        let backend = {
            let mut slot = self.slot();
            slot.closed = true;
            slot.pending = None;
            slot.backend.take()
        };
        if let Some(backend) = backend {
            backend.shutdown();
        }
    }
}
