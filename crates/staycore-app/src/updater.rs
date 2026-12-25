//! Optional, user-initiated GitHub release updater for StayCore.
//!
//! Never runs automatically and never contacts the network unless the user
//! explicitly clicks "Check for Updates" or "Download & Install Update".

use serde::{Deserialize, Serialize};
use staycore_config::{
    validate_github_repo, validate_safe_file_name, AppPaths, APP_DISPLAY_VERSION,
};
use staycore_security::sha256_hex;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Metadata returned after checking GitHub Releases for a newer version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfoDto {
    /// Currently installed display version (e.g. `"1.0.0"`).
    pub current_version: String,
    /// Latest published version on GitHub (e.g. `"1.1.0"`).
    pub latest_version: String,
    /// `true` when `latest_version` is strictly newer than `current_version`.
    pub update_available: bool,
    /// Release display title.
    pub release_title: String,
    /// Short human-readable release notes.
    pub release_notes: String,
    /// Release publish date (`YYYY-MM-DD`).
    pub published_at: String,
    /// Verified `https://github.com/...` release page URL.
    pub release_url: String,
    /// Matched Windows installer filename (if attached).
    pub installer_name: Option<String>,
    /// Verified `https://github.com/.../releases/download/...` URL (if attached).
    pub installer_url: Option<String>,
    /// Installer file size in bytes (if reported).
    pub installer_size_bytes: Option<u64>,
    /// Optional SHA-256 hex digest parsed from release notes.
    pub expected_sha256: Option<String>,
    /// Normalized `owner/repo` that was checked.
    pub repo: String,
}

/// Result returned after downloading and checking an installer package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDownloadResultDto {
    /// Local path of the verified downloaded installer.
    pub file_path: String,
    /// Computed SHA-256 hex digest of the downloaded file.
    pub sha256: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// `Some(true)` if matched release checksum, `None` if release listed no checksum.
    pub checksum_verified: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct RawReleaseInfo {
    tag_name: Option<String>,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: Option<String>,
    installer_name: Option<String>,
    installer_url: Option<String>,
    installer_size: Option<u64>,
}

