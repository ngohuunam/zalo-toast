//! GitHub Releases self-update support.
//!
//! Release parsing, numeric version selection, and checksum validation are
//! platform-independent so they can be exercised by the Linux test build.
//! Transport is delegated to the engine's existing handwritten HTTPS client;
//! this module never carries credentials.

use std::cmp::Ordering;
use std::fmt;
#[cfg(windows)]
use std::fs;
#[cfg(windows)]
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::engine;

/// The public repository that publishes updater assets.
pub const RELEASE_REPOSITORY: &str = "ngohuunam/zalo-toast";
pub const EXE_ASSET_NAME: &str = "ZaloToast.exe";
pub const CHECKSUM_ASSET_NAME: &str = "ZaloToast.exe.sha256";
const API_LIMIT: usize = 4 << 20;
const EXE_LIMIT: usize = 128 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub download_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub tag_name: String,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug)]
pub enum UpdateError {
    InvalidRelease(String),
    Network(String),
    Http(u16),
    Checksum(String),
    Io(String),
    Unsupported(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRelease(s) => write!(f, "Dữ liệu release không hợp lệ: {s}"),
            Self::Network(s) => write!(f, "Không thể kiểm tra cập nhật: {s}"),
            Self::Http(status) => write!(f, "GitHub trả HTTP {status}"),
            Self::Checksum(s) => write!(f, "Xác minh cập nhật thất bại: {s}"),
            Self::Io(s) => write!(f, "Không thể cài bản cập nhật: {s}"),
            Self::Unsupported(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for UpdateError {}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

/// Parse the subset of the GitHub release response used by the updater.
pub fn parse_release_json(body: &[u8]) -> Result<Release, UpdateError> {
    let raw: GithubRelease = serde_json::from_slice(body)
        .map_err(|_| UpdateError::InvalidRelease("JSON không đọc được".to_string()))?;
    parse_version(&raw.tag_name)
        .map_err(|_| UpdateError::InvalidRelease("tag_name không phải semver số".to_string()))?;
    if raw.tag_name.trim().is_empty() {
        return Err(UpdateError::InvalidRelease("tag_name trống".to_string()));
    }
    Ok(Release {
        tag_name: raw.tag_name,
        assets: raw
            .assets
            .into_iter()
            .map(|asset| ReleaseAsset {
                name: asset.name,
                download_url: asset.browser_download_url,
            })
            .collect(),
    })
}

/// Compare two numeric `major.minor.patch` versions. A leading `v` is
/// accepted for release tags, while pre-release/build suffixes are rejected.
pub fn compare_versions(current: &str, remote: &str) -> Result<Ordering, UpdateError> {
    let left = parse_version(current)
        .map_err(|_| UpdateError::InvalidRelease("phiên bản hiện tại không hợp lệ".to_string()))?;
    let right = parse_version(remote)
        .map_err(|_| UpdateError::InvalidRelease("tag release không hợp lệ".to_string()))?;
    Ok(left.cmp(&right))
}

/// Return whether a release is strictly newer than the running package.
pub fn is_newer_than_current(release: &Release) -> Result<bool, UpdateError> {
    Ok(compare_versions(env!("CARGO_PKG_VERSION"), &release.tag_name)? == Ordering::Less)
}

fn parse_version(raw: &str) -> Result<[u64; 3], ()> {
    let value = raw.strip_prefix('v').unwrap_or(raw);
    let parts: Vec<&str> = value.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
        return Err(());
    }
    let mut out = [0u64; 3];
    for (slot, part) in out.iter_mut().zip(parts) {
        if !part.bytes().all(|byte| byte.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return Err(());
        }
        *slot = part.parse().map_err(|_| ())?;
    }
    Ok(out)
}

fn asset<'a>(release: &'a Release, name: &str) -> Result<&'a ReleaseAsset, UpdateError> {
    release
        .assets
        .iter()
        .find(|asset| asset.name == name)
        .ok_or_else(|| UpdateError::InvalidRelease(format!("thiếu asset {name}")))
}

