//! Emplacement des données locales et lecture / écriture JSON sans perte.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;

pub enum JsonFile<T> {
    Missing,
    Loaded(T),
    /// Contenu invalide, mis de côté dans le fichier indiqué.
    Quarantined(PathBuf),
    /// Le fichier existe mais n'a pu être ni lu ni déplacé : ne pas l'écraser.
    Unusable(io::Error),
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> JsonFile<T> {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return JsonFile::Missing,
        Err(err) => return JsonFile::Unusable(err),
    };
    match serde_json::from_slice(&raw) {
        Ok(value) => JsonFile::Loaded(value),
        Err(err) => {
            log::error!("{} est illisible : {err}", path.display());
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis());
            let backup = path.with_extension(format!("corrupt-{stamp}.json"));
            match fs::rename(path, &backup) {
                Ok(()) => JsonFile::Quarantined(backup),
                Err(err) => JsonFile::Unusable(err),
            }
        }
    }
}

/// Écrit via un fichier temporaire pour ne jamais laisser de JSON tronqué.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(value).map_err(io::Error::other)?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json)?;
    fs::rename(&tmp_path, path)
}

pub fn data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(home.join("Library/Application Support/myTube"))
    }
    #[cfg(target_os = "windows")]
    {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("myTube"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
        Some(config.join("mytube"))
    }
}

#[cfg(test)]
pub(crate) fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mytube-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}