/// Parses a semantic version triplet (`major.minor.patch`) ignoring leading `v`/`V`
/// and any pre-release or build metadata suffixes.
#[must_use]
pub fn parse_semver_triplet(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let no_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = no_v.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `latest` represents a newer release than `current`.
#[must_use]
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_triplet(current), parse_semver_triplet(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Verifies that a URL points strictly to an HTTPS GitHub release download asset.
#[must_use]
pub fn is_safe_github_download_url(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://github.com/")
        && u.contains("/releases/download/")
        && !u.chars().any(char::is_whitespace)
        && !u.chars().any(char::is_control)
}

/// Verifies that a URL points strictly to an HTTPS GitHub page.
#[must_use]
pub fn is_safe_github_page_url(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://github.com/")
        && !u.chars().any(char::is_whitespace)
        && !u.chars().any(char::is_control)
}

/// Attempts to find a 64-character SHA-256 checksum inside release notes.
#[must_use]
pub fn extract_sha256_for_asset(notes: &str, asset_name: Option<&str>) -> Option<String> {
    let asset_lower = asset_name.map(str::to_ascii_lowercase);
    let mut fallback: Option<String> = None;

    for line in notes.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(hex) = find_hex64_token(line) {
            if let Some(ref target) = asset_lower {
                if lower.contains(target.as_str()) {
                    return Some(hex);
                }
            }
            if lower.contains("sha-256") || lower.contains("sha256") {
                fallback.get_or_insert(hex);
            }
        }
    }
    fallback
}

fn find_hex64_token(line: &str) -> Option<String> {
    for raw_tok in line.split(|c: char| !c.is_ascii_hexdigit()) {
        if raw_tok.len() == 64 {
            return Some(raw_tok.to_ascii_lowercase());
        }
    }
    None
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let cleaned = text.replace("\r\n", "\n");
    let count = cleaned.chars().count();
    if count <= max_chars {
        return cleaned.trim().to_owned();
    }
    let mut out: String = cleaned.chars().take(max_chars).collect();
    out.push('…');
    out.trim().to_owned()
}

/// Checks GitHub Releases for the latest version of the specified `owner/repo`.
///
/// # Errors
/// Returns a user-friendly message if the repository is invalid, unreachable,
/// or has no published release yet.
pub fn check_github_update(repo_input: &str) -> Result<UpdateInfoDto, String> {
    let repo = validate_github_repo(repo_input).map_err(str::to_owned)?;
    let endpoint = format!("https://api.github.com/repos/{repo}/releases/latest");

    #[cfg(target_os = "windows")]
    let raw_json = fetch_release_json_windows(&endpoint)?;

    #[cfg(not(target_os = "windows"))]
    {
        let _ = endpoint;
        return Err("Automatic update check is currently supported on Windows only.".to_owned());
    }

    #[cfg(target_os = "windows")]
    {
        let parsed: RawReleaseInfo = serde_json::from_str(raw_json.trim())
            .map_err(|_| "Received an unexpected response from GitHub.".to_owned())?;

        let raw_tag = parsed
            .tag_name
            .unwrap_or_default()
            .trim()
            .to_owned();
        if raw_tag.is_empty() {
            return Err("No published release found yet for this repository.".to_owned());
        }
        let latest_version = raw_tag
            .strip_prefix('v')
            .or_else(|| raw_tag.strip_prefix('V'))
            .unwrap_or(&raw_tag)
            .to_owned();

        let release_url = parsed
            .html_url
            .filter(|u| is_safe_github_page_url(u))
            .unwrap_or_else(|| format!("https://github.com/{repo}/releases/latest"));

        let installer_name = parsed.installer_name.and_then(|n| {
            let trimmed = n.trim();
            if validate_safe_file_name(trimmed).is_ok()
                && trimmed.to_ascii_lowercase().ends_with(".exe")
            {
                Some(trimmed.to_owned())
            } else {
                None
            }
        });
        let installer_url = parsed
            .installer_url
            .filter(|u| is_safe_github_download_url(u) && installer_name.is_some());

        let body_full = parsed.body.unwrap_or_default();
        let expected_sha256 = extract_sha256_for_asset(&body_full, installer_name.as_deref());
        let published_at = parsed
            .published_at
            .map(|d| d.chars().take(10).collect::<String>())
            .unwrap_or_default();
        let release_title = parsed
            .name
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("StayCore v{latest_version}"));

        let update_available = is_newer_version(APP_DISPLAY_VERSION, &latest_version);

        Ok(UpdateInfoDto {
            current_version: APP_DISPLAY_VERSION.to_owned(),
            latest_version,
            update_available,
            release_title,
            release_notes: truncate_chars(&body_full, 1200),
            published_at,
            release_url,
            installer_name,
            installer_url,
            installer_size_bytes: parsed.installer_size,
            expected_sha256,
            repo,
        })
    }
}

