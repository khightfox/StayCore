//! Text-based logging subsystem (`.log` / `.txt` only) with mandatory secret/PII redaction,
//! size rotation (10 MB), monthly archive directories, retention pruning, and Log Explorer reader.

use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Maximum active log file size before rotating (10 MiB).
pub const MAX_LOG_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// Default log retention period in days.
pub const DEFAULT_RETENTION_DAYS: u64 = 90;

/// Logging subsystem errors.
#[derive(Debug, thiserror::Error)]
pub enum LogError {
    /// Filesystem I/O failure.
    #[error("Log I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Invalid category name.
    #[error("Unknown log category: {0}")]
    UnknownCategory(String),
}

/// Log severity levels aligned with Master Prompt Section 9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum LogSeverity {
    /// Very fine-grained diagnostic trace.
    Trace,
    /// Debug information.
    Debug,
    /// Normal operational event.
    Info,
    /// Recoverable anomaly or warning.
    Warning,
    /// Operation failure.
    Error,
    /// Severe system or integrity failure.
    Critical,
}

impl LogSeverity {
    /// Uppercase label for text log formatting.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trace => "TRACE",
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
            Self::Critical => "CRITICAL",
        }
    }
}

/// Log categories aligned with Master Prompt Section 9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogCategory {
    /// General application lifecycle.
    Application,
    /// System environment, disk, and health checks.
    System,
    /// Local authentication, lockout, and recovery events.
    Authentication,
    /// Reservation creation, updates, conflicts, and cancellations.
    Reservation,
    /// Guest profile and opt-in document access (IDs only).
    Guest,
    /// Invoices, payments, refunds, voids, and EOD closing.
    Payment,
    /// Encrypted `.scbak` backup, verification, and restore events.
    Backup,
    /// Aggregate errors and critical alerts.
    Error,
    /// Authorization denials, path traversal blocks, decryption failures.
    Security,
    /// Migrations, integrity checks, and SQLite transactions.
    Database,
}

impl LogCategory {
    /// All categories supported by STAYCORE.
    pub const ALL: [Self; 10] = [
        Self::Application,
        Self::System,
        Self::Authentication,
        Self::Reservation,
        Self::Guest,
        Self::Payment,
        Self::Backup,
        Self::Error,
        Self::Security,
        Self::Database,
    ];

    /// Returns the base filename for the category log.
    #[must_use]
    pub const fn file_name(self) -> &'static str {
        match self {
            Self::Application => "application.log",
            Self::System => "system.log",
            Self::Authentication => "authentication.log",
            Self::Reservation => "reservation.log",
            Self::Guest => "guest.log",
            Self::Payment => "payment.log",
            Self::Backup => "backup.log",
            Self::Error => "error.log",
            Self::Security => "security.log",
            Self::Database => "database.log",
        }
    }

    /// Short module tag written into each log line.
    #[must_use]
    pub const fn tag(self) -> &'static str {
        match self {
            Self::Application => "APP",
            Self::System => "SYSTEM",
            Self::Authentication => "AUTH",
            Self::Reservation => "RESERVATION",
            Self::Guest => "GUEST",
            Self::Payment => "PAYMENT",
            Self::Backup => "BACKUP",
            Self::Error => "ERROR",
            Self::Security => "SECURITY",
            Self::Database => "DATABASE",
        }
    }

    /// Parses a category from its snake_case identifier.
    ///
    /// # Errors
    /// Returns [`LogError::UnknownCategory`] when unmatched.
    pub fn from_name(name: &str) -> Result<Self, LogError> {
        match name {
            "application" => Ok(Self::Application),
            "system" => Ok(Self::System),
            "authentication" | "auth" => Ok(Self::Authentication),
            "reservation" => Ok(Self::Reservation),
            "guest" => Ok(Self::Guest),
            "payment" => Ok(Self::Payment),
            "backup" => Ok(Self::Backup),
            "error" => Ok(Self::Error),
            "security" => Ok(Self::Security),
            "database" => Ok(Self::Database),
            _ => Err(LogError::UnknownCategory(name.to_owned())),
        }
    }
}

/// A parsed log line returned to the Log Explorer UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    /// Source file name (e.g. `authentication.log`).
    pub file_name: String,
    /// Raw formatted line (already redacted on write).
    pub line: String,
}

/// Sensitive key prefixes whose values are redacted before writing to disk.
const SENSITIVE_KEYS: [&str; 14] = [
    "password",
    "passwd",
    "pwd",
    "passphrase",
    "hash",
    "token",
    "secret",
    "key",
    "id_number",
    "passport",
    "ic_number",
    "nric",
    "card_number",
    "cvv",
];

