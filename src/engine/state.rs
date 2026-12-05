//! Durable replay state: the opaque cursor plus the FIFO dedupe window.
//! Ported from the Go build's state.go. The file format is identical
//! (version 2: `{version, cursor, seen: {<sha256hex>: {}}, order: [...]}`);
//! no payload, token or business identifier is ever stored.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Deserialize;

use super::{failure, valid_cursor, Error};

/// dedupLimit keeps steady memory and state writes bounded. Messages
/// replayed outside this 4096-message window may notify again; the
/// opaque durable cursor normally prevents such replay.
pub const DEDUP_LIMIT: usize = 4096;
pub const MAX_STATE_BYTES: usize = 2 << 20;

#[derive(Clone, Default)]
pub struct DurableState {
    pub version: u32,
    pub cursor: String,
    pub seen: HashSet<String>,
    pub order: Vec<String>,
}

impl DurableState {
    pub fn empty() -> DurableState {
        DurableState {
            version: 2,
            cursor: String::new(),
            seen: HashSet::new(),
            order: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
struct StateFile {
    version: u32,
    #[serde(default)]
    cursor: String,
    seen: Option<BTreeMap<String, serde_json::Value>>,
    #[serde(default)]
    order: Option<Vec<String>>,
}

pub fn load_state(path: &Path, token: &str) -> Result<DurableState, Error> {
    let empty = DurableState::empty();
    let bytes =
        match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(empty),
            Err(_) => return Err(failure(
                "STATE",
                "Saved replay state could not be opened. Check the state directory permissions.",
            )),
        };
    if bytes.len() > MAX_STATE_BYTES {
        return Err(failure(
            "STATE",
            "Saved replay state could not be read safely.",
        ));
    }
    let parsed: StateFile =
        match serde_json::from_slice(&bytes) {
            Ok(p) => p,
            Err(_) => return Err(failure(
                "STATE",
                "Saved replay state is invalid. Choose another state directory before connecting.",
            )),
        };
    let invalid = |msg: &'static str| failure("STATE", msg);
    if (parsed.version != 1 && parsed.version != 2)
        || parsed.seen.is_none()
        || !valid_cursor(&parsed.cursor)
        || parsed.cursor.contains(token)
    {
        return Err(invalid(
            "Saved replay state is invalid. Choose another state directory before connecting.",
        ));
    }
    let seen_map = parsed.seen.unwrap();
    for key in seen_map.keys() {
        if key.len() != 64 || hex_decode(key).is_none() {
            return Err(invalid("Saved deduplication state is invalid."));
        }
    }
    let mut st = DurableState {
        version: 2,
        cursor: parsed.cursor,
        seen: seen_map.keys().cloned().collect(),
        order: Vec::new(),
    };
    if parsed.version == 1 {
        // Legacy snapshots did not record age. Deterministically retain
        // a bounded subset; all new writes record FIFO order. The
        // cursor is always preserved.
        let mut keys: Vec<String> = st.seen.iter().cloned().collect();
        keys.sort();
        st.order = keys;
    } else {
        let order = parsed.order.unwrap_or_default();
        if order.len() != st.seen.len() {
            return Err(invalid("Saved deduplication order is invalid."));
        }
        let mut checked: HashSet<&String> = HashSet::new();
        for key in &order {
            if !st.seen.contains(key) || !checked.insert(key) {
                return Err(invalid("Saved deduplication order is invalid."));
            }
        }
        st.order = order;
    }
    if st.order.len() > DEDUP_LIMIT {
        let drop = st.order.len() - DEDUP_LIMIT;
        for key in st.order.drain(..drop) {
            st.seen.remove(&key);
        }
    }
    Ok(st)
}

fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(s.len() / 2);
    let nib = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    for pair in bytes.chunks(2) {
        out.push((nib(pair[0])? << 4) | nib(pair[1])?);
    }
    Some(out)
}

fn serialize_state(st: &DurableState) -> Vec<u8> {
    let mut seen = serde_json::Map::new();
    for key in &st.seen {
        seen.insert(
            key.clone(),
            serde_json::Value::Object(serde_json::Map::new()),
        );
    }
    let doc = serde_json::json!({
        "version": st.version,
        "cursor": st.cursor,
        "seen": seen,
        "order": st.order,
    });
    serde_json::to_vec(&doc).unwrap_or_default()
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Replace the state file atomically: write a temp file in the same
/// directory, fsync, rename over the target. On Windows `fs::rename`
/// uses MoveFileEx with replacement, matching the Go build's explicit
/// MoveFileEx call.
pub fn save_state(path: &Path, st: &DurableState) -> Result<(), Error> {
    let save_err = || {
        failure(
            "STATE",
            "Replay progress could not be saved. Check state directory permissions.",
        )
    };
    let dir: &Path = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).map_err(|_| save_err())?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::SeqCst);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp: PathBuf = dir.join(format!(
        ".replay-{}-{}-{}.tmp",
        std::process::id(),
        nanos,
        seq
    ));
    let bytes = serialize_state(st);
    let write = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&temp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
        }
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(_) = write {
        let _ = fs::remove_file(&temp);
        return Err(failure(
            "STATE",
            "Replay progress could not be saved durably. The event may replay after reconnecting.",
        ));
    }
    if fs::rename(&temp, path).is_err() {
        let _ = fs::remove_file(&temp);
        return Err(failure(
            "STATE",
            "Replay progress could not be saved durably. The event may replay after reconnecting.",
        ));
    }
    #[cfg(unix)]
    {
        if let Ok(d) = fs::File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

/// The acknowledge step itself lives on Session (it mutates the live
/// state under the session lock); this helper computes the successor
/// state exactly as the Go build did.
pub fn acknowledged(current: &DurableState, cursor: &str, key: &str) -> DurableState {
    let mut next = current.clone();
    next.version = 2;
    if !cursor.is_empty() {
        next.cursor = cursor.to_string();
    }
    if !key.is_empty() && !next.seen.contains(key) {
        next.seen.insert(key.to_string());
        next.order.push(key.to_string());
    }
    if next.order.len() > DEDUP_LIMIT {
        let oldest = next.order.remove(0);
        next.seen.remove(&oldest);
    }
    next
}

pub fn state_path(dir: &Path, namespace: &str) -> PathBuf {
    dir.join(format!("{}.json", namespace))
}
