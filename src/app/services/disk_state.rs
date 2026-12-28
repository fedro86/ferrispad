//! What a tab knows of its file on disk (T0236): the state it was read in or
//! written in last. A save asks [`DiskState::changed`] before it writes.

use std::io;
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::file_size::read_whole;

/// A file up to this size is compared by its bytes, whatever its time stamp
/// says: a `touch` is no change, and a write that keeps the size within one
/// tick of a coarse clock is one. A larger file is compared by its size and
/// time only, so that a save never reads it.
pub const COMPARE_LIMIT: u64 = 4 * 1024 * 1024;

/// A file as a tab read it or wrote it last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiskState {
    /// There was no file: any file there now is somebody else's.
    #[default]
    NoFile,
    File {
        size: u64,
        #[serde(with = "epoch_nanos")]
        mtime: Option<SystemTime>,
        /// The SHA-256 of the bytes, up to [`COMPARE_LIMIT`].
        sha256: Option<[u8; 32]>,
    },
}

impl DiskState {
    /// The size and time of the file now, its bytes not looked at. Taken
    /// before a read: a write during the read is then a change.
    pub fn stat(path: &Path) -> Self {
        match std::fs::metadata(path) {
            Ok(meta) => Self::File {
                size: meta.len(),
                mtime: meta.modified().ok(),
                sha256: None,
            },
            Err(_) => Self::NoFile,
        }
    }

    /// This state, of a file that held `bytes`.
    pub fn holding(self, bytes: &[u8]) -> Self {
        let size = bytes.len() as u64;
        Self::File {
            size,
            mtime: self.mtime(),
            sha256: (size <= COMPARE_LIMIT).then(|| Sha256::digest(bytes).into()),
        }
    }

    /// The file now, its bytes read up to [`COMPARE_LIMIT`].
    pub fn now(path: &Path) -> Self {
        let state = Self::stat(path);
        match read_whole(path, COMPARE_LIMIT) {
            Ok(bytes) => state.holding(&bytes),
            Err(_) => state,
        }
    }

    /// The file's modification time; `None` without a file.
    pub fn mtime(&self) -> Option<SystemTime> {
        match self {
            Self::NoFile => None,
            Self::File { mtime, .. } => *mtime,
        }
    }

    /// Whether the file at `path` is another than this one: the one answer
    /// every save uses. A file that is gone is no change, there is nothing
    /// to replace. `Err`: the file cannot be looked at.
    pub fn changed(&self, path: &Path) -> io::Result<bool> {
        let meta = match std::fs::metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            meta => meta?,
        };
        let Self::File {
            size,
            mtime,
            sha256,
        } = self
        else {
            return Ok(true);
        };
        if meta.len() != *size {
            return Ok(true);
        }
        if let Some(sha256) = sha256
            && let Ok(bytes) = read_whole(path, COMPARE_LIMIT)
        {
            return Ok(<[u8; 32]>::from(Sha256::digest(&bytes)) != *sha256);
        }
        Ok(meta.modified().ok() != *mtime)
    }
}

/// A time as nanoseconds from 1970, for the session file: serde refuses a
/// time before 1970, and one such file would stop the whole session's save.
/// A time past the years 1677-2262 is cut to them.
mod epoch_nanos {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    pub fn serialize<S: Serializer>(
        time: &Option<SystemTime>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let nanos = |d: Duration| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX);
        time.map(|t| match t.duration_since(UNIX_EPOCH) {
            Ok(after) => nanos(after),
            Err(before) => -nanos(before.duration()),
        })
        .serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<SystemTime>, D::Error> {
        let nanos = Option::<i64>::deserialize(deserializer)?;
        Ok(nanos.and_then(|n| {
            let d = Duration::from_nanos(n.unsigned_abs());
            if n < 0 {
                UNIX_EPOCH.checked_sub(d)
            } else {
                UNIX_EPOCH.checked_add(d)
            }
        }))
    }
}

/// A [`DiskState`] in the session file, which is not trusted: a value that
/// is not one reads as missing, never as an error that would drop the whole
/// session.
pub fn lenient<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<DiskState>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn set_mtime(path: &Path, time: SystemTime) {
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .and_then(|f| f.set_modified(time))
            .unwrap();
    }

    /// Small: the bytes decide, whatever the time says. Large: the size and
    /// the time do.
    #[test]
    fn a_change_is_told_by_the_bytes_of_a_small_file_and_the_time_of_a_large_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        let time = |secs| UNIX_EPOCH + Duration::from_secs(secs);
        let limit = COMPARE_LIMIT as usize;
        for (len, small) in [(3, true), (limit, true), (limit + 1, false)] {
            let mut bytes = vec![b'a'; len];
            let write = |bytes: &[u8], secs| {
                std::fs::write(&path, bytes).unwrap();
                set_mtime(&path, time(secs));
            };
            write(&bytes, 1_000);
            let known = DiskState::stat(&path).holding(&bytes);
            assert_eq!(DiskState::now(&path), known, "{len}");
            assert!(!known.changed(&path).unwrap(), "{len}: untouched");
            set_mtime(&path, time(2_000));
            assert_eq!(known.changed(&path).unwrap(), !small, "{len}: touched");
            bytes[0] = b'b';
            write(&bytes, 1_000);
            assert_eq!(known.changed(&path).unwrap(), small, "{len}: same tick");
            bytes.push(b'c');
            write(&bytes, 1_000);
            assert!(known.changed(&path).unwrap(), "{len}: another size");
        }
    }

    #[test]
    fn a_file_that_is_gone_is_no_change_and_a_new_one_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        assert!(!DiskState::NoFile.changed(&path).unwrap());
        std::fs::write(&path, "x").unwrap();
        assert!(DiskState::NoFile.changed(&path).unwrap());
        let known = DiskState::now(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(!known.changed(&path).unwrap());
    }

    /// Through the session file and back, a time before 1970 included; a
    /// value that is not a state reads as none.
    #[test]
    fn a_state_survives_the_session_file() {
        #[derive(Serialize, Deserialize)]
        struct Entry {
            #[serde(deserialize_with = "lenient")]
            disk: Option<DiskState>,
        }
        let read = |json: &str| serde_json::from_str::<Entry>(json).unwrap().disk;
        let file = |mtime| DiskState::File {
            size: 1,
            mtime,
            sha256: Some([7; 32]),
        };
        for state in [
            DiskState::NoFile,
            file(None),
            file(Some(UNIX_EPOCH + Duration::from_nanos(1_500))),
            file(UNIX_EPOCH.checked_sub(Duration::from_secs(3))),
        ] {
            let entry = Entry {
                disk: Some(state.clone()),
            };
            let json = serde_json::to_string(&entry).unwrap();
            assert_eq!(read(&json), Some(state), "{json}");
        }
        for other in ["null", "3", "\"x\"", "{\"File\":{\"size\":-1}}"] {
            assert_eq!(read(&format!("{{\"disk\":{other}}}")), None, "{other}");
        }
    }
}
