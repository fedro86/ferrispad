use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::app::infrastructure::error::AppError;
use crate::app::services::http;
use crate::app::services::session::DEFAULT_SESSION_NAME;

/// Largest release binary the updater will download.
const MAX_BINARY_BYTES: u64 = 256 * 1024 * 1024;

/// FerrisPad's official signing public key (same key used for plugin signing).
/// This key verifies both plugin signatures and release binary signatures.
const SIGNING_PUBLIC_KEY: [u8; 32] = [
    0x7f, 0x14, 0x24, 0xc5, 0x14, 0x5d, 0x99, 0xd7, 0xf0, 0xfd, 0x7c, 0x12, 0xdd, 0x5c, 0x3d, 0x8b,
    0x8f, 0x6d, 0x6b, 0x4e, 0xe7, 0xba, 0xb1, 0x2c, 0xd0, 0xdb, 0xdf, 0xbc, 0x17, 0x54, 0xff, 0x56,
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum UpdateChannel {
    Stable,
    Beta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub name: String,
    #[serde(default)]
    pub body: String,
    pub html_url: String,
    pub published_at: String,
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

impl ReleaseInfo {
    /// Get the version string (tag_name without 'v' prefix)
    pub fn version(&self) -> String {
        self.tag_name.trim_start_matches('v').to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    NoUpdate,
    UpdateAvailable(ReleaseInfo),
    Error(String),
}

/// Compare two semantic versions
/// Returns true if remote is newer than current
pub fn is_newer_version(current: &str, remote: &str) -> bool {
    match (
        semver::Version::parse(current),
        semver::Version::parse(remote),
    ) {
        (Ok(curr), Ok(rem)) => rem > curr,
        _ => false, // If parsing fails, assume not newer
    }
}

/// True when running inside a Flatpak sandbox, where the installed binary
/// is read-only and updates are delivered through Flatpak instead.
pub fn is_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

/// Who delivers FerrisPad's own updates (T0158). Plugin updates are not
/// concerned: they always come from the plugin registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateSource {
    /// The .zip, the .exe, the .deb, the .dmg: the built-in updater checks
    /// GitHub and replaces the binary.
    BuiltIn,
    /// Flatpak installs it: the binary is read-only, `flatpak update` and
    /// the software stores deliver new versions.
    Flatpak,
    /// The Microsoft Store's MSIX package: its folder is read-only, the
    /// Store's policies forbid self-updates, and GitHub's builds are not
    /// the Store's.
    MicrosoftStore,
}

impl UpdateSource {
    /// Where updates come from, for Help → Check for Updates; `None` for
    /// the built-in updater, which checks instead.
    pub fn elsewhere_notice(self) -> Option<&'static str> {
        match self {
            UpdateSource::BuiltIn => None,
            UpdateSource::Flatpak => Some(
                "FerrisPad was installed as a Flatpak.\n\nUpdates are delivered through Flatpak (your software store\nor `flatpak update`), not by the built-in updater.",
            ),
            UpdateSource::MicrosoftStore => Some(
                "FerrisPad was installed from the Microsoft Store.\n\nUpdates are delivered through the Microsoft Store,\nnot by the built-in updater.",
            ),
        }
    }

    /// The short reason Settings gives next to its disabled update boxes;
    /// `None` for the built-in updater.
    pub fn settings_note(self) -> Option<&'static str> {
        match self {
            UpdateSource::BuiltIn => None,
            UpdateSource::Flatpak => Some("Updates come from Flatpak."),
            UpdateSource::MicrosoftStore => Some("Updates come from the Microsoft Store."),
        }
    }
}

/// The one rule for who delivers updates, from how FerrisPad was installed.
/// The two never meet (Flatpak is Linux, MSIX Windows); if they did, the
/// Flatpak, checked first, would win.
pub fn update_source(in_flatpak: bool, in_msix_package: bool) -> UpdateSource {
    if in_flatpak {
        UpdateSource::Flatpak
    } else if in_msix_package {
        UpdateSource::MicrosoftStore
    } else {
        UpdateSource::BuiltIn
    }
}