/// Redacts `key=value` pairs whose key matches a sensitive pattern and strips control newlines.
#[must_use]
pub fn redact_message(raw: &str) -> String {
    let single_line = raw.replace(['\r', '\n'], " ");
    let mut out = Vec::new();
    for token in single_line.split(' ') {
        if let Some((k, _)) = token.split_once('=') {
            let key_lower = k
                .trim_start_matches(['(', '[', '{', '"', '\''])
                .to_ascii_lowercase();
            let is_sensitive = SENSITIVE_KEYS.iter().any(|s| key_lower.contains(s));
            if is_sensitive {
                out.push(format!("{k}=[REDACTED]"));
                continue;
            }
        }
        if let Some((k, _)) = token.split_once(':') {
            let key_lower = k
                .trim_start_matches(['(', '[', '{', '"', '\''])
                .to_ascii_lowercase();
            let is_sensitive = SENSITIVE_KEYS.iter().any(|s| key_lower.contains(s));
            if is_sensitive {
                out.push(format!("{k}:[REDACTED]"));
                continue;
            }
        }
        out.push(token.to_owned());
    }
    out.join(" ")
}

/// Thread-safe text log writer enforcing redaction, rotation, and mirror error logging.
pub struct TextLogger {
    current_dir: PathBuf,
    archive_dir: PathBuf,
    lock: Mutex<()>,
}

impl TextLogger {
    /// Creates a new logger pointing at `Logs/Current` and `Logs/Archive`.
    ///
    /// # Errors
    /// Returns [`LogError::Io`] if directories cannot be created.
    pub fn new(current_dir: PathBuf, archive_dir: PathBuf) -> Result<Self, LogError> {
        fs::create_dir_all(&current_dir)?;
        fs::create_dir_all(&archive_dir)?;
        Ok(Self {
            current_dir,
            archive_dir,
            lock: Mutex::new(()),
        })
    }

    /// Appends a single redacted log line to the appropriate category file.
    /// Errors and Critical events are mirrored to `error.log`.
    pub fn write(&self, category: LogCategory, severity: LogSeverity, message: &str) {
        let Ok(_guard) = self.lock.lock() else {
            return;
        };
        let ts = Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z");
        let clean = redact_message(message);
        let line = format!(
            "[{ts}] [{}] [{}] {clean}\n",
            severity.as_str(),
            category.tag()
        );
        let _ = self.append_to_file(category.file_name(), &line);
        if matches!(severity, LogSeverity::Error | LogSeverity::Critical)
            && category != LogCategory::Error
        {
            let _ = self.append_to_file(LogCategory::Error.file_name(), &line);
        }
    }

    /// Convenience helper for `INFO` events.
    pub fn info(&self, category: LogCategory, message: &str) {
        self.write(category, LogSeverity::Info, message);
    }

    /// Convenience helper for `WARNING` events.
    pub fn warn(&self, category: LogCategory, message: &str) {
        self.write(category, LogSeverity::Warning, message);
    }

    /// Convenience helper for `ERROR` events.
    pub fn error(&self, category: LogCategory, message: &str) {
        self.write(category, LogSeverity::Error, message);
    }