#[cfg(target_os = "windows")]
fn fetch_release_json_windows(endpoint: &str) -> Result<String, String> {
    let script = r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$headers = @{
    'User-Agent' = 'StayCore-Updater'
    'Accept' = 'application/vnd.github+json'
}
$r = Invoke-RestMethod -Uri $env:STAYCORE_UPDATE_ENDPOINT -Headers $headers -TimeoutSec 15 -UseBasicParsing
$exeAssets = @($r.assets | Where-Object { $_.name -and $_.name.ToLower().EndsWith('.exe') })
$picked = $exeAssets | Where-Object { $_.name.ToLower().Contains('setup') -or $_.name.ToLower().Contains('staycore') } | Select-Object -First 1
if (-not $picked -and $exeAssets.Count -gt 0) { $picked = $exeAssets[0] }
$out = [ordered]@{
    tag_name = [string]$r.tag_name
    name = [string]$r.name
    body = [string]$r.body
    published_at = [string]$r.published_at
    html_url = [string]$r.html_url
    installer_name = if ($picked) { [string]$picked.name } else { $null }
    installer_url = if ($picked) { [string]$picked.browser_download_url } else { $null }
    installer_size = if ($picked) { [int64]$picked.size } else { $null }
}
$out | ConvertTo-Json -Compress -Depth 3
"#;

    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("STAYCORE_UPDATE_ENDPOINT", endpoint)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|_| "Could not start the update check on this computer.".to_owned())?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).to_ascii_lowercase();
        if stderr.contains("(404)") || stderr.contains("not found") {
            return Err(
                "No published release was found yet for this GitHub repository.".to_owned(),
            );
        }
        if stderr.contains("(403)") || stderr.contains("rate limit") {
            return Err("Update service is temporarily busy. Please try again later.".to_owned());
        }
        return Err(
            "Unable to reach GitHub. Please check your internet connection and repository name."
                .to_owned(),
        );
    }

    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Downloads a verified Windows installer from GitHub Releases into `%LOCALAPPDATA%\STAYCORE\Updates\`.
///
/// # Errors
/// Returns a user-friendly error if URL/filename validation fails, download fails,
/// the file is not a valid Windows executable, or checksum verification fails.
pub fn download_github_update(
    installer_url: &str,
    installer_name: &str,
    expected_sha256: Option<&str>,
) -> Result<UpdateDownloadResultDto, String> {
    if !is_safe_github_download_url(installer_url) {
        return Err("Download link is not a valid GitHub release URL.".to_owned());
    }
    validate_safe_file_name(installer_name).map_err(str::to_owned)?;
    if !installer_name.to_ascii_lowercase().ends_with(".exe") {
        return Err("Update file must be a Windows installer (.exe).".to_owned());
    }

    let updates_dir = AppPaths::default_os_paths()
        .map_err(|e| e.to_string())?
        .updates_dir();
    fs::create_dir_all(&updates_dir).map_err(|e| format!("Cannot create update folder: {e}"))?;

    let dest = updates_dir.join(installer_name);
    let tmp_dest = updates_dir.join(format!("{installer_name}.part"));
    let _ = fs::remove_file(&tmp_dest);

    #[cfg(target_os = "windows")]
    download_file_windows(installer_url, &tmp_dest)?;

    #[cfg(not(target_os = "windows"))]
    {
        let _ = dest;
        return Err("Downloading Windows installers is supported on Windows only.".to_owned());
    }

    #[cfg(target_os = "windows")]
    {
        let bytes = fs::read(&tmp_dest).map_err(|e| {
            let _ = fs::remove_file(&tmp_dest);
            format!("Could not read downloaded file: {e}")
        })?;
        if bytes.len() < 1024 || bytes.get(0..2) != Some(b"MZ") {
            let _ = fs::remove_file(&tmp_dest);
            return Err("Downloaded file does not look like a valid Windows installer.".to_owned());
        }

        let actual_sha = sha256_hex(&bytes);
        let checksum_verified = if let Some(expected) = expected_sha256 {
            let exp = expected.trim().to_ascii_lowercase();
            if exp.len() == 64 && exp != actual_sha {
                let _ = fs::remove_file(&tmp_dest);
                return Err(
                    "Security check failed: downloaded file checksum did not match the release notes."
                        .to_owned(),
                );
            }
            Some(exp == actual_sha)
        } else {
            None
        };

        let _ = fs::remove_file(&dest);
        fs::rename(&tmp_dest, &dest).map_err(|e| {
            let _ = fs::remove_file(&tmp_dest);
            format!("Could not save downloaded installer: {e}")
        })?;

        Ok(UpdateDownloadResultDto {
            file_path: dest.to_string_lossy().into_owned(),
            sha256: actual_sha,
            size_bytes: bytes.len() as u64,
            checksum_verified,
        })
    }
}

#[cfg(target_os = "windows")]
fn download_file_windows(url: &str, dest: &Path) -> Result<(), String> {
    let script = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Invoke-WebRequest -Uri $env:STAYCORE_UPDATE_URL -OutFile $env:STAYCORE_UPDATE_DEST -TimeoutSec 180 -UseBasicParsing -Headers @{ 'User-Agent' = 'StayCore-Updater' }
"#;
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("STAYCORE_UPDATE_URL", url)
        .env("STAYCORE_UPDATE_DEST", dest)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|_| "Could not start the installer download.".to_owned())?;

    if !out.status.success() {
        let _ = fs::remove_file(dest);
        return Err(
            "Download failed. Please check your internet connection or open the release page."
                .to_owned(),
        );
    }
    Ok(())
}

/// Launches a downloaded installer stored strictly inside `%LOCALAPPDATA%\STAYCORE\Updates\`.
///
/// # Errors
/// Returns an error if the file is missing, outside the updates directory, or cannot start.
pub fn launch_downloaded_installer(path: &str) -> Result<(), String> {
    let updates_dir = AppPaths::default_os_paths()
        .map_err(|e| e.to_string())?
        .updates_dir();
    let canon_dir = fs::canonicalize(&updates_dir)
        .map_err(|_| "Update folder could not be found.".to_owned())?;
    let canon_file = fs::canonicalize(PathBuf::from(path.trim()))
        .map_err(|_| "Downloaded installer could not be found.".to_owned())?;
    if !canon_file.starts_with(&canon_dir) {
        return Err("Refused to launch installer outside the StayCore update folder.".to_owned());
    }
    let is_exe = canon_file
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !is_exe {
        return Err("Update file must be a Windows installer (.exe).".to_owned());
    }
    Command::new(&canon_file)
        .spawn()
        .map_err(|e| format!("Could not start installer: {e}"))?;
    Ok(())
}

/// Opens a verified `https://github.com/` URL in the user's default browser.
///
/// # Errors
/// Returns an error if the URL is not a valid HTTPS GitHub URL.
pub fn open_github_url(url: &str) -> Result<(), String> {
    if !is_safe_github_page_url(url) {
        return Err("Blocked non-GitHub link.".to_owned());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url.trim()])
            .spawn()
            .map_err(|e| format!("Could not open browser: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_correctly() {
        assert!(is_newer_version("1.0.0", "1.0.1"));
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.2.3", "2.0.0-beta.1"));
        assert!(!is_newer_version("1.0.0", "1.0.0"));
        assert!(!is_newer_version("1.2.0", "1.1.9"));
    }

    #[test]
    fn validates_github_urls_strictly() {
        assert!(is_safe_github_download_url(
            "https://github.com/user/StayCore/releases/download/v1.1.0/StayCore-Setup-v1.1.0.exe"
        ));
        assert!(!is_safe_github_download_url(
            "https://evil.example/StayCore/releases/download/v1.1.0/setup.exe"
        ));
        assert!(!is_safe_github_download_url(
            "http://github.com/user/StayCore/releases/download/v1.1.0/setup.exe"
        ));
        assert!(is_safe_github_page_url("https://github.com/user/StayCore/releases"));
        assert!(!is_safe_github_page_url("javascript:alert(1)"));
    }

    #[test]
    fn extracts_sha256_matching_asset_or_fallback() {
        let h1 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let h2 = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let notes = format!(
            "SHA-256: {h1}  other.zip\nStayCore-Setup-v1.1.0.exe  {h2}\n"
        );
        assert_eq!(
            extract_sha256_for_asset(&notes, Some("StayCore-Setup-v1.1.0.exe")).as_deref(),
            Some(h2)
        );
        assert_eq!(
            extract_sha256_for_asset(&format!("SHA-256: {h1}"), None).as_deref(),
            Some(h1)
        );
    }
}
