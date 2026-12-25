//! STAYCORE configuration, OS data path resolution, and environment health checks.
//!
//! Strictly separates read-only application binaries from user data directories:
//! - Windows: `%LOCALAPPDATA%\STAYCORE\`
//! - Linux (future): `$XDG_DATA_HOME/staycore/` or `~/.local/share/staycore/`

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Baseline application metadata.
pub const APP_NAME: &str = "StayCore";

/// Baseline application version (Cargo workspace package version).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Public display version shown in window titles, installer, and update checks.
pub const APP_DISPLAY_VERSION: &str = "1.0.0";

/// Default GitHub repository (`owner/repo`) used for optional manual update checks.
pub const DEFAULT_GITHUB_REPO: &str = "khightfox/StayCore";

/// Baseline default UI language (`en` per Master Prompt Section 16).
pub const DEFAULT_LANGUAGE: &str = "en";

/// Baseline default currency code (`MYR` per Master Prompt Section 16).
pub const DEFAULT_CURRENCY_CODE: &str = "MYR";

/// Errors produced by configuration and path initialization.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// Failed to determine the operating system user data directory.
    #[error("Unable to resolve OS user data directory")]
    NoDataDir,
    /// Filesystem I/O failure.
    #[error("Filesystem error: {0}")]
    Io(#[from] std::io::Error),
    /// Configuration serialization error.
    #[error("Config JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Complete separated directory layout for STAYCORE user data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppPaths {
    /// Root user data directory.
    pub root: PathBuf,
    /// Active SQLite directory (`Database/`).
    pub database_dir: PathBuf,
    /// Active SQLite database file (`Database/staycore.db`).
    pub database_file: PathBuf,
    /// Pre-migration SQLite snapshots (`Database/PreMigration/`).
    pub pre_migration_dir: PathBuf,
    /// Pre-restore SQLite safety snapshots (`Database/PreRestore/`).
    pub pre_restore_dir: PathBuf,
    /// Manual encrypted backups (`Backups/Manual/`).
    pub backups_manual_dir: PathBuf,
    /// Automatic scheduled encrypted backups (`Backups/Automatic/`).
    pub backups_auto_dir: PathBuf,
    /// Exported invoices (`Documents/Invoices/`).
    pub documents_invoices_dir: PathBuf,
    /// Exported receipts (`Documents/Receipts/`).
    pub documents_receipts_dir: PathBuf,
    /// Archived reports (`Documents/Reports/`).
    pub documents_reports_dir: PathBuf,
    /// Property logos (`Attachments/PropertyLogos/`).
    pub property_logos_dir: PathBuf,
    /// Room images (`Attachments/RoomImages/`).
    pub room_images_dir: PathBuf,
    /// Opt-in encrypted guest documents (`Attachments/GuestDocuments/`).
    pub guest_documents_dir: PathBuf,
    /// Active text log files (`Logs/Current/`).
    pub logs_current_dir: PathBuf,
    /// Rotated/archived text log files (`Logs/Archive/`).
    pub logs_archive_dir: PathBuf,
    /// Local bootstrap configuration (`Configuration/`).
    pub configuration_dir: PathBuf,
}

impl AppPaths {
    /// Builds the full directory structure under an explicit root path.
    #[must_use]
    pub fn from_root(root: PathBuf) -> Self {
        let database_dir = root.join("Database");
        let backups_dir = root.join("Backups");
        let documents_dir = root.join("Documents");
        let attachments_dir = root.join("Attachments");
        let logs_dir = root.join("Logs");
        Self {
            database_file: database_dir.join("staycore.db"),
            pre_migration_dir: database_dir.join("PreMigration"),
            pre_restore_dir: database_dir.join("PreRestore"),
            backups_manual_dir: backups_dir.join("Manual"),
            backups_auto_dir: backups_dir.join("Automatic"),
            documents_invoices_dir: documents_dir.join("Invoices"),
            documents_receipts_dir: documents_dir.join("Receipts"),
            documents_reports_dir: documents_dir.join("Reports"),
            property_logos_dir: attachments_dir.join("PropertyLogos"),
            room_images_dir: attachments_dir.join("RoomImages"),
            guest_documents_dir: attachments_dir.join("GuestDocuments"),
            logs_current_dir: logs_dir.join("Current"),
            logs_archive_dir: logs_dir.join("Archive"),
            configuration_dir: root.join("Configuration"),
            database_dir,
            root,
        }
    }

    /// Resolves the default OS user data directory (`%LOCALAPPDATA%\STAYCORE\` on Windows).
    ///
    /// # Errors
    /// Returns [`ConfigError::NoDataDir`] if the OS provides no writable local data directory.
    pub fn default_os_paths() -> Result<Self, ConfigError> {
        let base = dirs::data_local_dir().ok_or(ConfigError::NoDataDir)?;
        let folder = if cfg!(windows) {
            "STAYCORE"
        } else {
            "staycore"
        };
        Ok(Self::from_root(base.join(folder)))
    }

