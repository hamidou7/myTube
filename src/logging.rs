//! Journal minimal dans `mytube.log`, à côté des favoris.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};

use crate::storage;

const MAX_LOG_BYTES: u64 = 1_000_000;

struct FileLogger {
    file: Mutex<File>,
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn || metadata.target().starts_with("mytube")
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let Ok(mut file) = self.file.lock() {
            let _ = writeln!(
                file,
                "{secs} {} {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

/// Sans journal, l'application reste utilisable : un échec est ignoré.
pub fn init() {
    let Some(dir) = storage::data_dir() else {
        return;
    };
    let Ok(file) = open_log(&dir) else {
        return;
    };
    let logger = FileLogger {
        file: Mutex::new(file),
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(LevelFilter::Info);
        log::info!("démarrage de myTube {}", env!("CARGO_PKG_VERSION"));
    }
}

fn open_log(dir: &Path) -> std::io::Result<File> {
    fs::create_dir_all(dir)?;
    let path = dir.join("mytube.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        fs::rename(&path, dir.join("mytube.old.log"))?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}