/// Verify the exact SHA-256 sidecar format emitted by the release workflow.
pub fn verify_checksum(exe: &[u8], sidecar: &str) -> Result<(), UpdateError> {
    let line = sidecar.strip_suffix('\n').unwrap_or(sidecar);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let Some((expected, filename)) = line.split_once("  ") else {
        return Err(UpdateError::Checksum("sai định dạng sidecar".to_string()));
    };
    if expected.contains(char::is_whitespace)
        || filename.contains(char::is_whitespace)
        || filename != EXE_ASSET_NAME
        || expected.len() != 64
    {
        return Err(UpdateError::Checksum("sai định dạng sidecar".to_string()));
    }
    if !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(UpdateError::Checksum("SHA-256 không phải hex".to_string()));
    }
    let digest = Sha256::digest(exe);
    let actual = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(UpdateError::Checksum("SHA-256 không khớp".to_string()));
    }
    Ok(())
}

fn github_get(path: &str, limit: usize) -> Result<Vec<u8>, UpdateError> {
    let (status, body) =
        engine::github_get(path, limit).map_err(|error| UpdateError::Network(error.to_string()))?;
    if !(200..300).contains(&status) {
        return Err(UpdateError::Http(status));
    }
    Ok(body)
}

/// Check the latest public release and return it only when strictly newer.
pub fn latest_newer_release() -> Result<Option<Release>, UpdateError> {
    let path = format!("/repos/{RELEASE_REPOSITORY}/releases/latest");
    let body = github_get(&path, API_LIMIT)?;
    let release = parse_release_json(&body)?;
    if is_newer_than_current(&release)? {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

/// Download and verify both updater assets before any local file is touched.
pub fn download_verified(release: &Release) -> Result<Vec<u8>, UpdateError> {
    let exe = asset(release, EXE_ASSET_NAME)?;
    let checksum = asset(release, CHECKSUM_ASSET_NAME)?;
    let exe_bytes = github_get_asset(exe, EXE_LIMIT)?;
    let checksum_bytes = github_get_asset(checksum, 16 << 10)?;
    let checksum_text = String::from_utf8(checksum_bytes)
        .map_err(|_| UpdateError::Checksum("sidecar không phải UTF-8".to_string()))?;
    verify_checksum(&exe_bytes, &checksum_text)?;
    Ok(exe_bytes)
}

#[derive(Debug)]
pub enum UpdateEvent {
    Checking,
    Available(String),
    Downloading,
    Installing,
    RestartRequired,
    NoUpdate,
    Error(String),
}

/// Check for a newer release without downloading or installing anything.
pub fn check_latest<F>(emit: F) -> Result<Option<Release>, UpdateError>
where
    F: Fn(UpdateEvent),
{
    check_with(latest_newer_release, emit)
}

fn check_with<L, F>(lookup: L, mut emit: F) -> Result<Option<Release>, UpdateError>
where
    L: FnOnce() -> Result<Option<Release>, UpdateError>,
    F: FnMut(UpdateEvent),
{
    emit(UpdateEvent::Checking);
    let release = match lookup() {
        Ok(release) => release,
        Err(error) => {
            emit(UpdateEvent::Error(error.to_string()));
            return Err(error);
        }
    };
    match &release {
        Some(release) => emit(UpdateEvent::Available(release.tag_name.clone())),
        None => emit(UpdateEvent::NoUpdate),
    }
    Ok(release)
}

/// Download, verify, install, and restart one release after explicit user action.
pub fn install_update<F>(release: &Release, emit: F) -> Result<InstallResult, UpdateError>
where
    F: Fn(UpdateEvent),
{
    emit(UpdateEvent::Downloading);
    let exe = match download_verified(release) {
        Ok(exe) => exe,
        Err(error) => {
            emit(UpdateEvent::Error(error.to_string()));
            return Err(error);
        }
    };
    emit(UpdateEvent::Installing);
    match install_verified(&exe) {
        Ok(result) => {
            emit(UpdateEvent::RestartRequired);
            Ok(result)
        }
        Err(error) => {
            emit(UpdateEvent::Error(error.to_string()));
            Err(error)
        }
    }
}

fn github_get_asset(asset: &ReleaseAsset, limit: usize) -> Result<Vec<u8>, UpdateError> {
    // GitHub's browser_download_url is expected to be an HTTPS URL on the
    // public host. Construct the request target from the URL rather than
    // trusting it as an arbitrary host, so an API response cannot redirect
    // the updater to a credential-bearing or unrelated endpoint.
    let _ = asset_path(&asset.download_url)?;
    github_get(&asset.download_url, limit)
}

fn asset_path(url: &str) -> Result<&str, UpdateError> {
    let repo_prefix = format!("https://github.com/{RELEASE_REPOSITORY}/");
    url.strip_prefix(&repo_prefix)
        .map(|_| &url["https://github.com".len()..])
        .ok_or_else(|| UpdateError::InvalidRelease("URL asset không thuộc github.com".to_string()))
}

/// Result of a successful Windows handoff to the replacement process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallResult {
    Restarted,
}

/// Remove the previous executable left by a successful handoff.
pub fn cleanup_previous_install() -> Result<(), UpdateError> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|error| UpdateError::Io(error.to_string()))?;
        let old = old_path(&exe);
        if old.exists() {
            fs::remove_file(old).map_err(|error| UpdateError::Io(error.to_string()))?;
        }
    }
    Ok(())
}

