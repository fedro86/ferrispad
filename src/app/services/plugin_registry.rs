//! Plugin registry service for fetching and installing plugins from the official repository
//! and community sources.

use std::fmt;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::app::infrastructure::error::AppError;
use crate::app::plugins::get_plugin_dir;
use crate::app::services::http;
use crate::app::services::plugin_verify::{VerificationStatus, verify_checksum, verify_plugin};

/// URL to the official plugin registry
const REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/fedro86/ferrispad-plugins/main/plugins.json";

/// Base URL for downloading plugin files
const REPO_RAW_BASE: &str = "https://raw.githubusercontent.com/fedro86/ferrispad-plugins/main/";

/// URL to the community plugin registry
pub const COMMUNITY_REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/fedro86/ferrispad-plugins/main/community-plugins.json";

/// The plugin registry containing available plugins
#[derive(Debug, Deserialize, Serialize)]
pub struct PluginRegistry {
    /// Schema version
    #[serde(rename = "version")]
    pub _version: u32,
    /// Last update date
    #[serde(rename = "updated")]
    pub _updated: String,
    /// List of available plugins
    pub plugins: Vec<AvailablePluginInfo>,
}

/// Information about an available plugin in the registry
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AvailablePluginInfo {
    /// Plugin name (directory name in repo)
    pub name: String,
    /// Plugin version
    pub version: String,
    /// Short description
    pub description: String,
    /// Relative path in the repo (e.g., "python-lint/")
    pub path: String,
    /// Author name
    pub author: String,
    /// License identifier
    #[serde(rename = "license")]
    pub _license: String,
    /// Tags for categorization
    pub tags: Vec<String>,
    /// Minimum FerrisPad version required
    #[serde(rename = "min_ferrispad_version")]
    pub _min_ferrispad_version: String,
    /// SHA-256 checksums of plugin files (optional, for verification)
    #[serde(default)]
    pub checksums: Option<PluginChecksums>,
    /// ed25519 signature of the plugin (optional, base64-encoded)
    #[serde(default)]
    pub signature: Option<String>,
    /// URL to the plugin's README (e.g., GitHub page)
    #[serde(default)]
    pub readme_url: Option<String>,
}

/// SHA-256 checksums for plugin files
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PluginChecksums {
    /// Checksum of init.lua in format "sha256:hexstring"
    #[serde(rename = "init.lua")]
    pub init_lua: String,
    /// Checksum of plugin.toml in format "sha256:hexstring"
    #[serde(rename = "plugin.toml")]
    pub plugin_toml: String,
}

impl AvailablePluginInfo {
    /// Check if this plugin has verification data (checksums and signature)
    pub fn is_verified(&self) -> bool {
        self.checksums.is_some() && self.signature.is_some()
    }
}

// ---------------------------------------------------------------------------
// Plugin tier and source tracking
// ---------------------------------------------------------------------------

/// Indicates the trust tier of an installed plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PluginTier {
    /// Plugin from the official FerrisPad registry (signed)
    Official,
    /// Plugin from a community registry entry (reviewed)
    Community,
    /// Manually installed plugin (unknown provenance)
    Manual,
}

impl fmt::Display for PluginTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            PluginTier::Official => "official",
            PluginTier::Community => "community",
            PluginTier::Manual => "manual",
        };
        f.write_str(s)
    }
}

impl std::str::FromStr for PluginTier {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "official" => Ok(PluginTier::Official),
            "community" => Ok(PluginTier::Community),
            "manual" => Ok(PluginTier::Manual),
            other => Err(format!("Unknown plugin tier: {}", other)),
        }
    }
}

/// Metadata written to `{plugin_dir}/.source` to record installation provenance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSource {
    /// Trust tier of the plugin
    pub tier: PluginTier,
    /// Repository URL (empty for manual installs)
    pub repo: String,
    /// Version string at install time
    pub installed_version: String,
    /// ISO-8601 date when the plugin was installed
    pub installed_date: String,
    /// The proof behind an Official tier (T0174): the signed registry path, the
    /// checksums of `init.lua` and `plugin.toml`, and the release signature,
    /// recorded by a verified official install. Without it, or when it no
    /// longer matches the files on disk, the plugin is not shown as
    /// verified. Empty (and absent from the file) otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<OfficialProof>,
}

/// See [`PluginSource::proof`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialProof {
    pub path: String,
    pub init_lua: String,
    pub plugin_toml: String,
    pub signature: String,
}

/// The community plugin registry
#[derive(Debug, Deserialize, Serialize)]
pub struct CommunityRegistry {
    /// Schema version
    pub version: u32,
    /// Last update date
    pub updated: String,
    /// List of community plugins
    pub plugins: Vec<CommunityPluginInfo>,
}

/// Information about a community plugin
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CommunityPluginInfo {
    /// Plugin name (directory name)
    pub name: String,
    /// Repository URL
    pub repo: String,
    /// Git ref to fetch from (tag like "v1.0.0" or commit hash).
    /// Using a tag/commit ensures checksums always match an immutable snapshot.
    #[serde(alias = "branch")]
    pub git_ref: String,
    /// Plugin version
    pub version: String,
    /// Short description
    pub description: String,
    /// Author name
    pub author: String,
    /// License identifier
    pub license: String,
    /// Minimum FerrisPad version required
    pub min_ferrispad_version: String,
    /// Tags for categorization
    pub tags: Vec<String>,
    /// SHA-256 checksums of plugin files (required for community plugins)
    pub checksums: PluginChecksums,
}

// ---------------------------------------------------------------------------
// .source file I/O
// ---------------------------------------------------------------------------

/// Read the `.source` provenance file for an installed plugin.
///
/// Returns `None` if the file does not exist or cannot be parsed.
pub fn read_plugin_source(plugin_name: &str) -> Option<PluginSource> {
    let path = get_plugin_dir().join(plugin_name).join(".source");
    let content = std::fs::read_to_string(path).ok()?;
    toml::from_str(&content).ok()
}

/// Write the `.source` provenance file for an installed plugin.
pub fn write_plugin_source(plugin_name: &str, source: &PluginSource) -> Result<(), AppError> {
    let dir = get_plugin_dir().join(plugin_name);
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(".source");
    let content = toml::to_string(source)
        .map_err(|e| AppError::Network(format!("Failed to serialize .source: {}", e)))?;
    std::fs::write(path, content)?;
    Ok(())
}