/// Who delivers updates to this process.
pub fn current_update_source() -> UpdateSource {
    update_source(is_flatpak(), is_msix_package())
}

/// `ERROR_SUCCESS`, `ERROR_INSUFFICIENT_BUFFER` and
/// `APPMODEL_ERROR_NO_PACKAGE`, as `GetCurrentPackageFullName` returns them.
/// Checked against the windows crate's constants at compile time on Windows.
const ERROR_SUCCESS_CODE: u32 = 0;
const ERROR_INSUFFICIENT_BUFFER_CODE: u32 = 122;
const APPMODEL_ERROR_NO_PACKAGE_CODE: u32 = 15700;

#[cfg(windows)]
const _: () = {
    use windows::Win32::Foundation::{
        APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS,
    };
    assert!(ERROR_SUCCESS.0 == ERROR_SUCCESS_CODE);
    assert!(ERROR_INSUFFICIENT_BUFFER.0 == ERROR_INSUFFICIENT_BUFFER_CODE);
    assert!(APPMODEL_ERROR_NO_PACKAGE.0 == APPMODEL_ERROR_NO_PACKAGE_CODE);
};

/// Whether `GetCurrentPackageFullName`, asked with a zero-length buffer,
/// says the process runs from a package. Inside one it answers
/// `ERROR_INSUFFICIENT_BUFFER` (the name does not fit in zero characters);
/// outside, `APPMODEL_ERROR_NO_PACKAGE`. Any other answer is unexpected:
/// it counts as no package, so FerrisPad keeps its built-in updater, as
/// before T0158.
fn package_status_is_packaged(status: u32) -> bool {
    match status {
        ERROR_SUCCESS_CODE | ERROR_INSUFFICIENT_BUFFER_CODE => true,
        APPMODEL_ERROR_NO_PACKAGE_CODE => false,
        _ => false,
    }
}

/// True when the process runs from an MSIX package (the Microsoft Store's).
#[cfg(windows)]
pub fn is_msix_package() -> bool {
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    use windows::core::PWSTR;

    let mut length: u32 = 0;
    // SAFETY: `length` is a valid u32 for the call's duration, and with a
    // length of 0 and a null buffer the function writes nothing but the
    // length it would need (documented way to query it).
    let status = unsafe { GetCurrentPackageFullName(&mut length, PWSTR::null()) };
    package_status_is_packaged(status.0)
}

/// True when the process runs from an MSIX package: never, off Windows,
/// where the answer is always the query's "no package".
#[cfg(not(windows))]
pub fn is_msix_package() -> bool {
    package_status_is_packaged(APPMODEL_ERROR_NO_PACKAGE_CODE)
}

/// Check if enough time has passed since last check (24 hours)
pub fn should_check_now(last_check_timestamp: i64) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let twenty_four_hours = 24 * 60 * 60; // 24 hours in seconds
    (now - last_check_timestamp) >= twenty_four_hours
}