/// Atomically stage a verified executable and hand execution to it on Windows.
/// Linux keeps this branch testable by returning a clear unsupported result.
pub fn install_verified(exe_bytes: &[u8]) -> Result<InstallResult, UpdateError> {
    #[cfg(windows)]
    {
        let exe = std::env::current_exe().map_err(|error| UpdateError::Io(error.to_string()))?;
        let temp = temp_path(&exe);
        let old = old_path(&exe);
        fs::write(&temp, exe_bytes).map_err(|error| UpdateError::Io(error.to_string()))?;
        if let Err(error) = replace_and_restart(&exe, &temp, &old) {
            let _ = fs::remove_file(&temp);
            return Err(error);
        }
        Ok(InstallResult::Restarted)
    }
    #[cfg(not(windows))]
    {
        let _ = exe_bytes;
        Err(UpdateError::Unsupported(
            "Tự cập nhật chỉ được cài trên Windows.".to_string(),
        ))
    }
}

#[cfg(windows)]
fn old_path(exe: &Path) -> PathBuf {
    PathBuf::from(format!("{}.old", exe.display()))
}

#[cfg(windows)]
fn temp_path(exe: &Path) -> PathBuf {
    let name = exe
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ZaloToast.exe");
    exe.with_file_name(format!("{name}.update-{}", std::process::id()))
}

#[cfg(windows)]
fn replace_and_restart(exe: &Path, temp: &Path, old: &Path) -> Result<(), UpdateError> {
    if old.exists() {
        fs::remove_file(old).map_err(|error| UpdateError::Io(error.to_string()))?;
    }
    fs::rename(exe, old).map_err(|error| UpdateError::Io(error.to_string()))?;
    if let Err(error) = fs::rename(temp, exe) {
        return Err(rollback_after_failed_handoff(error.to_string(), exe, old));
    }
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let mut command = Command::new(exe);
    command.args(args).arg("--update-restart");
    if let Err(error) = command.spawn() {
        return Err(rollback_after_failed_handoff(error.to_string(), exe, old));
    }
    Ok(())
}