/// Determine the trust tier of an installed plugin by reading its `.source` file.
///
/// Falls back to `Manual` if the file is missing or unreadable.
pub fn determine_plugin_tier(plugin_name: &str) -> PluginTier {
    tier_of_plugin_dir(&get_plugin_dir().join(plugin_name))
}

/// The trust tier shown for the plugin installed in `plugin_dir`. Official
/// only when `.source` carries the proof of a verified install and that
/// proof still verifies against the files on disk (T0174): `.source` is a plain
/// file anyone with write access to the directory can write.
fn tier_of_plugin_dir(plugin_dir: &std::path::Path) -> PluginTier {
    tier_with_proof(plugin_dir, |source, proof, init_lua, plugin_toml| {
        matches!(
            verify_plugin(
                &proof.path,
                &source.installed_version,
                init_lua,
                plugin_toml,
                Some(&proof.init_lua),
                Some(&proof.plugin_toml),
                Some(&proof.signature),
            ),
            Ok(VerificationStatus::Verified)
        )
    })
}

/// The migration for Official installs from before 0.9.11, which have no
/// proof (T0174, the user's decision): run with the signed registry the Plugin
/// Manager has already fetched, no extra network.
pub fn migrate_official_proofs(registry: &[AvailablePluginInfo]) {
    for entry in registry {
        let Ok((_, plugin_dir)) = sanitize_install_dir(&entry.path) else {
            continue;
        };
        migrate_proof_with(&plugin_dir, entry, |entry, init_lua, plugin_toml| {
            let (Some(checksums), Some(signature)) = (&entry.checksums, &entry.signature) else {
                return false;
            };
            matches!(
                verify_plugin(
                    &entry.path,
                    &entry.version,
                    init_lua,
                    plugin_toml,
                    Some(&checksums.init_lua),
                    Some(&checksums.plugin_toml),
                    Some(signature),
                ),
                Ok(VerificationStatus::Verified)
            )
        });
    }
}

/// Give the Official install in `plugin_dir` the proof of registry `entry`
/// when its files verify against it (`verified`; tests have no signing
/// key). Only an Official `.source` with no proof and the entry's version
/// is touched. Returns whether the proof was written.
fn migrate_proof_with(
    plugin_dir: &std::path::Path,
    entry: &AvailablePluginInfo,
    verified: impl Fn(&AvailablePluginInfo, &[u8], &[u8]) -> bool,
) -> bool {
    let Some(mut source) = std::fs::read_to_string(plugin_dir.join(".source"))
        .ok()
        .and_then(|content| toml::from_str::<PluginSource>(&content).ok())
    else {
        return false;
    };
    if source.tier != PluginTier::Official
        || source.proof.is_some()
        || source.installed_version != entry.version
    {
        return false;
    }
    let (Some(checksums), Some(signature)) = (&entry.checksums, &entry.signature) else {
        return false;
    };
    let (Ok(init_lua), Ok(plugin_toml)) = (
        std::fs::read(plugin_dir.join("init.lua")),
        std::fs::read(plugin_dir.join("plugin.toml")),
    ) else {
        return false;
    };
    if !verified(entry, &init_lua, &plugin_toml) {
        return false;
    }
    source.proof = Some(OfficialProof {
        path: entry.path.clone(),
        init_lua: checksums.init_lua.clone(),
        plugin_toml: checksums.plugin_toml.clone(),
        signature: signature.clone(),
    });
    let Ok(content) = toml::to_string(&source) else {
        return false;
    };
    std::fs::write(plugin_dir.join(".source"), content).is_ok()
}

/// [`tier_of_plugin_dir`] with the proof check passed in (tests have no
/// signing key). Fails closed: an Official claim that cannot be proven is
/// shown as Manual.
fn tier_with_proof(
    plugin_dir: &std::path::Path,
    verified: impl Fn(&PluginSource, &OfficialProof, &[u8], &[u8]) -> bool,
) -> PluginTier {
    let Some(source) = std::fs::read_to_string(plugin_dir.join(".source"))
        .ok()
        .and_then(|content| toml::from_str::<PluginSource>(&content).ok())
    else {
        return PluginTier::Manual;
    };
    if source.tier != PluginTier::Official {
        return source.tier;
    }
    let proven = source.proof.as_ref().is_some_and(|proof| {
        match (
            std::fs::read(plugin_dir.join("init.lua")),
            std::fs::read(plugin_dir.join("plugin.toml")),
        ) {
            (Ok(init_lua), Ok(plugin_toml)) => verified(&source, proof, &init_lua, &plugin_toml),
            _ => false,
        }
    });
    if proven {
        PluginTier::Official
    } else {
        PluginTier::Manual
    }
}

// ---------------------------------------------------------------------------
// Date helper (no chrono dependency)
// ---------------------------------------------------------------------------

/// Return today's date as an ISO-8601 string (YYYY-MM-DD).
///
/// Uses the civil-date algorithm from Howard Hinnant to avoid pulling in chrono.
fn today_date_string() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs / 86400;
    // Algorithm: http://howardhinnant.github.io/date_algorithms.html
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

// ---------------------------------------------------------------------------
// Registry fetch
// ---------------------------------------------------------------------------

/// Fetch the official plugin registry from GitHub
fn fetch_plugin_registry() -> Result<PluginRegistry, AppError> {
    let request = http::get(REGISTRY_URL, 10);
    let data = fetch_limited(request, REGISTRY_URL, MAX_REGISTRY_BYTES, "plugin registry")?;
    serde_json::from_slice(&data)
        .map_err(|e| AppError::Network(format!("Invalid JSON in registry: {}", e)))
}

/// Fetch the community plugin registry from GitHub
fn fetch_community_registry() -> Result<CommunityRegistry, AppError> {
    let request = http::get(COMMUNITY_REGISTRY_URL, 10);
    let data = fetch_limited(
        request,
        COMMUNITY_REGISTRY_URL,
        MAX_REGISTRY_BYTES,
        "community registry",
    )?;
    serde_json::from_slice(&data)
        .map_err(|e| AppError::Network(format!("Invalid JSON in community registry: {}", e)))
}

// ---------------------------------------------------------------------------
// Registry caching
// ---------------------------------------------------------------------------

/// Cache TTL: 1 hour
const CACHE_MAX_AGE_SECS: u64 = 3600;