/// Fetch the latest release from GitHub
pub fn fetch_latest_release(
    owner: &str,
    repo: &str,
    channel: UpdateChannel,
) -> Result<ReleaseInfo, AppError> {
    let url = match channel {
        UpdateChannel::Stable => {
            format!(
                "https://api.github.com/repos/{}/{}/releases/latest",
                owner, repo
            )
        }
        UpdateChannel::Beta => {
            format!("https://api.github.com/repos/{}/{}/releases", owner, repo)
        }
    };

    let mut response = http::get(&url, 10)
        .call()
        .map_err(|e| AppError::Update(format!("Failed to connect to update server: {}", e)))?;

    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(AppError::Update(format!(
            "Update server returned error: {}",
            status
        )));
    }

    let body = response
        .body_mut()
        .read_to_vec()
        .map_err(|e| AppError::Update(format!("Failed to read update information: {}", e)))?;

    match channel {
        UpdateChannel::Stable => {
            let release: ReleaseInfo = serde_json::from_slice(&body).map_err(|e| {
                AppError::Update(format!("Failed to parse update information: {}", e))
            })?;
            Ok(release)
        }
        UpdateChannel::Beta => {
            let releases: Vec<ReleaseInfo> = serde_json::from_slice(&body).map_err(|e| {
                AppError::Update(format!("Failed to parse update information: {}", e))
            })?;

            releases
                .into_iter()
                .next()
                .ok_or_else(|| AppError::Update("No releases found".to_string()))
        }
    }
}

/// Check for updates given current version and settings
pub fn check_for_updates(
    current_version: &str,
    channel: UpdateChannel,
    skipped_versions: &[String],
) -> UpdateCheckResult {
    // Fetch latest release from GitHub
    let release = match fetch_latest_release("fedro86", "ferrispad", channel) {
        Ok(r) => r,
        Err(e) => return UpdateCheckResult::Error(e.to_string()),
    };

    // Extract version from tag_name (remove 'v' prefix if present)
    let remote_version = release.tag_name.trim_start_matches('v');

    // Check if this version is skipped by user
    if skipped_versions.iter().any(|v| v == remote_version) {
        return UpdateCheckResult::NoUpdate;
    }

    // Compare versions
    if is_newer_version(current_version, remote_version) {
        UpdateCheckResult::UpdateAvailable(release)
    } else {
        UpdateCheckResult::NoUpdate
    }
}

/// Release asset name for the running platform, or `None` when releases carry
/// no binary for it (self-update is then not offered).
pub fn get_platform_asset_name() -> Option<&'static str> {
    asset_name_for(std::env::consts::OS, std::env::consts::ARCH)
}

/// Release asset name for an OS/architecture pair (`std::env::consts` values).
/// A binary is only ever matched to the architecture it was built for.
fn asset_name_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("macos", _) => Some("macos-universal"),
        ("windows", "x86_64") => Some("windows-x64.exe"),
        ("windows", "aarch64") => Some("windows-arm64.exe"),
        ("linux", "x86_64") => Some("linux-amd64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        _ => None,
    }
}

/// Compute SHA-256 checksum of binary data
fn compute_checksum(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let result = hasher.finalize();
    hex::encode(result)
}

/// Verify a binary's signature
///
/// The signature is over the message: "{version}:{platform}:{sha256_hex}"
/// This ties the signature to a specific version and platform.
fn verify_binary_signature(
    binary_data: &[u8],
    version: &str,
    platform: &str,
    signature_b64: &str,
) -> Result<(), AppError> {
    // Compute checksum of the binary
    let checksum = compute_checksum(binary_data);

    // Build the message that was signed
    let message = format!("{}:{}:{}", version, platform, checksum);

    // Decode public key
    let verifying_key = VerifyingKey::from_bytes(&SIGNING_PUBLIC_KEY)
        .map_err(|e| AppError::Update(format!("Invalid public key: {}", e)))?;

    // Decode signature from base64
    let signature_bytes =
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, signature_b64)
            .map_err(|e| AppError::Update(format!("Invalid signature encoding: {}", e)))?;

    // ed25519 signatures are exactly 64 bytes
    if signature_bytes.len() != 64 {
        return Err(AppError::Update(format!(
            "Invalid signature length: expected 64, got {}",
            signature_bytes.len()
        )));
    }

    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|e| AppError::Update(format!("Invalid signature format: {}", e)))?;

    // Verify
    verifying_key
        .verify(message.as_bytes(), &signature)
        .map_err(|_| {
            AppError::Update("Signature verification failed - binary may be tampered".to_string())
        })
}

