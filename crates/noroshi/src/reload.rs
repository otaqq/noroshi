//! Noticing that the configuration file, or a secret file it names, has changed.
//!
//! The content is compared every [`CHECK_INTERVAL`] instead of waiting for
//! file system events: inotify does not see changes made on the other side of
//! a network file system, and a bind mount or a Kubernetes ConfigMap replaces
//! the file in ways that are easy to miss.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::config::Snapshot;

/// How often the files are compared. A change is applied after one to two of these.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(2);

/// The configuration file and what it held when it was last loaded.
pub struct ConfigFile {
    path: PathBuf,
    loaded: Snapshot,
    /// What the last check saw, when that differs from `loaded`.
    changed: Option<Snapshot>,
}

impl ConfigFile {
    /// Create it before loading the file, so that a change in between is noticed.
    pub fn new(path: &Path) -> ConfigFile {
        ConfigFile {
            path: path.to_path_buf(),
            loaded: Snapshot::take(path),
            changed: None,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Call right before loading the file: later checks compare with its
    /// content now, whether or not it turns out to be valid.
    pub fn loading(&mut self) {
        self.loaded = Snapshot::take(&self.path);
        self.changed = None;
    }

    /// True when the content differs from what was loaded and is the same as
    /// at the previous check, so a file still being written is left alone.
    pub fn check(&mut self) -> bool {
        let now = Snapshot::take(&self.path);
        if now == self.loaded {
            self.changed = None;
            return false;
        }
        let settled = self.changed.as_ref() == Some(&now);
        self.changed = Some(now);
        settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("noroshi-reload-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_change_counts_once_it_has_settled() {
        let dir = dir("settle");
        let path = dir.join("config.toml");
        fs::write(&path, "[web]\n").unwrap();
        let mut file = ConfigFile::new(&path);
        assert!(!file.check());
        assert!(!file.check());

        // Still being written: different at every check
        fs::write(&path, "[web]\nlis").unwrap();
        assert!(!file.check());
        fs::write(&path, "[web]\nhistory = 5\n").unwrap();
        assert!(!file.check());
        assert!(file.check());
        file.loading();
        assert!(!file.check());

        // Changed and put back
        fs::write(&path, "x").unwrap();
        assert!(!file.check());
        fs::write(&path, "[web]\nhistory = 5\n").unwrap();
        assert!(!file.check());

        // Replaced by an editor: missing for a moment
        fs::remove_file(&path).unwrap();
        assert!(!file.check());
        fs::write(&path, "[web]\n").unwrap();
        assert!(!file.check());
        assert!(file.check());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_invalid_file_is_reported_once() {
        let dir = dir("invalid");
        let path = dir.join("config.toml");
        fs::write(&path, "[web]\n").unwrap();
        let mut file = ConfigFile::new(&path);
        fs::write(&path, "[[web").unwrap();
        assert!(!file.check());
        assert!(file.check());
        file.loading();
        assert!(!file.check());
        assert!(!file.check());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn secret_files_count_too() {
        let dir = dir("secrets");
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "[[notifier]]\nname = \"s\"\ntype = \"slack\"\nurl_file = \"url\"\n",
        )
        .unwrap();
        // The file it names does not exist yet
        let mut file = ConfigFile::new(&path);
        assert!(!file.check());
        fs::write(dir.join("url"), "https://hooks.slack.example/a").unwrap();
        assert!(!file.check());
        assert!(file.check());
        file.loading();
        fs::write(dir.join("url"), "https://hooks.slack.example/b").unwrap();
        assert!(!file.check());
        assert!(file.check());
        fs::remove_dir_all(&dir).unwrap();
    }
}