#[cfg(windows)]
fn rollback_after_failed_handoff(original: String, exe: &Path, old: &Path) -> UpdateError {
    let rollback = (|| {
        match fs::remove_file(exe) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        fs::rename(old, exe).map_err(|error| error.to_string())?;
        Ok::<(), String>(())
    })();
    match rollback {
        Ok(()) => UpdateError::Io(original),
        Err(rollback) => {
            UpdateError::Io(format!("{original}; khôi phục bản cũ thất bại: {rollback}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag_name: &str) -> Release {
        Release {
            tag_name: tag_name.to_string(),
            assets: Vec::new(),
        }
    }

    #[test]
    fn parses_release_and_exact_assets() {
        let body = format!(
            r#"{{"tag_name":"v1.2.3","assets":[{{"name":"ZaloToast.exe","browser_download_url":"https://github.com/{RELEASE_REPOSITORY}/releases/download/v1.2.3/ZaloToast.exe"}},{{"name":"ZaloToast.exe.sha256","browser_download_url":"https://github.com/{RELEASE_REPOSITORY}/releases/download/v1.2.3/ZaloToast.exe.sha256"}}]}}"#
        );
        let parsed = parse_release_json(body.as_bytes()).unwrap();
        assert_eq!(parsed.tag_name, "v1.2.3");
        assert_eq!(parsed.assets.len(), 2);
        assert_eq!(parsed.assets[0].name, EXE_ASSET_NAME);
    }

    #[test]
    fn rejects_missing_or_non_numeric_release_tag() {
        assert!(parse_release_json(br#"{"tag_name":"release","assets":[]}"#).is_err());
        assert!(parse_release_json(br#"{"tag_name":"v1.2","assets":[]}"#).is_err());
    }

    #[test]
    fn compares_numeric_versions_and_requires_strictly_newer() {
        assert_eq!(compare_versions("0.1.2", "v0.1.3").unwrap(), Ordering::Less);
        assert_eq!(compare_versions("0.1.3", "0.1.3").unwrap(), Ordering::Equal);
        assert_eq!(
            compare_versions("0.2.0", "v0.1.99").unwrap(),
            Ordering::Greater
        );
        assert!(is_newer_than_current(&release(env!("CARGO_PKG_VERSION"))).unwrap() == false);
        assert!(compare_versions("0.01.2", "0.1.3").is_err());
    }

    #[test]
    fn verifies_sha256_sidecar_and_rejects_wrong_file_or_hash() {
        let bytes = b"fixture executable";
        let hash = Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let sidecar = format!("{hash}  {EXE_ASSET_NAME}\n");
        assert!(verify_checksum(bytes, &sidecar).is_ok());
        assert!(verify_checksum(bytes, &sidecar.replace("  ", " ")).is_err());
        assert!(verify_checksum(bytes, &format!("{sidecar}extra")).is_err());
        assert!(verify_checksum(bytes, &format!("{hash}  other.exe")).is_err());
        assert!(verify_checksum(b"changed", &sidecar).is_err());
    }

    #[test]
    fn install_is_explicit_and_does_not_run_from_check_events() {
        let release = release("v9.9.9");
        let mut events = Vec::new();
        let checked = check_with(|| Ok(Some(release.clone())), |event| events.push(event));
        assert_eq!(checked.unwrap(), Some(release));
        assert!(matches!(events[0], UpdateEvent::Checking));
        assert!(matches!(events[1], UpdateEvent::Available(ref tag) if tag == "v9.9.9"));
        assert!(!events.iter().any(|event| matches!(
            event,
            UpdateEvent::Downloading | UpdateEvent::Installing | UpdateEvent::RestartRequired
        )));
    }

    #[test]
    fn asset_urls_are_restricted_to_github_host() {
        let valid = ReleaseAsset {
            name: EXE_ASSET_NAME.to_string(),
            download_url: format!("https://github.com/{RELEASE_REPOSITORY}/a"),
        };
        assert_eq!(
            asset_path(&valid.download_url).unwrap(),
            format!("/{RELEASE_REPOSITORY}/a").as_str()
        );
        let external = ReleaseAsset {
            name: EXE_ASSET_NAME.to_string(),
            download_url: "https://example.invalid/a".to_string(),
        };
        assert!(asset_path(&external.download_url).is_err());
    }
}