/// Fetch the signature file for a release asset
fn fetch_signature(release: &ReleaseInfo, asset_name: &str) -> Result<String, AppError> {
    let sig_asset_name = format!("{}.sig", asset_name);

    let sig_asset = release
        .assets
        .iter()
        .find(|a| a.name == sig_asset_name)
        .ok_or_else(|| {
            AppError::Update(format!(
                "No signature file found for {} (expected {})",
                asset_name, sig_asset_name
            ))
        })?;

    let mut response = http::get(&sig_asset.browser_download_url, 10)
        .call()
        .map_err(|e| AppError::Update(format!("Failed to download signature: {}", e)))?;

    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(AppError::Update(format!(
            "Failed to download signature: HTTP {}",
            status
        )));
    }

    // Signature file contains just the base64 signature (trimmed)
    let signature = response
        .body_mut()
        .read_to_string()
        .map_err(|e| AppError::Update(format!("Invalid signature file: {}", e)))?
        .trim()
        .to_string();

    Ok(signature)
}

/// Download and verify a release binary
///
/// This function:
/// 1. Downloads the binary from the release assets
/// 2. Downloads the corresponding .sig file
/// 3. Verifies the signature matches the binary
/// 4. Only writes to disk if verification passes
///
/// Returns an error if verification fails or signature is missing.
pub fn download_and_verify<F>(
    release: &ReleaseInfo,
    dest_path: &std::path::Path,
    mut progress_cb: F,
) -> Result<(), AppError>
where
    F: FnMut(f32),
{
    let platform = get_platform_asset_name().ok_or_else(|| {
        AppError::Update(format!(
            "No release binary is published for {} {}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ))
    })?;
    let version = release.version();

    // Find the binary asset
    let binary_asset = release
        .assets
        .iter()
        .find(|a| a.name.ends_with(platform))
        .ok_or_else(|| {
            AppError::Update(format!(
                "No release binary found for platform: {}",
                platform
            ))
        })?;

    eprintln!("[update] Downloading {} ...", binary_asset.name);
    progress_cb(0.0);

    // Download binary
    let mut response = http::get(&binary_asset.browser_download_url, 120) // Longer timeout for large binaries
        .call()
        .map_err(|e| AppError::Update(format!("Failed to download update: {}", e)))?;

    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(AppError::Update(format!(
            "Download failed with status: {}",
            status
        )));
    }

    // ureq caps `read_to_vec` at 10 MB by default; release binaries are larger.
    let binary_data = response
        .body_mut()
        .with_config()
        .limit(MAX_BINARY_BYTES)
        .read_to_vec()
        .map_err(|e| AppError::Update(format!("Failed to download update: {}", e)))?;
    let binary_data = binary_data.as_slice();
    eprintln!("[update] Downloaded {} bytes", binary_data.len());
    progress_cb(0.5);

    // Fetch and verify signature
    eprintln!("[update] Fetching signature...");
    let signature = fetch_signature(release, &binary_asset.name)?;

    eprintln!("[update] Verifying signature...");
    verify_binary_signature(binary_data, &version, platform, &signature)?;

    eprintln!("[update] Signature verified successfully");
    progress_cb(0.9);

    // Only write to disk after verification passes
    std::fs::write(dest_path, binary_data)?;
    progress_cb(1.0);

    Ok(())
}

/// Replace the current executable with a new one
pub fn install_update(new_binary_path: &std::path::Path) -> Result<(), AppError> {
    let current_exe = std::env::current_exe()?;

    // On Windows, we can't overwrite a running exe, but we can rename it.
    // On macOS/Linux, it's also safer to rename the old one first.
    let old_exe = current_exe.with_extension("old");

    // Clean up any previous .old file
    if old_exe.exists() {
        let _ = std::fs::remove_file(&old_exe);
    }

    // Rename current exe to .old
    std::fs::rename(&current_exe, &old_exe)?;

    // Move new exe to current location
    if let Err(e) = std::fs::rename(new_binary_path, &current_exe) {
        // Rollback on failure
        let _ = std::fs::rename(&old_exe, &current_exe);
        return Err(AppError::Io(e));
    }

    // On Unix systems, ensure the new binary is executable
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&current_exe)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&current_exe, perms)?;
    }

    Ok(())
}

