//! Volume, répétition et file d'attente conservés d'un lancement à l'autre.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::playback::DEFAULT_VOLUME;
use crate::storage::{self, JsonFile};
use crate::url::parse_youtube_url;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionItem {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub is_playlist: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub volume: f64,
    pub repeat_one: bool,
    pub current: Option<usize>,
    pub items: Vec<SessionItem>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            volume: DEFAULT_VOLUME,
            repeat_one: false,
            current: None,
            items: Vec::new(),
        }
    }
}

impl Session {
    fn sanitized(mut self) -> Self {
        self.volume = self.volume.clamp(0.0, 100.0);
        if self
            .items
            .iter()
            .any(|i| parse_youtube_url(&i.url).is_err())
        {
            self.items.retain(|i| parse_youtube_url(&i.url).is_ok());
            self.current = None;
        }
        self.current = self.current.filter(|&idx| idx < self.items.len());
        self
    }
}

#[derive(Debug, Default, Clone)]
pub struct SessionStore {
    path: Option<PathBuf>,
}

impl SessionStore {
    pub fn load_default() -> (Self, Session) {
        match storage::data_dir() {
            Some(dir) => Self::load_from_path(dir.join("session.json")),
            None => (Self::default(), Session::default()),
        }
    }

    pub fn load_from_path(path: PathBuf) -> (Self, Session) {
        let session = match storage::read_json::<Session>(&path) {
            JsonFile::Loaded(session) => session.sanitized(),
            JsonFile::Missing | JsonFile::Quarantined(_) => Session::default(),
            JsonFile::Unusable(err) => {
                log::error!("session inaccessible : {err}");
                return (Self::default(), Session::default());
            }
        };
        (Self { path: Some(path) }, session)
    }

    pub fn save(&self, session: &Session) -> io::Result<()> {
        match &self.path {
            Some(path) => storage::write_json(path, session),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(url: &str) -> SessionItem {
        SessionItem {
            url: url.to_owned(),
            title: "Titre".to_owned(),
            is_playlist: false,
        }
    }

    #[test]
    fn restores_what_was_saved() {
        let path = storage::test_dir("session").join("session.json");
        let (store, initial) = SessionStore::load_from_path(path.clone());
        assert_eq!(initial, Session::default());

        let session = Session {
            volume: 35.0,
            repeat_one: true,
            current: Some(0),
            items: vec![item("https://youtu.be/abc")],
        };
        store.save(&session).unwrap();
        assert_eq!(SessionStore::load_from_path(path).1, session);
    }

    #[test]
    fn drops_entries_that_are_not_youtube_links() {
        let session = Session {
            volume: 900.0,
            current: Some(1),
            items: vec![item("file:///etc/passwd"), item("https://youtu.be/abc")],
            ..Default::default()
        }
        .sanitized();
        assert_eq!(session.items, [item("https://youtu.be/abc")]);
        assert_eq!(session.current, None);
        assert_eq!(session.volume, 100.0);
    }
}
