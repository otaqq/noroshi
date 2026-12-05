//! The state file: progress per mailbox, so a restart neither drops nor repeats mail.
//!
//! One small JSON file per mailbox in the state directory, e.g.
//! `alerts.json` = `{"uid_validity":1700000000,"last_uid":42}`. Files are
//! replaced atomically (write a temporary file, fsync, rename), so a crash
//! leaves either the old or the new content, never a torn file.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::watch::{MailboxState, StateStore};

/// A [`StateStore`] backed by files in one directory.
#[derive(Debug, Clone)]
pub struct FileStateStore {
    dir: PathBuf,
}

impl FileStateStore {
    /// Creates the directory if needed and checks that it is writable, so a
    /// wrong path or permission fails at startup rather than after the first mail.
    pub fn open(dir: &Path) -> io::Result<FileStateStore> {
        fs::create_dir_all(dir)?;
        let probe = dir.join(".write-test");
        fs::write(&probe, b"")?;
        fs::remove_file(&probe)?;
        Ok(FileStateStore {
            dir: dir.to_path_buf(),
        })
    }

    /// The file for `mailbox`. Names are percent-encoded except for
    /// `A-Z a-z 0-9 - _`, so any configured name is a safe file name.
    pub fn path(&self, mailbox: &str) -> PathBuf {
        let mut name = String::new();
        for b in mailbox.bytes() {
            if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                name.push(b as char);
            } else {
                name.push_str(&format!("%{b:02X}"));
            }
        }
        self.dir.join(format!("{name}.json"))
    }
}

impl StateStore for FileStateStore {
    /// A missing file means no progress yet. An unreadable or corrupt file is
    /// logged and treated the same way: the watcher then starts from new mail,
    /// which may skip mail that arrived while it was down but never floods the chat.
    fn load(&self, mailbox: &str) -> Option<MailboxState> {
        let path = self.path(mailbox);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
            Err(e) => {
                tracing::error!(path = %path.display(), error = %e, "cannot read the state file");
                return None;
            }
        };
        match serde_json::from_str(&text) {
            Ok(state) => Some(state),
            Err(e) => {
                tracing::error!(path = %path.display(), error = %e, "ignoring a corrupt state file");
                None
            }
        }
    }

    fn save(&self, mailbox: &str, state: MailboxState) -> io::Result<()> {
        let path = self.path(mailbox);
        let tmp = path.with_extension("json.tmp");
        {
            let mut f = fs::File::create(&tmp)?;
            serde_json::to_writer(&mut f, &state)?;
            f.write_all(b"\n")?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &path)?;
        // Make the rename itself durable; not possible on every platform, so best effort.
        if let Ok(dir) = fs::File::open(&self.dir) {
            let _ = dir.sync_all();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("noroshi-state-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn saves_and_loads_per_mailbox() {
        let dir = temp_dir("roundtrip");
        let store = FileStateStore::open(&dir.join("nested")).unwrap();
        assert_eq!(store.load("alerts"), None);

        let a = MailboxState {
            uid_validity: 7,
            last_uid: 42,
        };
        let b = MailboxState {
            uid_validity: 9,
            last_uid: 1,
        };
        store.save("alerts", a).unwrap();
        store.save("other", b).unwrap();
        store
            .save("alerts", MailboxState { last_uid: 43, ..a })
            .unwrap();

        // A new store on the same directory sees the saved progress (a restart).
        let again = FileStateStore::open(&dir.join("nested")).unwrap();
        assert_eq!(
            again.load("alerts"),
            Some(MailboxState {
                uid_validity: 7,
                last_uid: 43
            })
        );
        assert_eq!(again.load("other"), Some(b));
        assert_eq!(
            fs::read_to_string(again.path("alerts")).unwrap(),
            "{\"uid_validity\":7,\"last_uid\":43}\n"
        );
        assert!(!again.path("alerts").with_extension("json.tmp").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn names_become_safe_file_names() {
        let store = FileStateStore {
            dir: PathBuf::from("/s"),
        };
        assert_eq!(
            store.path("alerts-1_a"),
            PathBuf::from("/s/alerts-1_a.json")
        );
        assert_eq!(
            store.path("../x y"),
            PathBuf::from("/s/%2E%2E%2Fx%20y.json")
        );
        assert_eq!(
            store.path("受信"),
            PathBuf::from("/s/%E5%8F%97%E4%BF%A1.json")
        );
    }

    #[test]
    fn corrupt_file_is_treated_as_no_progress() {
        let dir = temp_dir("corrupt");
        let store = FileStateStore::open(&dir).unwrap();
        fs::write(store.path("alerts"), "{not json").unwrap();
        assert_eq!(store.load("alerts"), None);
        store
            .save(
                "alerts",
                MailboxState {
                    uid_validity: 1,
                    last_uid: 2,
                },
            )
            .unwrap();
        assert_eq!(store.load("alerts").unwrap().last_uid, 2);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn open_fails_when_the_directory_cannot_be_created() {
        let dir = temp_dir("blocked");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a-file");
        fs::write(&file, "").unwrap();
        assert!(FileStateStore::open(&file.join("sub")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