    fn append_to_file(&self, file_name: &str, line: &str) -> Result<(), LogError> {
        let path = self.current_dir.join(file_name);
        if path.exists() {
            let meta = fs::metadata(&path)?;
            if meta.len() >= MAX_LOG_FILE_BYTES {
                self.rotate_file(&path, file_name)?;
            }
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        file.write_all(line.as_bytes())?;
        Ok(())
    }

    fn rotate_file(&self, active_path: &Path, file_name: &str) -> Result<(), LogError> {
        let now = Local::now();
        let month_dir = self.archive_dir.join(now.format("%Y-%m").to_string());
        fs::create_dir_all(&month_dir)?;
        let stem = file_name.trim_end_matches(".log");
        let archived = month_dir.join(format!("{stem}_{}.log", now.format("%Y%m%d_%H%M%S")));
        fs::rename(active_path, archived)?;
        Ok(())
    }

    /// Queries active log files with optional category, severity, and substring filters.
    /// Returns newest matching entries first, capped at `limit`.
    ///
    /// # Errors
    /// Returns [`LogError::Io`] on read failure.
    pub fn query(
        &self,
        category: Option<LogCategory>,
        min_severity: Option<&str>,
        search: Option<&str>,
        limit: usize,
    ) -> Result<Vec<LogEntry>, LogError> {
        let target_files: Vec<&str> = match category {
            Some(c) => vec![c.file_name()],
            None => LogCategory::ALL.iter().map(|c| c.file_name()).collect(),
        };
        let search_lower = search
            .map(str::to_ascii_lowercase)
            .filter(|s| !s.is_empty());
        let sev_upper = min_severity
            .map(str::to_ascii_uppercase)
            .filter(|s| !s.is_empty() && s != "ALL");
        let cap = limit.clamp(1, 1000);
        let mut results = Vec::new();
        for name in target_files {
            let path = self.current_dir.join(name);
            if !path.exists() {
                continue;
            }
            let file = File::open(&path)?;
            let reader = BufReader::new(file);
            for line_res in reader.lines() {
                let Ok(line) = line_res else {
                    continue;
                };
                if let Some(ref sev) = sev_upper {
                    if !line.contains(&format!("[{sev}]")) {
                        continue;
                    }
                }
                if let Some(ref q) = search_lower {
                    if !line.to_ascii_lowercase().contains(q) {
                        continue;
                    }
                }
                results.push(LogEntry {
                    file_name: name.to_owned(),
                    line,
                });
            }
        }
        results.reverse();
        results.truncate(cap);
        Ok(results)
    }

    /// Lists active log files and their sizes in bytes.
    #[must_use]
    pub fn list_files(&self) -> Vec<(String, u64)> {
        let mut out = Vec::new();
        for c in LogCategory::ALL {
            let p = self.current_dir.join(c.file_name());
            if let Ok(m) = fs::metadata(&p) {
                out.push((c.file_name().to_owned(), m.len()));
            }
        }
        out
    }

    /// Removes archived log files older than `retention_days`.
    ///
    /// # Errors
    /// Returns [`LogError::Io`] on traversal error.
    pub fn prune_archives(&self, retention_days: u64) -> Result<usize, LogError> {
        let cutoff = std::time::SystemTime::now()
            .checked_sub(std::time::Duration::from_secs(
                retention_days.max(7) * 86_400,
            ))
            .unwrap_or(std::time::UNIX_EPOCH);
        let mut removed = 0;
        if let Ok(entries) = fs::read_dir(&self.archive_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if let Ok(sub) = fs::read_dir(&p) {
                        for f in sub.flatten() {
                            let fp = f.path();
                            if fp.is_file() {
                                if let Ok(meta) = f.metadata() {
                                    if meta.modified().is_ok_and(|t| t < cutoff)
                                        && fs::remove_file(&fp).is_ok()
                                    {
                                        removed += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_categories_to_log_files() {
        assert_eq!(
            LogCategory::Authentication.file_name(),
            "authentication.log"
        );
        assert_eq!(LogCategory::Backup.file_name(), "backup.log");
    }

    #[test]
    fn redacts_sensitive_key_value_pairs() {
        let msg = "Login attempt user=admin password=SuperSecret123 ic_number=900101-14-1234 token:abc999";
        let redacted = redact_message(msg);
        assert!(redacted.contains("user=admin"));
        assert!(!redacted.contains("SuperSecret123"));
        assert!(!redacted.contains("900101-14-1234"));
        assert!(!redacted.contains("abc999"));
        assert!(redacted.contains("password=[REDACTED]"));
        assert!(redacted.contains("ic_number=[REDACTED]"));
        assert!(redacted.contains("token:[REDACTED]"));
    }

    #[test]
    fn writes_and_queries_logs_with_error_mirroring() {
        let root = std::env::temp_dir().join(format!("staycore_log_test_{}", std::process::id()));
        let logger = TextLogger::new(root.join("Current"), root.join("Archive")).expect("logger");
        logger.info(
            LogCategory::Authentication,
            "Login ok user_id=u1 password=hidden",
        );
        logger.error(
            LogCategory::Database,
            "Transaction failed code=SQLITE_CONSTRAINT",
        );
        let auth = logger
            .query(Some(LogCategory::Authentication), None, None, 50)
            .expect("query auth");
        assert_eq!(auth.len(), 1);
        assert!(!auth[0].line.contains("hidden"));
        let errs = logger
            .query(Some(LogCategory::Error), Some("ERROR"), None, 50)
            .expect("query error mirror");
        assert_eq!(errs.len(), 1);
        assert!(errs[0].line.contains("SQLITE_CONSTRAINT"));
        let _ = fs::remove_dir_all(root);
    }
}
