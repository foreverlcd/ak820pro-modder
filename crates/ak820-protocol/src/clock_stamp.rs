//! When the keyboard clock was last set, shared between the `ak820` CLI
//! (run by `ak820-clock-sync.service` on plug-in) and the tray, so the tray
//! doesn't repeat a sync the service has just done. A Unix timestamp in a
//! small file in the per-user runtime directory (tmpfs, cleared on logout).

use std::path::{Path, PathBuf};

pub fn default_path() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir)
        .join("ak820-clock-sync.stamp")
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Best effort: a failed write only means a possibly redundant sync later.
pub fn record_at(path: &Path, unix: i64) {
    if let Err(e) = std::fs::write(path, unix.to_string()) {
        tracing::debug!(?e, "could not record clock sync time");
    }
}

pub fn read_at(path: &Path) -> Option<i64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

pub fn record() {
    record_at(&default_path(), now_unix());
}

pub fn last() -> Option<i64> {
    read_at(&default_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_ignores_garbage() {
        let dir = std::env::temp_dir().join(format!("ak820-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("stamp");
        assert_eq!(read_at(&path), None);
        record_at(&path, 1_780_000_000);
        assert_eq!(read_at(&path), Some(1_780_000_000));
        std::fs::write(&path, "nope").unwrap();
        assert_eq!(read_at(&path), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
