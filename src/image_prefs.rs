//! Independent account-scoped opt-ins for automatic images and popup suppression.
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

type OptIns = BTreeMap<String, BTreeSet<String>>;

/// Default is an empty, memory-only store. Load with the .env path for persistence.
#[derive(Clone, Debug, Default)]
pub struct ImagePrefs {
    path: Option<PathBuf>,
    opt_ins: OptIns,
}

impl ImagePrefs {
    pub fn load(env_path: &Path) -> (Self, Option<String>) {
        Self::load_file(env_path, "image-prefs.json", "tự tải ảnh")
    }

    pub fn load_filters(env_path: &Path) -> (Self, Option<String>) {
        Self::load_file(env_path, "toast-filters.json", "lọc thông báo")
    }

    fn load_file(env_path: &Path, file: &str, feature: &str) -> (Self, Option<String>) {
        let path = env_path.with_file_name(file);
        let result = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<OptIns>(&bytes).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(OptIns::new()),
            Err(e) => Err(e),
        };
        let (opt_ins, warning) = match result {
            Ok(data) => (data, None),
            Err(e) => (OptIns::new(), Some(format!("Không đọc được {file}: {e}. Đã tắt {feature} cho mọi cuộc trò chuyện."))),
        };
        (
            Self {
                path: Some(path),
                opt_ins,
            },
            warning,
        )
    }

    /// Xoá hẳn mọi lựa chọn lọc popup đã lưu (memory + toast-filters.json)
    /// để restart không khôi phục trạng thái lọc cũ.
    pub fn clear(&mut self) -> io::Result<()> {
        if let Some(path) = &self.path {
            save(path, &OptIns::new())?;
        }
        self.opt_ins.clear();
        Ok(())
    }

    pub fn enabled(&self, account: &str, conversation: &str) -> bool {
        self.opt_ins
            .get(account)
            .is_some_and(|ids| ids.contains(conversation))
    }

    /// Publish to memory only after the replacement succeeds.
    pub fn set(&mut self, account: &str, conversation: &str, enabled: bool) -> io::Result<()> {
        let mut next = self.opt_ins.clone();
        if enabled {
            next.entry(account.into())
                .or_default()
                .insert(conversation.into());
        } else if let Some(ids) = next.get_mut(account) {
            ids.remove(conversation);
            if ids.is_empty() {
                next.remove(account);
            }
        }
        if let Some(path) = &self.path {
            save(path, &next)?;
        }
        self.opt_ins = next;
        Ok(())
    }
}

fn save(path: &Path, data: &OptIns) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let temp = path.with_file_name(format!(
        ".{}.{}-{}.tmp",
        path.file_stem().unwrap_or_default().to_string_lossy(),
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let bytes = serde_json::to_vec(data).map_err(io::Error::other)?;
    let mut file = options.open(&temp)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_env(test: impl FnOnce(&Path)) {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "imgbudget_c-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let env = dir.join(".env");
        fs::write(&env, "keep").unwrap();
        test(&env);
        assert_eq!(fs::read_to_string(&env).unwrap(), "keep");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn toggleui_e_durable_scoped_filters_corrupt_recovery_and_atomic_failure() {
        with_env(|env| {
            let path = env.with_file_name("toast-filters.json");
            let (mut prefs, warning) = ImagePrefs::load_filters(env);
            assert!(warning.is_none() && !prefs.enabled("a", "group:x"));
            prefs.set("a", "group:x", true).unwrap();
            let (mut prefs, warning) = ImagePrefs::load_filters(env);
            assert!(warning.is_none() && prefs.enabled("a", "group:x"));
            assert!(!prefs.enabled("b", "group:x") && !prefs.enabled("a", "direct:x"));
            assert!(!ImagePrefs::load(env).0.enabled("a", "group:x"));
            prefs.set("a", "group:x", false).unwrap();
            assert!(!ImagePrefs::load_filters(env).0.enabled("a", "group:x"));
            fs::write(&path, r#"{"a":["group:x"],"b":false}"#).unwrap();
            let (mut prefs, warning) = ImagePrefs::load_filters(env);
            assert!(warning.unwrap().contains("toast-filters.json"));
            assert!(!prefs.enabled("a", "group:x"));
            prefs.set("a", "group:x", true).unwrap();
            assert!(ImagePrefs::load_filters(env).0.enabled("a", "group:x"));
            fs::remove_file(&path).unwrap();
            fs::create_dir(&path).unwrap();
            assert!(prefs.set("a", "group:x", false).is_err());
            assert!(prefs.enabled("a", "group:x"));
            assert_eq!(fs::read_dir(env.parent().unwrap()).unwrap().count(), 2);
        });
    }

    #[test]
    fn imgbudget_c_default_off_and_scoped_restart() {
        with_env(|env| {
            let (mut prefs, warning) = ImagePrefs::load(env);
            assert!(warning.is_none());
            assert!(!ImagePrefs::default().enabled("a", "same"));
            assert!(!prefs.enabled("a", "same"));
            assert!(!env.with_file_name("image-prefs.json").exists());
            prefs.set("a", "same", true).unwrap();
            prefs.set("a", "other", true).unwrap();
            let (mut prefs, warning) = ImagePrefs::load(env);
            assert!(warning.is_none());
            assert!(prefs.enabled("a", "same"));
            assert!(!prefs.enabled("b", "same"));
            prefs.set("b", "same", true).unwrap();
            prefs.set("a", "same", false).unwrap();
            let (prefs, warning) = ImagePrefs::load(env);
            assert!(warning.is_none());
            assert!(!prefs.enabled("a", "same"));
            assert!(prefs.enabled("a", "other"));
            assert!(prefs.enabled("b", "same"));
        });
    }

    #[test]
    fn imgbudget_c_corrupt_warns_and_recovers_on_set() {
        with_env(|env| {
            let path = env.with_file_name("image-prefs.json");
            for bad in [r#"{"a":["same"],"b":false}"#, "{"] {
                fs::write(&path, bad).unwrap();
                let (mut prefs, warning) = ImagePrefs::load(env);
                assert!(warning.unwrap().contains("image-prefs.json"));
                assert!(!prefs.enabled("a", "same"));
                assert_eq!(fs::read_to_string(&path).unwrap(), bad);
                prefs.set("a", "same", true).unwrap();
                assert!(ImagePrefs::load(env).0.enabled("a", "same"));
            }
        });
    }

    #[test]
    fn imgbudget_c_failed_replace_keeps_state_and_cleans_temp() {
        with_env(|env| {
            let mut prefs = ImagePrefs::load(env).0;
            fs::create_dir(env.with_file_name("image-prefs.json")).unwrap();
            assert!(prefs.set("a", "same", true).is_err());
            assert!(!prefs.enabled("a", "same"));
            assert_eq!(fs::read_dir(env.parent().unwrap()).unwrap().count(), 2);
            assert!(ImagePrefs::load(env).1.is_some());
        });
    }
}