fn cache_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ferrispad")
        .join("cache")
}

fn read_cached<T: DeserializeOwned>(filename: &str, max_age_secs: u64) -> Option<T> {
    let path = cache_dir().join(filename);
    let metadata = std::fs::metadata(&path).ok()?;
    let age = metadata
        .modified()
        .ok()?
        .elapsed()
        .unwrap_or(std::time::Duration::MAX);
    if age.as_secs() > max_age_secs {
        return None; // stale
    }
    let data = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&data).ok()
}

fn read_stale_cache<T: DeserializeOwned>(filename: &str) -> Option<T> {
    let path = cache_dir().join(filename);
    let data = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

fn write_cache(filename: &str, data: &str) {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(filename), data);
}

/// Fetch the official registry with local caching.
/// Returns fresh cache if available, otherwise fetches from network.
/// Falls back to stale cache on network errors (including rate limits).
pub fn fetch_plugin_registry_cached() -> Result<PluginRegistry, AppError> {
    if let Some(cached) = read_cached::<PluginRegistry>("plugins.json", CACHE_MAX_AGE_SECS) {
        return Ok(cached);
    }

    match fetch_plugin_registry() {
        Ok(registry) => {
            if let Ok(json) = serde_json::to_string(&registry) {
                write_cache("plugins.json", &json);
            }
            Ok(registry)
        }
        Err(e) => {
            // Serve stale cache as fallback
            if let Some(stale) = read_stale_cache::<PluginRegistry>("plugins.json") {
                Ok(stale)
            } else {
                Err(e)
            }
        }
    }
}

