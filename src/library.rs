//! Remembers finished downloads so they're still there (with waveforms) next time.

use crate::music::Music;
use crate::util;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub title: String,
    pub artist: String,
    pub path: PathBuf,
    pub origin: String,
    pub format_desc: String,
    pub source_desc: Option<String>,
    pub matched: Option<String>,
    pub added: u64,
    /// None until the track has been analyzed (and in lists saved by older versions).
    #[serde(default)]
    pub music: Option<Music>,
}

const MAX_ENTRIES: usize = 300;

fn path() -> PathBuf {
    util::app_home().join("library.json")
}

/// Newest first; entries whose file has gone are dropped.
pub fn load() -> Vec<Entry> {
    let mut v: Vec<Entry> = fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    v.retain(|e| e.path.is_file());
    v
}

pub fn save(entries: &[Entry]) {
    let list: Vec<&Entry> = entries.iter().take(MAX_ENTRIES).collect();
    if let Ok(s) = serde_json::to_string_pretty(&list) {
        let tmp = path().with_extension("json.tmp");
        if fs::write(&tmp, s).is_ok() {
            let _ = fs::rename(&tmp, path());
        }
    }
}
