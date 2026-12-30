use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
}

impl FavoritesStore {
    pub fn load_default() -> Self {
        let path = default_favorites_path();
        match path {
            Some(p) => Self::load_from_path(p),
            None => Self::default(),
        }
    }

    pub fn load_from_path(path: PathBuf) -> Self {
        let items = read_favorites(&path).unwrap_or_default();
        Self {
            path: Some(path),
            items,
        }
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
        let added = if let Some(existing) = self.items.iter_mut().find(|item| item.url == url) {
            if !title.trim().is_empty() {
                existing.title = title;
            }
            existing.is_playlist = is_playlist;
            false
        } else {
            self.items.push(FavoriteStation {
                url,
                title,
                is_playlist,
            });
            true
        };
        self.persist()?;
        Ok(added)
    }

    pub fn remove_by_url(&mut self, url: &str) -> io::Result<bool> {
        let before = self.items.len();
        self.items.retain(|item| item.url != url);
        let removed = self.items.len() != before;
        if removed {
            self.persist()?;
        }
        Ok(removed)
    }

    pub fn remove_at(&mut self, index: usize) -> io::Result<Option<FavoriteStation>> {
        if index >= self.items.len() {
            return Ok(None);
        }
        let removed = self.items.remove(index);
        self.persist()?;
        Ok(Some(removed))
    }

    fn persist(&self) -> io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.items)
            .map_err(|e| io::Error::other(e.to_string()))?;
        let tmp_path = path.with_extension("json.tmp");
        fs::write(&tmp_path, json)?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}

fn read_favorites(path: &Path) -> io::Result<Vec<FavoriteStation>> {
    let raw = fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn default_favorites_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("myTube")
                .join("favorites.json"),
        )
    }

    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(appdata).join("myTube").join("favorites.json"))
    }

    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return Some(PathBuf::from(xdg).join("mytube").join("favorites.json"));
        }
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join(".config")
                .join("mytube")
                .join("favorites.json"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_file(name: &str) -> PathBuf {
        let pid = std::process::id();
        std::env::temp_dir()
            .join(format!("mytube-fav-test-{pid}-{name}"))
            .join("favorites.json")
    }

    #[test]
    fn saves_deduplicates_reloads_and_removes_favorites() {
        let path = unique_temp_file("roundtrip");
        let _ = fs::remove_dir_all(path.parent().unwrap());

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
    fn falls_back_gracefully_on_corrupted_json() {
        let path = unique_temp_file("corrupt");
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent).unwrap();
        fs::write(&path, "{not valid json").unwrap();

        let store = FavoritesStore::load_from_path(path.clone());
        assert!(store.items().is_empty());

        let _ = fs::remove_dir_all(parent);
    }
}