    /// Returns the default manual backup folder (`My Documents\StayCore\Backup`).
    #[must_use]
    pub fn default_manual_backup_dir() -> PathBuf {
        dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(std::env::temp_dir)
            .join("StayCore")
            .join("Backup")
    }

    /// Ensures all required user-data subdirectories exist on disk.
    ///
    /// # Errors
    /// Returns [`ConfigError::Io`] if any directory cannot be created.
    pub fn ensure_dirs(&self) -> Result<(), ConfigError> {
        let all = [
            &self.root,
            &self.database_dir,
            &self.pre_migration_dir,
            &self.pre_restore_dir,
            &self.backups_manual_dir,
            &self.backups_auto_dir,
            &self.documents_invoices_dir,
            &self.documents_receipts_dir,
            &self.documents_reports_dir,
            &self.property_logos_dir,
            &self.room_images_dir,
            &self.guest_documents_dir,
            &self.logs_current_dir,
            &self.logs_archive_dir,
            &self.configuration_dir,
        ];
        for dir in all {
            fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    /// Path to `local_prefs.json` (remembered username, theme, language — never secrets).
    #[must_use]
    pub fn local_prefs_file(&self) -> PathBuf {
        self.configuration_dir.join("local_prefs.json")
    }

    /// Directory where manually downloaded installer updates are staged (`Updates/`).
    #[must_use]
    pub fn updates_dir(&self) -> PathBuf {
        self.root.join("Updates")
    }
}

/// Non-sensitive bootstrap UI preferences saved outside the database.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalPrefs {
    /// Default UI language (`"en"` or `"ms"`).
    pub language: String,
    /// Color theme (`"light"` or `"dark"`).
    pub theme: String,
    /// Optional remembered login username (NEVER stores passwords).
    pub remembered_username: Option<String>,
    /// Optional GitHub repository (`owner/repo`) for manual update checks.
    #[serde(default)]
    pub update_repo: Option<String>,
}

impl Default for LocalPrefs {
    fn default() -> Self {
        Self {
            language: DEFAULT_LANGUAGE.to_owned(),
            theme: "light".to_owned(),
            remembered_username: None,
            update_repo: None,
        }
    }
}

impl LocalPrefs {
    /// Loads preferences from disk, falling back to safe defaults if missing.
    ///
    /// # Errors
    /// Returns [`ConfigError`] if the existing file is unreadable or malformed JSON.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Saves preferences atomically via temp file + rename.
    ///
    /// # Errors
    /// Returns [`ConfigError`] if writing fails.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(self)?;
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

/// Advisory warnings detected about the local host environment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvironmentWarning {
    /// Machine-readable warning code.
    pub code: String,
    /// Severity: `"info"`, `"warning"`, or `"high"`.
    pub severity: String,
    /// Human-readable description.
    pub message: String,
}

/// Checks whether a path appears to reside on a UNC network share or cloud-synced folder.
#[must_use]
pub fn path_looks_unsafe_for_sqlite(path: &Path) -> Option<EnvironmentWarning> {
    let text = path.to_string_lossy();
    let lower = text.to_ascii_lowercase();
    if text.starts_with(r"\\") {
        return Some(EnvironmentWarning {
            code: "SQLITE_NETWORK_PATH".to_owned(),
            severity: "high".to_owned(),
            message: "Database path appears to be on a network share (UNC). Mode A requires local storage only.".to_owned(),
        });
    }
    let sync_markers = ["onedrive", "dropbox", "google drive", "icloud", "nextcloud"];
    if sync_markers.iter().any(|m| lower.contains(m)) {
        return Some(EnvironmentWarning {
            code: "SQLITE_CLOUD_SYNC_PATH".to_owned(),
            severity: "high".to_owned(),
            message: "Database path appears to be inside a cloud-synced folder. Active SQLite files must not be synced live.".to_owned(),
        });
    }
    None
}

/// Returns environment advisories including the Windows 10 EOL notice when applicable.
#[must_use]
pub fn collect_environment_warnings(paths: &AppPaths) -> Vec<EnvironmentWarning> {
    let mut warnings = Vec::new();
    if let Some(w) = path_looks_unsafe_for_sqlite(&paths.database_file) {
        warnings.push(w);
    }
    #[cfg(windows)]
    if is_windows_10_or_older() {
        warnings.push(EnvironmentWarning {
            code: "WINDOWS_10_EOL".to_owned(),
            severity: "warning".to_owned(),
            message: "Windows 10 reached end of general support on 14 October 2025. Consider upgrading to a supported OS with full-disk encryption (BitLocker).".to_owned(),
        });
    }
    warnings
}

#[cfg(windows)]
fn is_windows_10_or_older() -> bool {
    use std::process::Command;
    // Best-effort check via `cmd /C ver` (no unsafe win32 FFI required).
    let output = Command::new("cmd").args(["/C", "ver"]).output();
    let Ok(out) = output else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    // Windows 11 reports build >= 22000 (e.g. "10.0.22631.xxxx" or "10.0.26100.xxxx").
    // Windows 10 reports build < 22000 (e.g. "10.0.19045.xxxx").
    if let Some(start) = text.find("10.0.") {
        let rest = &text[start + 5..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(build) = digits.parse::<u32>() {
            return build < 22_000;
        }
    }
    false
}

/// Validates that a user-supplied filename contains no path separators or traversal segments.
///
/// # Errors
/// Returns an error string when the name is empty, absolute, or attempts traversal.
pub fn validate_safe_file_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() || name.len() > 200 {
        return Err("Invalid file name length");
    }
    if name == "." || name == ".." || name.contains("..") {
        return Err("Path traversal is not allowed");
    }
    if name.contains('/') || name.contains('\\') || name.contains(':') || name.contains('\0') {
        return Err("Invalid path characters");
    }
    Ok(())
}

/// Validates and normalizes a GitHub repository reference (`owner/repo` or `https://github.com/owner/repo`).
///
/// # Errors
/// Returns an error message when the format is invalid or contains unsafe characters.
pub fn validate_github_repo(input: &str) -> Result<String, &'static str> {
    let mut trimmed = input.trim();
    if let Some(rest) = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
    {
        trimmed = rest;
    }
    let trimmed = trimmed.trim_end_matches('/');
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    let mut parts = trimmed.split('/');
    let (Some(owner), Some(repo), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err("Enter repository as owner/repo (example: khightfox/StayCore).");
    };
    let is_safe = |s: &str| -> bool {
        !s.is_empty()
            && s.len() <= 100
            && !s.contains("..")
            && s != "."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    };
    if !is_safe(owner) || !is_safe(repo) {
        return Err("Repository name may only contain letters, numbers, '-', '_', and '.'.");
    }
    Ok(format!("{owner}/{repo}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_constants_match_spec() {
        assert_eq!(APP_NAME, "StayCore");
        assert_eq!(DEFAULT_LANGUAGE, "en");
        assert_eq!(DEFAULT_CURRENCY_CODE, "MYR");
    }

    #[test]
    fn detects_unsafe_sqlite_paths() {
        let unc = PathBuf::from(r"\\NAS\share\staycore.db");
        assert_eq!(
            path_looks_unsafe_for_sqlite(&unc).map(|w| w.code),
            Some("SQLITE_NETWORK_PATH".to_owned())
        );
        let onedrive = PathBuf::from(r"C:\Users\Test\OneDrive\STAYCORE\staycore.db");
        assert_eq!(
            path_looks_unsafe_for_sqlite(&onedrive).map(|w| w.code),
            Some("SQLITE_CLOUD_SYNC_PATH".to_owned())
        );
        let local = PathBuf::from(r"C:\Users\Test\AppData\Local\STAYCORE\Database\staycore.db");
        assert_eq!(path_looks_unsafe_for_sqlite(&local), None);
    }

    #[test]
    fn rejects_path_traversal_file_names() {
        assert!(validate_safe_file_name("../secret.db").is_err());
        assert!(validate_safe_file_name(r"C:\windows\system32").is_err());
        assert!(validate_safe_file_name("report_2026.csv").is_ok());
    }

    #[test]
    fn creates_full_directory_layout_under_temp() {
        let base = std::env::temp_dir().join(format!("staycore_cfg_test_{}", std::process::id()));
        let paths = AppPaths::from_root(base.clone());
        paths.ensure_dirs().expect("ensure_dirs should succeed");
        assert!(paths.database_dir.is_dir());
        assert!(paths.backups_manual_dir.is_dir());
        assert!(paths.guest_documents_dir.is_dir());
        assert!(paths.logs_current_dir.is_dir());
        let prefs = LocalPrefs {
            language: "ms".to_owned(),
            theme: "dark".to_owned(),
            remembered_username: Some("admin".to_owned()),
            update_repo: Some("staycore/STAYCORE".to_owned()),
        };
        prefs
            .save(&paths.local_prefs_file())
            .expect("save prefs should succeed");
        let loaded = LocalPrefs::load(&paths.local_prefs_file()).expect("load prefs");
        assert_eq!(loaded.language, "ms");
        assert_eq!(loaded.remembered_username.as_deref(), Some("admin"));
        assert_eq!(loaded.update_repo.as_deref(), Some("staycore/STAYCORE"));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn validates_github_repo_slugs() {
        assert_eq!(
            validate_github_repo("idwon/STAYCORE"),
            Ok("idwon/STAYCORE".to_owned())
        );
        assert_eq!(
            validate_github_repo("https://github.com/idwon/STAYCORE.git/"),
            Ok("idwon/STAYCORE".to_owned())
        );
        assert!(validate_github_repo("https://evil.example/idwon/STAYCORE").is_err());
        assert!(validate_github_repo("idwon/../other").is_err());
        assert!(validate_github_repo("only-one-part").is_err());
    }
}
