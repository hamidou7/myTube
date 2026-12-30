use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::storage::{self, JsonFile};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteStation {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub is_playlist: bool,
}

#[derive(Debug, Default, Clone)]
pub struct FavoritesStore {
    path: Option<PathBuf>,
    items: Vec<FavoriteStation>,
    load_warning: Option<String>,
}

impl FavoritesStore {
    pub fn load_default() -> Self {
        match storage::data_dir() {
            Some(dir) => Self::load_from_path(dir.join("favorites.json")),
            None => Self::default(),
        }
    }

    pub fn load_from_path(path: PathBuf) -> Self {
        match storage::read_json(&path) {
            JsonFile::Missing => Self {
                path: Some(path),
                ..Self::default()
            },
            JsonFile::Loaded(items) => Self {
                path: Some(path),
                items,
                load_warning: None,
            },
            JsonFile::Quarantined(backup) => Self {
                path: Some(path),
                items: Vec::new(),
                load_warning: Some(format!(
                    "Tes favoris étaient illisibles. Le fichier d'origine est conservé : {}",
                    backup.display()
                )),
            },
            JsonFile::Unusable(err) => Self {
                path: None,
                items: Vec::new(),
                load_warning: Some(format!(
                    "Favoris inaccessibles ({err}). Les changements ne seront pas sauvegardés."
                )),
            },
        }
    }

    pub fn take_load_warning(&mut self) -> Option<String> {
        self.load_warning.take()
    }

    pub fn title_of(&self, url: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|item| item.url == url)
            .map(|item| item.title.as_str())
    }

    pub fn items(&self) -> &[FavoriteStation] {
        &self.items
    }

    pub fn contains_url(&self, url: &str) -> bool {
        self.items.iter().any(|item| item.url == url)
    }

    pub fn upsert(
        &mut self,
        url: impl Into<String>,
        title: impl Into<String>,
        is_playlist: bool,
    ) -> io::Result<bool> {
        let url = url.into();
        let title = title.into();
        let mut items = self.items.clone();
        let added = if let Some(existing) = items.iter_mut().find(|item| item.url == url) {
            if !title.trim().is_empty() {
                existing.title = title;
            }
            existing.is_playlist = is_playlist;
            false
        } else {
            items.push(FavoriteStation {
                url,
                title,
                is_playlist,
            });
            true
        };
        self.commit(items)?;
        Ok(added)
    }

    pub fn remove_by_url(&mut self, url: &str) -> io::Result<bool> {
        let mut items = self.items.clone();
        items.retain(|item| item.url != url);
        let removed = items.len() != self.items.len();
        self.commit(items)?;
        Ok(removed)
    }

    pub fn remove_at(&mut self, index: usize) -> io::Result<Option<FavoriteStation>> {
        if index >= self.items.len() {
            return Ok(None);
        }
        let mut items = self.items.clone();
        let removed = items.remove(index);
        self.commit(items)?;
        Ok(Some(removed))
    }

    /// Écrit d'abord, applique ensuite : la mémoire ne diverge jamais du disque.
    fn commit(&mut self, items: Vec<FavoriteStation>) -> io::Result<()> {
        if items == self.items {
            return Ok(());
        }
        if let Some(path) = &self.path {
            storage::write_json(path, &items)?;
        }
        self.items = items;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn saves_deduplicates_reloads_and_removes_favorites() {
        let path = storage::test_dir("favorites").join("favorites.json");

        let mut store = FavoritesStore::load_from_path(path.clone());
        assert!(store.items().is_empty());

        let added = store
            .upsert("https://youtu.be/jfKfPfyJRdk", "Lofi Girl", false)
            .unwrap();
        assert!(added);
        assert!(store.contains_url("https://youtu.be/jfKfPfyJRdk"));

        let added_again = store
            .upsert("https://youtu.be/jfKfPfyJRdk", "Lofi Girl Live", false)
            .unwrap();
        assert!(!added_again);
        assert_eq!(store.items().len(), 1);
        assert_eq!(store.items()[0].title, "Lofi Girl Live");

        let reloaded = FavoritesStore::load_from_path(path.clone());
        assert_eq!(reloaded.items().len(), 1);
        assert_eq!(reloaded.items()[0].title, "Lofi Girl Live");

        assert!(store.remove_by_url("https://youtu.be/jfKfPfyJRdk").unwrap());
        assert!(!store.contains_url("https://youtu.be/jfKfPfyJRdk"));

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupted_file_is_kept_aside_and_never_overwritten() {
        let dir = storage::test_dir("corrupt");
        let path = dir.join("favorites.json");
        fs::write(&path, "{not valid json").unwrap();

        let mut store = FavoritesStore::load_from_path(path);
        assert!(store.items().is_empty());
        assert!(store.take_load_warning().is_some());
        store.upsert("https://youtu.be/new", "New", false).unwrap();

        let backup = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|p| p.to_string_lossy().contains("corrupt-"))
            .expect("the corrupted file should be kept");
        assert_eq!(fs::read_to_string(backup).unwrap(), "{not valid json");

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn failed_write_leaves_favorites_unchanged() {
        let dir = storage::test_dir("unwritable");
        let blocker = dir.join("blocker");
        let mut store = FavoritesStore::load_from_path(dir.join("favorites.json"));
        fs::write(&blocker, "").unwrap();
        store.path = Some(blocker.join("favorites.json"));

        assert!(store.upsert("https://youtu.be/x", "X", false).is_err());
        assert!(store.items().is_empty());

        let _ = fs::remove_dir_all(dir);
    }
}