/// Fetch the community registry with local caching.
pub fn fetch_community_registry_cached() -> Result<CommunityRegistry, AppError> {
    if let Some(cached) =
        read_cached::<CommunityRegistry>("community-plugins.json", CACHE_MAX_AGE_SECS)
    {
        return Ok(cached);
    }

    match fetch_community_registry() {
        Ok(registry) => {
            if let Ok(json) = serde_json::to_string(&registry) {
                write_cache("community-plugins.json", &json);
            }
            Ok(registry)
        }
        Err(e) => {
            if let Some(stale) = read_stale_cache::<CommunityRegistry>("community-plugins.json") {
                Ok(stale)
            } else {
                Err(e)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// File download
// ---------------------------------------------------------------------------

/// Largest registry index (`plugins.json` / `community-plugins.json`) accepted.
const MAX_REGISTRY_BYTES: usize = 1024 * 1024;
/// Largest `init.lua` accepted, official or community.
const MAX_INIT_LUA_BYTES: usize = 100 * 1024;
/// Largest `plugin.toml` accepted, official or community.
const MAX_PLUGIN_TOML_BYTES: usize = 10 * 1024;
/// Largest optional `README.md` accepted.
const MAX_README_BYTES: usize = 100 * 1024;
/// Largest GitHub repo-metadata JSON accepted (`fetch_default_branch`).
const MAX_REPO_API_BYTES: usize = 64 * 1024;
/// Largest HTTP response head (all headers together) accepted.
const MAX_HEADERS_BYTES: usize = 64 * 1024;

/// Send `request` and return its body, refusing anything larger than
/// `max_bytes`. The body is streamed and reading stops one byte past the cap,
/// so an oversized or endless response never gets buffered in full. Every
/// download in this module goes through here, so none is unbounded.
fn fetch_limited(
    request: ureq::RequestBuilder<ureq::typestate::WithoutBody>,
    url: &str,
    max_bytes: usize,
    file_name: &str,
) -> Result<Vec<u8>, AppError> {
    use std::io::Read;

    // Bound the response head too, so a hostile server cannot stream
    // headers forever.
    let response = request
        .config()
        .max_response_header_size(MAX_HEADERS_BYTES)
        .build()
        .call()
        .map_err(|e| AppError::Network(format!("Download failed: {}", e)))?;

    let status = response.status().as_u16();
    if status == 403 || status == 429 {
        return Err(AppError::Network(
            "GitHub rate limit reached. Try again in a few minutes.".to_string(),
        ));
    }

    if status != 200 {
        return Err(AppError::Network(format!(
            "HTTP {} downloading {}",
            status, url
        )));
    }

    let mut data = Vec::new();
    // `into_reader` streams the body without ureq's own limit; the byte cap is
    // `Read::take`, one byte past `max_bytes` so an oversized body is detected.
    Read::take(
        response.into_body().into_reader(),
        (max_bytes as u64).saturating_add(1),
    )
    .read_to_end(&mut data)
    .map_err(|e| AppError::Network(format!("Download failed: {}", e)))?;
    if data.len() > max_bytes {
        return Err(AppError::Network(format!(
            "{} exceeds size limit (more than {} bytes)",
            file_name, max_bytes
        )));
    }
    Ok(data)
}

/// Download a plugin file (30 s timeout) as UTF-8 text, capped at `max_bytes`.
fn fetch_text(url: &str, max_bytes: usize, file_name: &str) -> Result<String, AppError> {
    let request = http::get(url, 30);
    let data = fetch_limited(request, url, max_bytes, file_name)?;
    String::from_utf8(data)
        .map_err(|e| AppError::Network(format!("{} is not valid UTF-8: {}", file_name, e)))
}

// ---------------------------------------------------------------------------
// GitHub URL parsing
// ---------------------------------------------------------------------------

/// Extract `(owner, repo)` from a GitHub URL.
///
/// Handles variations like trailing `/`, `.git` suffix.
/// Returns an error for non-GitHub URLs.
pub fn parse_github_url(url: &str) -> Result<(String, String), AppError> {
    let stripped = url.trim_end_matches('/');
    let stripped = stripped.strip_suffix(".git").unwrap_or(stripped);

    // Expect https://github.com/{owner}/{repo}
    let prefix = "https://github.com/";
    let path = stripped
        .strip_prefix(prefix)
        .ok_or_else(|| AppError::Network(format!("Not a GitHub URL: {}", url)))?;

    let parts: Vec<&str> = path.splitn(3, '/').collect();
    if parts.len() < 2 || parts[0].is_empty() || parts[1].is_empty() {
        return Err(AppError::Network(format!(
            "Could not parse owner/repo from GitHub URL: {}",
            url
        )));
    }

    // owner and repo go into the raw-file URL that is fetched, and the
    // install review shows them: only GitHub's own charset passes.
    if !is_github_name(parts[0]) || !is_github_name(parts[1]) {
        return Err(AppError::Network(format!(
            "Not a GitHub owner/repo name: {}",
            url
        )));
    }

    Ok((parts[0].to_string(), parts[1].to_string()))
}

/// A GitHub owner or repository name: 1 to 100 of `A-Z a-z 0-9 . _ -`, and
/// not `.` or `..`.
pub(crate) fn is_github_name(name: &str) -> bool {
    (1..=100).contains(&name.len())
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A git ref (branch or tag) fetched by name: 1 to 64 of
/// `A-Z a-z 0-9 . _ / -`, with no `..`, not starting with `/` or `-`.
pub(crate) fn is_git_ref_name(git_ref: &str) -> bool {
    (1..=64).contains(&git_ref.len())
        && !git_ref.contains("..")
        && !git_ref.starts_with(['/', '-'])
        && git_ref
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
}

// ---------------------------------------------------------------------------
// Community plugin helpers
// ---------------------------------------------------------------------------

/// Fetch the default branch name for a GitHub repository via the API.
///
/// Falls back to `"main"` if the API call fails (e.g. rate-limited).
pub fn fetch_default_branch(repo_url: &str) -> String {
    let Ok((owner, repo)) = parse_github_url(repo_url) else {
        return "main".to_string();
    };
    let api_url = format!("https://api.github.com/repos/{}/{}", owner, repo);
    let request = http::get(&api_url, 10).header("Accept", "application/vnd.github.v3+json");
    match fetch_limited(request, &api_url, MAX_REPO_API_BYTES, "repository metadata") {
        Ok(data) => {
            let body = std::str::from_utf8(&data).unwrap_or("");
            // Lightweight extraction — avoid pulling in a JSON library
            if let Some(pos) = body.find("\"default_branch\"") {
                let rest = &body[pos..];
                if let Some(start) = rest.find(':') {
                    let after_colon = rest[start + 1..].trim_start();
                    if let Some(branch) = after_colon
                        .strip_prefix('"')
                        .and_then(|s| s.split('"').next())
                    {
                        return branch.to_string();
                    }
                }
            }
            "main".to_string()
        }
        _ => "main".to_string(),
    }
}

/// Fetch the `plugin.toml` from a community plugin's GitHub repository.
///
/// Capped at `MAX_PLUGIN_TOML_BYTES` (10 KB) while downloading.
pub fn fetch_community_plugin_toml(repo_url: &str, branch: &str) -> Result<String, AppError> {
    let (owner, repo) = parse_github_url(repo_url)?;
    let url = format!(
        "https://raw.githubusercontent.com/{}/{}/{}/plugin.toml",
        owner, repo, branch
    );
    fetch_text(&url, MAX_PLUGIN_TOML_BYTES, "plugin.toml")
}

/// Fetch the `init.lua` from a community plugin's GitHub repository, capped
/// at `MAX_INIT_LUA_BYTES` while downloading. The install review scans it,
/// and the install writes these same bytes (no second download).
pub fn fetch_community_init_lua(repo_url: &str, branch: &str) -> Result<String, AppError> {
    let (owner, repo) = parse_github_url(repo_url)?;
    let url = format!(
        "https://raw.githubusercontent.com/{}/{}/{}/init.lua",
        owner, repo, branch
    );
    fetch_text(&url, MAX_INIT_LUA_BYTES, "init.lua")
}

// ---------------------------------------------------------------------------
// Install-path sanitization
// ---------------------------------------------------------------------------

/// Validate a registry/user-controlled plugin directory name and return the
/// safe absolute install path under [`get_plugin_dir`].
///
/// The registry controls this string, so it is untrusted (audit M5, T0007).
/// `Path::join` replaces the base entirely on an absolute component, and `..`
/// components walk out of the plugins directory — either lets a registry entry
/// write anywhere on disk (`/etc/cron.d/…`, `../../.config/autostart/…`). This
/// fails **closed**: the name must be a single plain path component drawn from a
/// conservative allowlist, with no separators, no traversal, and no leading dot;
/// the resulting path is then asserted to stay under the plugins dir.
///
/// Returns the `(safe_name, install_dir)` pair so callers reuse the exact
/// validated name (e.g. for the `.source` record) rather than re-deriving it.
fn sanitize_install_dir(raw_name: &str) -> Result<(String, PathBuf), AppError> {
    let reject = |why: &str| {
        AppError::Network(format!(
            "Refusing unsafe plugin directory name {raw_name:?}: {why}"
        ))
    };

    // Tolerate a trailing slash (registry paths look like "python-lint/").
    let name = raw_name.trim_end_matches('/');

    if name.is_empty() {
        return Err(reject("empty"));
    }
    // A leading dot rules out ".", "..", and hidden directories in one check.
    if name.starts_with('.') {
        return Err(reject("must not start with '.'"));
    }
    // Single component only, from a conservative allowlist. This rejects path
    // separators ('/' and '\\'), absolute paths, `..`, NUL, whitespace, and
    // shell/Unicode trickery.
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_')
    {
        return Err(reject(
            "only ASCII letters, digits, '.', '-', '_' are allowed",
        ));
    }

    let base = get_plugin_dir();
    let dir = base.join(name);

    // Belt-and-suspenders: the validated name is a single relative component, so
    // this always holds — but assert it so the boundary is explicit and any
    // future loosening of the rules above fails closed instead of escaping.
    if !dir.starts_with(&base) {
        return Err(reject("resolves outside the plugins directory"));
    }

    Ok((name.to_string(), dir))
}

// ---------------------------------------------------------------------------
// Official plugin installation
// ---------------------------------------------------------------------------

/// Install a plugin from the official registry with verification
///
/// Downloads init.lua and plugin.toml, verifies checksums and signature,
/// then writes to the plugins directory.
///
/// # Returns
/// * `Ok(VerificationStatus)` - Installation succeeded with verification status
/// * `Err(AppError)` - Installation failed (network, checksum, or file error)
pub fn install_plugin(plugin_info: &AvailablePluginInfo) -> Result<VerificationStatus, AppError> {
    // Derive directory name from the registry-controlled path (e.g.
    // "python-lint/" -> "python-lint"), sanitized so it cannot escape the
    // plugins directory (T0007).
    let (dir_name, plugin_dir) = sanitize_install_dir(&plugin_info.path)?;
    let base_url = format!("{}{}", REPO_RAW_BASE, plugin_info.path);

    // Download files to memory first (don't write until verified)
    let init_lua_url = format!("{}init.lua", base_url);
    let init_lua_content = fetch_text(&init_lua_url, MAX_INIT_LUA_BYTES, "init.lua")?;

    let plugin_toml_url = format!("{}plugin.toml", base_url);
    let plugin_toml_content = fetch_text(&plugin_toml_url, MAX_PLUGIN_TOML_BYTES, "plugin.toml")?;

    // Verify checksums and signature
    let (expected_init, expected_toml) = match &plugin_info.checksums {
        Some(checksums) => (
            Some(checksums.init_lua.as_str()),
            Some(checksums.plugin_toml.as_str()),
        ),
        None => (None, None),
    };

    let verification_status = verify_plugin(
        &plugin_info.path,
        &plugin_info.version,
        init_lua_content.as_bytes(),
        plugin_toml_content.as_bytes(),
        expected_init,
        expected_toml,
        plugin_info.signature.as_deref(),
    )?;

    // Don't install if signature is invalid
    if !verification_status.allows_install() {
        return Ok(verification_status);
    }

    // Verification passed (or unverified) - now write files
    std::fs::create_dir_all(&plugin_dir)?;

    let init_path = plugin_dir.join("init.lua");
    std::fs::write(&init_path, &init_lua_content)?;

    let toml_path = plugin_dir.join("plugin.toml");
    std::fs::write(&toml_path, &plugin_toml_content)?;

    // Try to download README.md (optional, don't fail if missing)
    let readme_url = format!("{}README.md", base_url);
    if let Ok(readme) = fetch_text(&readme_url, MAX_README_BYTES, "README.md") {
        let readme_path = plugin_dir.join("README.md");
        let _ = std::fs::write(&readme_path, &readme);
    }

    // Write .source provenance file, with the proof of a verified install
    // (T0174): the badge re-checks it against the files on disk.
    let proof = match (
        &verification_status,
        &plugin_info.checksums,
        &plugin_info.signature,
    ) {
        (VerificationStatus::Verified, Some(checksums), Some(signature)) => Some(OfficialProof {
            path: plugin_info.path.clone(),
            init_lua: checksums.init_lua.clone(),
            plugin_toml: checksums.plugin_toml.clone(),
            signature: signature.clone(),
        }),
        _ => None,
    };
    let source = PluginSource {
        tier: PluginTier::Official,
        repo: "https://github.com/fedro86/ferrispad-plugins".to_string(),
        installed_version: plugin_info.version.clone(),
        installed_date: today_date_string(),
        proof,
    };
    let _ = write_plugin_source(&dir_name, &source);

    eprintln!(
        "[plugins] Installed {} v{} to {:?} ({})",
        plugin_info.name,
        plugin_info.version,
        plugin_dir,
        verification_status.display()
    );

    Ok(verification_status)
}

// ---------------------------------------------------------------------------
// Community plugin installation
// ---------------------------------------------------------------------------

/// Install a community plugin from a GitHub repository.
///
/// `plugin_toml_content` and `init_lua_content` are the files the install
/// review fetched and showed ([`fetch_community_plugin_toml`],
/// [`fetch_community_init_lua`]): they are written as they are, after the
/// checksums if provided, so the installed code is the reviewed code. Also
/// writes the optional README and a `.source` provenance file. Returns the
/// name of the directory it wrote under the plugins directory.
pub fn install_community_plugin(
    name: &str,
    repo_url: &str,
    branch: &str,
    plugin_toml_content: &str,
    init_lua_content: &str,
    tier: PluginTier,
    checksums: Option<&PluginChecksums>,
) -> Result<String, AppError> {
    let (owner, repo) = parse_github_url(repo_url)?;

    // Static Lua analysis is advisory only (see `scan_lua_source`): the sandbox
    // is enforced by the Lua runtime + signatures, not by this text scan, so it
    // does not gate installation. The install review scanned these same
    // init.lua bytes and showed its notes before the user agreed (T0006).

    // Write files. The install name is user/community-controlled, so sanitize
    // it before joining so it cannot escape the plugins directory (T0007).
    let (safe_name, plugin_dir) = sanitize_install_dir(name)?;
    write_plugin_files(
        &plugin_dir,
        plugin_toml_content,
        init_lua_content,
        checksums,
    )?;

    // Try to download README.md (optional)
    let readme_url = format!(
        "https://raw.githubusercontent.com/{}/{}/{}/README.md",
        owner, repo, branch
    );
    if let Ok(readme) = fetch_text(&readme_url, MAX_README_BYTES, "README.md") {
        let _ = std::fs::write(plugin_dir.join("README.md"), &readme);
    }

    // Parse version from plugin.toml for the .source record
    let version = toml::from_str::<toml::Value>(plugin_toml_content)
        .ok()
        .and_then(|v| v.get("version")?.as_str().map(String::from))
        .unwrap_or_default();

    let source = PluginSource {
        tier,
        repo: repo_url.to_string(),
        installed_version: version.clone(),
        installed_date: today_date_string(),
        proof: None,
    };
    write_plugin_source(&safe_name, &source)?;

    eprintln!(
        "[plugins] Installed community plugin {} v{} from {}",
        safe_name, version, repo_url
    );

    // The directory actually written (`sanitize_install_dir` may trim the
    // name), so the caller records that one.
    Ok(safe_name)
}

/// Verify the checksums if provided, then write `init.lua` and `plugin.toml`
/// into `plugin_dir` exactly as given. Nothing is written when a checksum
/// fails.
fn write_plugin_files(
    plugin_dir: &std::path::Path,
    plugin_toml_content: &str,
    init_lua_content: &str,
    checksums: Option<&PluginChecksums>,
) -> Result<(), AppError> {
    if let Some(cs) = checksums {
        verify_checksum(init_lua_content.as_bytes(), &cs.init_lua, "init.lua")?;
        verify_checksum(
            plugin_toml_content.as_bytes(),
            &cs.plugin_toml,
            "plugin.toml",
        )?;
    }
    std::fs::create_dir_all(plugin_dir)?;
    std::fs::write(plugin_dir.join("init.lua"), init_lua_content)?;
    std::fs::write(plugin_dir.join("plugin.toml"), plugin_toml_content)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Query helpers
// ---------------------------------------------------------------------------

/// Check if a plugin is already installed
pub fn is_plugin_installed(plugin_name: &str) -> bool {
    let plugin_dir = get_plugin_dir().join(plugin_name);
    plugin_dir.join("init.lua").exists()
}

/// Parse a plugin version as semver, tolerating the short forms plugin
/// authors write (`"1"`, `"1.2"`, `"1.2-beta"`): a core with fewer than three
/// numeric components is padded with `.0` before parsing. Anything else that
/// is not valid semver yields `None`.
fn parse_plugin_version(version: &str) -> Option<semver::Version> {
    let version = version.trim();
    if let Ok(v) = semver::Version::parse(version) {
        return Some(v);
    }
    let core_end = version.find(['-', '+']).unwrap_or(version.len());
    let (core, suffix) = version.split_at(core_end);
    let padding = match core.split('.').count() {
        1 => ".0.0",
        2 => ".0",
        _ => return None,
    };
    semver::Version::parse(&format!("{core}{padding}{suffix}")).ok()
}

/// True if `available_version` is newer than `installed_version` under semver
/// ordering (so `1.0.0-rc1 < 1.0.0`). Fails closed: if either version cannot
/// be parsed, no update is offered.
pub fn is_update_available(installed_version: &str, available_version: &str) -> bool {
    match (
        parse_plugin_version(installed_version),
        parse_plugin_version(available_version),
    ) {
        (Some(installed), Some(available)) => available > installed,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // Regression (T0007, audit M5): registry/user-controlled install names must
    // not escape the plugins dir. Before the fix these went straight into
    // `get_plugin_dir().join(name)`, so an absolute path or `..` wrote outside.
    #[test]
    fn sanitize_install_dir_refuses_escaping_names() {
        let bad = [
            "../../evil",
            "../evil",
            "/tmp/evil",
            "/etc/cron.d/x",
            "..",
            ".",
            ".hidden",
            "foo/bar",
            "foo\\bar",
            "..\\..\\evil",
            "",
            "/",
            "a b",      // whitespace
            "a;rm -rf", // shell metacharacters
            "évil",     // non-ASCII
            "a\0b",     // NUL
        ];
        for name in bad {
            assert!(
                sanitize_install_dir(name).is_err(),
                "expected {name:?} to be refused"
            );
        }
    }

    #[test]
    fn sanitize_install_dir_accepts_plain_names_inside_plugins_dir() {
        let base = get_plugin_dir();
        for name in ["python-lint", "yaml-json-viewer", "a.b_c-d", "Plugin_1"] {
            let (safe, dir) = sanitize_install_dir(name).expect("should accept");
            assert_eq!(safe, name);
            assert_eq!(dir, base.join(name));
            assert!(dir.starts_with(&base), "{dir:?} escaped {base:?}");
        }
    }

    #[test]
    fn sanitize_install_dir_trims_trailing_slash() {
        // Registry paths look like "python-lint/".
        let (safe, dir) = sanitize_install_dir("python-lint/").expect("should accept");
        assert_eq!(safe, "python-lint");
        assert_eq!(dir, get_plugin_dir().join("python-lint"));
    }

    // --- T0035: download size limits apply while streaming ---

    /// One-shot local HTTP server: answers the first request with a 200 whose
    /// headers announce `declared_len` bytes, writes `sent_len` bytes of body,
    /// then holds the connection open (never finishing the body) until the
    /// test process exits. Returns the URL to fetch.
    fn serve_body_then_stall(declared_len: usize, sent_len: usize) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}/file", listener.local_addr().expect("addr"));
        std::thread::spawn(move || {
            let Ok((mut conn, _)) = listener.accept() else {
                return;
            };
            let mut req = [0u8; 4096];
            let _ = conn.read(&mut req);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {declared_len}\r\n\r\n");
            let _ = conn.write_all(head.as_bytes());
            let _ = conn.write_all(&vec![b'a'; sent_len]);
            let _ = conn.flush();
            std::thread::sleep(std::time::Duration::from_secs(120));
        });
        url
    }

    /// Run `fetch_limited` on a worker thread; `None` if it has not returned
    /// within `secs`.
    fn fetch_within(url: String, max_bytes: usize, secs: u64) -> Option<Result<Vec<u8>, AppError>> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let request = http::get_allow_http(&url, 60);
            let _ = tx.send(fetch_limited(request, &url, max_bytes, "init.lua"));
        });
        rx.recv_timeout(std::time::Duration::from_secs(secs)).ok()
    }

    // A server that announces 1 GiB, sends 200 KB past a 100 KB cap and then
    // stalls. Buffering the whole body before checking the size blocks here
    // until the network timeout (and, against a server that keeps sending,
    // allocates without bound); the cap must abort the read as soon as it is
    // crossed.
    #[test]
    fn oversized_download_aborts_mid_stream() {
        let url = serve_body_then_stall(1 << 30, 200 * 1024);
        let result = fetch_within(url, 100 * 1024, 5)
            .expect("download did not abort at the size cap: body is being buffered in full");
        let err = result.expect_err("oversized body must be rejected");
        assert!(
            err.to_string().contains("size limit"),
            "unexpected error: {err}"
        );
    }

    // A body at or under the cap is returned intact.
    #[test]
    fn download_within_limit_is_returned() {
        let url = serve_body_then_stall(1024, 1024);
        let data = fetch_within(url, 1024, 5)
            .expect("download did not finish")
            .expect("body within the cap must be accepted");
        assert_eq!(data.len(), 1024);
    }

    // Real HTTPS through the streaming path (rustls, GitHub's chunked/gzip-free
    // raw responses), bypassing the registry disk cache.
    #[test]
    #[ignore] // requires network access — run with: cargo test --lib plugin_registry -- --ignored
    fn fetch_limited_reads_real_registry_and_plugin_files() {
        let request = http::get(REGISTRY_URL, 10);
        let data = fetch_limited(request, REGISTRY_URL, MAX_REGISTRY_BYTES, "plugin registry")
            .expect("registry download");
        let registry: PluginRegistry = serde_json::from_slice(&data).expect("registry JSON");
        let first = registry.plugins.first().expect("at least one plugin");
        let init = fetch_text(
            &format!("{}{}init.lua", REPO_RAW_BASE, first.path),
            MAX_INIT_LUA_BYTES,
            "init.lua",
        )
        .expect("init.lua download");
        assert!(!init.is_empty());
    }

    #[test]
    fn test_is_update_available() {
        assert!(is_update_available("1.0.0", "1.0.1"));
        assert!(is_update_available("1.0.0", "1.1.0"));
        assert!(is_update_available("1.0.0", "2.0.0"));
        assert!(!is_update_available("1.0.0", "1.0.0"));
        assert!(!is_update_available("1.0.1", "1.0.0"));
        assert!(!is_update_available("2.0.0", "1.9.9"));
    }

    #[test]
    fn test_is_update_available_partial_versions() {
        assert!(is_update_available("1.0", "1.0.1"));
        assert!(is_update_available("1", "1.1"));
        assert!(!is_update_available("1.0.1", "1.0"));
    }

    // Regression (T0034): the hand-rolled comparator dropped every
    // non-numeric dot component, so "1.0.0-rc1" parsed as [1, 0] and compared
    // equal to "1.0.0" — the release was never offered over its own
    // prerelease, and rc1 -> rc2 was invisible.
    #[test]
    fn release_is_an_update_over_its_prerelease() {
        assert!(is_update_available("1.0.0-rc1", "1.0.0"));
        assert!(is_update_available("1.0.0-rc1", "1.0.0-rc2"));
        assert!(is_update_available("1.0-beta", "1.0.0"));
    }

    #[test]
    fn prerelease_is_not_an_update_over_its_release() {
        assert!(!is_update_available("1.0.0", "1.0.0-rc1"));
        assert!(!is_update_available("1.0.0-rc2", "1.0.0-rc1"));
        assert!(!is_update_available("1.0.0-rc1", "1.0.0-rc1"));
    }

    // Unparseable versions fail closed (no update offered), like
    // `updater::is_newer_version`.
    #[test]
    fn unparseable_version_is_never_an_update() {
        assert!(!is_update_available("1.0.0", "latest"));
        assert!(!is_update_available("garbage", "1.0.0"));
        assert!(!is_update_available("1.0.0", ""));
    }

    /// The install writes the init.lua the review scanned, byte for byte,
    /// and nothing at all when a checksum fails.
    #[test]
    fn install_writes_the_reviewed_files() {
        let dir = tempfile::tempdir().unwrap();
        let plugin_dir = dir.path().join("demo");
        let init_lua = "function M.on_text_changed() end -- reviewed\n";
        let toml = "name = \"demo\"\n";
        write_plugin_files(&plugin_dir, toml, init_lua, None).unwrap();
        assert_eq!(
            std::fs::read_to_string(plugin_dir.join("init.lua")).unwrap(),
            init_lua
        );
        assert_eq!(
            std::fs::read_to_string(plugin_dir.join("plugin.toml")).unwrap(),
            toml
        );

        let other = dir.path().join("other");
        let wrong = PluginChecksums {
            init_lua: "sha256:0000".into(),
            plugin_toml: crate::app::services::plugin_verify::compute_checksum(toml.as_bytes()),
        };
        assert!(write_plugin_files(&other, toml, init_lua, Some(&wrong)).is_err());
        assert!(!other.exists(), "files were written despite a bad checksum");
    }

    /// owner and repo go into the raw-file URL that is fetched: only GitHub's
    /// own charset passes.
    #[test]
    fn parse_github_url_rejects_names_outside_githubs_charset() {
        for url in [
            "https://github.com/a?b/c",
            "https://github.com/a/c#x",
            "https://github.com/%2e%2e/c",
            "https://github.com/../c",
            "https://github.com/a/./c",
            "https://github.com/ä/c",
            "https://github.com/a b/c",
        ] {
            assert!(parse_github_url(url).is_err(), "accepted {url}");
        }
        assert!(parse_github_url("https://github.com/fedro86/ferrispad-plugins.git").is_ok());
    }

    /// T0174: `.source` is a plain file in the plugin's directory.
    /// One written by hand (or by anything that can write there) must not
    /// earn the "✓ Verified" badge: Official needs proof that the files on
    /// disk are the signed official ones.
    #[test]
    fn a_hand_written_source_file_is_not_official() {
        let dir = tempfile::tempdir().unwrap();
        let plugin_dir = dir.path().join("python-lint");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        std::fs::write(
            plugin_dir.join("init.lua"),
            "-- not the official code\nreturn {}",
        )
        .unwrap();
        std::fs::write(plugin_dir.join("plugin.toml"), "name = \"python-lint\"\n").unwrap();
        std::fs::write(
            plugin_dir.join(".source"),
            "tier = \"official\"\nrepo = \"https://github.com/fedro86/ferrispad-plugins\"\ninstalled_version = \"9.9.9\"\ninstalled_date = \"2026-11-28\"\n",
        )
        .unwrap();
        assert_ne!(
            tier_of_plugin_dir(&plugin_dir),
            PluginTier::Official,
            "a hand-written .source made the plugin Official (\u{2713} Verified)"
        );
    }

    /// The proof is checked against the files on disk: the right files pass,
    /// a modified file fails. A fake verifier stands in for the signature
    /// (tests have no signing key); it checks the checksums.
    #[test]
    fn official_needs_a_proof_that_still_matches() {
        use crate::app::services::plugin_verify::compute_checksum;
        let dir = tempfile::tempdir().unwrap();
        let plugin_dir = dir.path().join("python-lint");
        std::fs::create_dir_all(&plugin_dir).unwrap();
        let init = "return {}";
        let toml_text = "name = \"python-lint\"\n";
        std::fs::write(plugin_dir.join("init.lua"), init).unwrap();
        std::fs::write(plugin_dir.join("plugin.toml"), toml_text).unwrap();
        let source = PluginSource {
            tier: PluginTier::Official,
            repo: String::new(),
            installed_version: "1.0.0".into(),
            installed_date: "2026-11-28".into(),
            proof: Some(OfficialProof {
                path: "python-lint/".into(),
                init_lua: compute_checksum(init.as_bytes()),
                plugin_toml: compute_checksum(toml_text.as_bytes()),
                signature: "sig".into(),
            }),
        };
        std::fs::write(
            plugin_dir.join(".source"),
            toml::to_string(&source).unwrap(),
        )
        .unwrap();
        let checksums_match = |_: &PluginSource, p: &OfficialProof, i: &[u8], t: &[u8]| {
            compute_checksum(i) == p.init_lua && compute_checksum(t) == p.plugin_toml
        };
        assert_eq!(
            tier_with_proof(&plugin_dir, checksums_match),
            PluginTier::Official
        );
        std::fs::write(plugin_dir.join("init.lua"), "-- modified\nreturn {}").unwrap();
        assert_eq!(
            tier_with_proof(&plugin_dir, checksums_match),
            PluginTier::Manual
        );
    }

    /// The user's migration (T0174): an Official install from before 0.9.11
    /// (no proof) gets the proof of its registry entry when its files verify
    /// against it, and stays unproven when they don't or the version differs.
    #[test]
    fn migration_proves_genuine_old_official_installs() {
        use crate::app::services::plugin_verify::compute_checksum;
        let checksums_match = |e: &AvailablePluginInfo, i: &[u8], t: &[u8]| {
            e.checksums.as_ref().is_some_and(|c| {
                compute_checksum(i) == c.init_lua && compute_checksum(t) == c.plugin_toml
            })
        };
        let proof_check = |_: &PluginSource, p: &OfficialProof, i: &[u8], t: &[u8]| {
            compute_checksum(i) == p.init_lua && compute_checksum(t) == p.plugin_toml
        };
        let init = "return {}";
        let toml_text = "name = \"python-lint\"\n";
        let entry = |version: &str| AvailablePluginInfo {
            name: "python-lint".into(),
            version: version.into(),
            description: String::new(),
            path: "python-lint/".into(),
            author: String::new(),
            _license: String::new(),
            tags: Vec::new(),
            _min_ferrispad_version: String::new(),
            checksums: Some(PluginChecksums {
                init_lua: compute_checksum(init.as_bytes()),
                plugin_toml: compute_checksum(toml_text.as_bytes()),
            }),
            signature: Some("sig".into()),
            readme_url: None,
        };
        let old_install = |init_lua: &str| {
            let dir = tempfile::tempdir().unwrap();
            let plugin_dir = dir.path().join("python-lint");
            std::fs::create_dir_all(&plugin_dir).unwrap();
            std::fs::write(plugin_dir.join("init.lua"), init_lua).unwrap();
            std::fs::write(plugin_dir.join("plugin.toml"), toml_text).unwrap();
            std::fs::write(
                plugin_dir.join(".source"),
                "tier = \"official\"\nrepo = \"r\"\ninstalled_version = \"1.0.0\"\ninstalled_date = \"2026-01-01\"\n",
            )
            .unwrap();
            (dir, plugin_dir)
        };

        let (_keep, genuine) = old_install(init);
        assert!(migrate_proof_with(
            &genuine,
            &entry("1.0.0"),
            checksums_match
        ));
        assert_eq!(tier_with_proof(&genuine, proof_check), PluginTier::Official);

        let (_keep, modified) = old_install("-- modified\nreturn {}");
        assert!(!migrate_proof_with(
            &modified,
            &entry("1.0.0"),
            checksums_match
        ));
        assert_eq!(tier_with_proof(&modified, proof_check), PluginTier::Manual);

        let (_keep, other_version) = old_install(init);
        assert!(!migrate_proof_with(
            &other_version,
            &entry("2.0.0"),
            checksums_match
        ));
        assert_eq!(
            tier_with_proof(&other_version, proof_check),
            PluginTier::Manual
        );
    }

    #[test]
    fn test_parse_github_url_basic() {
        let (owner, repo) = parse_github_url("https://github.com/someuser/somerepo").unwrap();
        assert_eq!(owner, "someuser");
        assert_eq!(repo, "somerepo");
    }

    #[test]
    fn test_parse_github_url_trailing_slash() {
        let (owner, repo) = parse_github_url("https://github.com/someuser/somerepo/").unwrap();
        assert_eq!(owner, "someuser");
        assert_eq!(repo, "somerepo");
    }

    #[test]
    fn test_parse_github_url_git_suffix() {
        let (owner, repo) = parse_github_url("https://github.com/someuser/somerepo.git").unwrap();
        assert_eq!(owner, "someuser");
        assert_eq!(repo, "somerepo");
    }

    #[test]
    fn test_parse_github_url_invalid() {
        assert!(parse_github_url("https://gitlab.com/user/repo").is_err());
        assert!(parse_github_url("not a url").is_err());
    }

    #[test]
    fn test_plugin_source_roundtrip() {
        let source = PluginSource {
            tier: PluginTier::Community,
            repo: "https://github.com/test/repo".to_string(),
            installed_version: "1.0.0".to_string(),
            installed_date: "2026-03-17".to_string(),
            proof: None,
        };
        let toml_str = toml::to_string(&source).unwrap();
        let parsed: PluginSource = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed.tier, PluginTier::Community);
        assert_eq!(parsed.repo, "https://github.com/test/repo");
    }

    #[test]
    fn test_plugin_tier_display() {
        assert_eq!(PluginTier::Official.to_string(), "official");
        assert_eq!(PluginTier::Community.to_string(), "community");
        assert_eq!(PluginTier::Manual.to_string(), "manual");
    }

    #[test]
    fn test_plugin_tier_from_str() {
        assert_eq!(
            "official".parse::<PluginTier>().unwrap(),
            PluginTier::Official
        );
        assert_eq!(
            "Community".parse::<PluginTier>().unwrap(),
            PluginTier::Community
        );
        assert_eq!("MANUAL".parse::<PluginTier>().unwrap(), PluginTier::Manual);
        assert!("unknown".parse::<PluginTier>().is_err());
    }

    #[test]
    fn test_plugin_tier_serde_lowercase() {
        let source = PluginSource {
            tier: PluginTier::Official,
            repo: String::new(),
            installed_version: "1.0.0".to_string(),
            installed_date: "2026-01-01".to_string(),
            proof: None,
        };
        let toml_str = toml::to_string(&source).unwrap();
        assert!(
            toml_str.contains("tier = \"official\""),
            "Expected lowercase tier in TOML: {}",
            toml_str
        );
    }

    #[test]
    fn test_today_date_string_format() {
        let date = today_date_string();
        // Should be YYYY-MM-DD format
        assert_eq!(date.len(), 10);
        assert_eq!(date.as_bytes()[4], b'-');
        assert_eq!(date.as_bytes()[7], b'-');
    }
}