/// The file FerrisPad was started from, as it was at the first call (T0260).
/// `main` calls it first thing: on Linux `current_exe` follows the running
/// file, so after an install it names the old version, moved aside.
pub fn program_path() -> Option<&'static Path> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| std::env::current_exe().ok()).as_deref()
}

/// Open the session `name` in another window, as a program of its own.
pub fn open_session_window(name: &str) {
    if let Some(mut command) = session_command(name) {
        let _ = command.spawn();
    }
}

/// The command that starts FerrisPad on `session` (T0260).
pub fn session_command(session: &str) -> Option<Command> {
    let mut command = Command::new(program_path()?);
    if session != DEFAULT_SESSION_NAME {
        command.args(["--session", session]);
    }
    Some(command)
}

/// Get current Unix timestamp
pub fn current_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    /// T0158: the rule's whole table.
    #[test]
    fn update_source_table_is_complete() {
        use super::{UpdateSource, update_source};
        assert_eq!(update_source(false, false), UpdateSource::BuiltIn);
        assert_eq!(update_source(true, false), UpdateSource::Flatpak);
        assert_eq!(update_source(false, true), UpdateSource::MicrosoftStore);
        // Never met in practice; the Flatpak wins.
        assert_eq!(update_source(true, true), UpdateSource::Flatpak);
    }

    /// T0158: only the built-in updater checks; the others say who delivers.
    #[test]
    fn update_source_notices_name_who_delivers() {
        use super::UpdateSource;
        assert_eq!(UpdateSource::BuiltIn.elsewhere_notice(), None);
        assert_eq!(UpdateSource::BuiltIn.settings_note(), None);
        let store = UpdateSource::MicrosoftStore;
        assert!(
            store
                .elsewhere_notice()
                .is_some_and(|t| t.contains("Microsoft Store"))
        );
        assert!(
            store
                .settings_note()
                .is_some_and(|t| t.contains("Microsoft Store"))
        );
        let flatpak = UpdateSource::Flatpak;
        assert!(
            flatpak
                .elsewhere_notice()
                .is_some_and(|t| t.contains("Flatpak"))
        );
        assert!(
            flatpak
                .settings_note()
                .is_some_and(|t| t.contains("Flatpak"))
        );
    }

    /// T0158: inside a package the zero-length query answers "buffer too
    /// small"; outside, "no package"; anything else keeps the built-in
    /// updater.
    #[test]
    fn update_source_package_status_reads_the_query() {
        use super::package_status_is_packaged;
        assert!(package_status_is_packaged(122));
        assert!(package_status_is_packaged(0));
        assert!(!package_status_is_packaged(15700));
        assert!(!package_status_is_packaged(87)); // ERROR_INVALID_PARAMETER
        assert!(!package_status_is_packaged(u32::MAX));
    }

    /// T0158: off Windows there is no MSIX package, and on the test run's
    /// Windows (a plain executable) there is none either.
    #[test]
    fn update_source_no_package_for_a_plain_build() {
        assert!(!super::is_msix_package());
        if !super::is_flatpak() {
            assert_eq!(super::current_update_source(), super::UpdateSource::BuiltIn);
        }
    }

    use super::*;

    #[test]
    fn asset_name_never_offers_another_architectures_binary() {
        // A build on an architecture without a published binary must not be
        // offered another architecture's: it would replace itself with one
        // that cannot run.
        assert_eq!(asset_name_for("windows", "x86"), None);
        assert_eq!(asset_name_for("linux", "riscv64"), None);
    }

    #[test]
    fn asset_name_for_published_platforms() {
        assert_eq!(asset_name_for("linux", "x86_64"), Some("linux-amd64"));
        assert_eq!(asset_name_for("linux", "aarch64"), Some("linux-arm64"));
        assert_eq!(asset_name_for("windows", "x86_64"), Some("windows-x64.exe"));
        // T0187: a native ARM64 build updates from its own binary.
        assert_eq!(
            asset_name_for("windows", "aarch64"),
            Some("windows-arm64.exe")
        );
        assert_eq!(asset_name_for("macos", "x86_64"), Some("macos-universal"));
        assert_eq!(asset_name_for("macos", "aarch64"), Some("macos-universal"));
    }

    #[test]
    fn test_version_comparison_newer() {
        assert!(is_newer_version("0.1.4", "0.1.5"));
        assert!(is_newer_version("0.1.4", "0.2.0"));
        assert!(is_newer_version("0.1.4", "1.0.0"));
    }

    #[test]
    fn test_version_comparison_same() {
        assert!(!is_newer_version("0.1.5", "0.1.5"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
    }

    #[test]
    fn test_version_comparison_older() {
        assert!(!is_newer_version("0.1.5", "0.1.4"));
        assert!(!is_newer_version("1.0.0", "0.9.9"));
    }

    #[test]
    fn test_version_comparison_prerelease() {
        // Prereleases are considered lower than releases
        assert!(is_newer_version("0.1.4", "0.1.5-beta.1"));
        assert!(is_newer_version("0.1.5-beta.1", "0.1.5"));
        assert!(!is_newer_version("0.1.5", "0.1.5-beta.1"));
    }

    #[test]
    fn test_version_comparison_invalid() {
        // Invalid versions should return false
        assert!(!is_newer_version("invalid", "0.1.5"));
        assert!(!is_newer_version("0.1.4", "invalid"));
        assert!(!is_newer_version("invalid", "invalid"));
    }

    #[test]
    fn test_should_check_now_yes() {
        // 25 hours ago
        let twenty_five_hours_ago = current_timestamp() - (25 * 60 * 60);
        assert!(should_check_now(twenty_five_hours_ago));
    }

    #[test]
    fn test_should_check_now_no() {
        // 1 hour ago
        let one_hour_ago = current_timestamp() - (60 * 60);
        assert!(!should_check_now(one_hour_ago));
    }

    #[test]
    fn test_should_check_now_exactly_24h() {
        // Exactly 24 hours - should return true
        let exactly_24h_ago = current_timestamp() - (24 * 60 * 60);
        assert!(should_check_now(exactly_24h_ago));
    }

    #[test]
    fn test_should_check_now_never_checked() {
        // Never checked before (timestamp = 0)
        assert!(should_check_now(0));
    }

    #[test]
    fn test_release_info_serialization() {
        let release = ReleaseInfo {
            tag_name: "0.1.5".to_string(),
            name: "Release 0.1.5".to_string(),
            body: "Test release".to_string(),
            html_url: "https://github.com/test/test/releases/tag/0.1.5".to_string(),
            published_at: "2025-10-02T00:00:00Z".to_string(),
            prerelease: false,
            assets: vec![],
        };

        let json = serde_json::to_string(&release).unwrap();
        let parsed: ReleaseInfo = serde_json::from_str(&json).unwrap();

        assert_eq!(release.version(), parsed.version());
        assert_eq!(release.tag_name, parsed.tag_name);
        assert_eq!(release.version(), "0.1.5");
    }

    #[test]
    fn test_update_channel_serialization() {
        let stable = UpdateChannel::Stable;
        let beta = UpdateChannel::Beta;

        let stable_json = serde_json::to_string(&stable).unwrap();
        let beta_json = serde_json::to_string(&beta).unwrap();

        assert!(stable_json.contains("Stable"));
        assert!(beta_json.contains("Beta"));
    }
}
