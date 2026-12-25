//! STAYCORE application service layer orchestrating domain rules, SQLite, security,
//! logging, backups, and reporting with mandatory backend RBAC & property-scope guards.

pub mod dto;
pub mod finance;
pub mod ops;
pub mod updater;

pub use staycore_config::{
    validate_github_repo, APP_DISPLAY_VERSION, APP_NAME, APP_VERSION, DEFAULT_CURRENCY_CODE,
    DEFAULT_GITHUB_REPO, DEFAULT_LANGUAGE,
};

use chrono::{Duration, Local, Utc};
use dto::{BootstrapStateDto, LoginResultDto, RoleDto, SetupResultDto, SystemHealthDto, UserDto};
use rusqlite::{params, OptionalExtension};
use staycore_backup::is_backup_overdue;
use staycore_config::{collect_environment_warnings, AppPaths, LocalPrefs};
use staycore_db::{new_id, now_utc_rfc3339, record_audit, Database};
use staycore_logging::{LogCategory, LogEntry, TextLogger};
use staycore_security::{
    generate_random_hex, generate_recovery_code, hash_password, sha256_hex, validate_password,
    validate_username, verify_password,
};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::Mutex;

/// Maximum consecutive failed logins before temporary lockout.
const MAX_FAILED_LOGINS: i64 = 5;

/// Temporary lockout duration in minutes.
const LOCKOUT_MINUTES: i64 = 15;

/// Default idle session timeout in minutes.
const SESSION_TIMEOUT_MINUTES: i64 = 30;

/// Errors returned by application services.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Authentication required or session expired.
    #[error("Authentication required: {0}")]
    Unauthorized(String),
    /// Missing permission or property scope access.
    #[error("Access denied: {0}")]
    Forbidden(String),
    /// Input validation failure.
    #[error("{0}")]
    Validation(String),
    /// Entity not found.
    #[error("Not found: {0}")]
    NotFound(String),
    /// Business conflict (e.g., booking overlap, EOD closed date).
    #[error("{0}")]
    Conflict(String),
    /// Internal/storage error.
    #[error("{0}")]
    Internal(String),
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::Internal(e.to_string())
    }
}

impl From<staycore_config::ConfigError> for AppError {
    fn from(e: staycore_config::ConfigError) -> Self {
        Self::Internal(e.to_string())
    }
}

impl From<staycore_logging::LogError> for AppError {
    fn from(e: staycore_logging::LogError) -> Self {
        Self::Internal(e.to_string())
    }
}

impl From<staycore_db::DbError> for AppError {
    fn from(e: staycore_db::DbError) -> Self {
        let msg = e.to_string();
        if msg.contains("ROOM_BOOKING_OVERLAP") || msg.contains("closed by End-of-Day") {
            return Self::Conflict(msg);
        }
        if msg.contains("UNIQUE constraint") {
            return Self::Conflict("Duplicate record violates unique constraint".to_owned());
        }
        match e {
            staycore_db::DbError::Conflict(m) => Self::Conflict(m),
            _ => Self::Internal(msg),
        }
    }
}

impl From<staycore_security::SecurityError> for AppError {
    fn from(e: staycore_security::SecurityError) -> Self {
        Self::Validation(e.to_string())
    }
}

impl From<staycore_domain::DomainError> for AppError {
    fn from(e: staycore_domain::DomainError) -> Self {
        Self::Validation(e.to_string())
    }
}

impl From<staycore_backup::BackupError> for AppError {
    fn from(e: staycore_backup::BackupError) -> Self {
        Self::Validation(e.to_string())
    }
}

impl From<staycore_report::ReportError> for AppError {
    fn from(e: staycore_report::ReportError) -> Self {
        Self::Internal(e.to_string())
    }
}

/// Active authenticated session context stored strictly in backend memory (hashed token key).
#[derive(Debug, Clone)]
pub(crate) struct ActiveSession {
    pub user_id: String,
    pub all_properties_access: bool,
    pub permissions: HashSet<String>,
    pub property_ids: HashSet<String>,
    pub last_active_utc: chrono::DateTime<Utc>,
}

/// Core application coordinator shared across Tauri IPC handlers.
pub struct StayCoreApp {
    /// Separated user-data directory structure.
    pub paths: AppPaths,
    /// SQLite database handle.
    pub db: Database,
    /// Text-based logging subsystem.
    pub logger: TextLogger,
    /// In-memory map of `sha256(session_token)` -> [`ActiveSession`].
    sessions: Mutex<HashMap<String, ActiveSession>>,
    /// Per-installation blind-index key for guest ID HMAC lookup (derived once & kept in `Configuration/`).
    hmac_key: [u8; 32],
}

impl StayCoreApp {
    /// Boots STAYCORE against the default OS user-data directory (`%LOCALAPPDATA%\STAYCORE\`).
    ///
    /// # Errors
    /// Returns [`AppError`] if directory setup, logger init, or DB migration fails.
    pub fn boot_default() -> Result<Self, AppError> {
        let paths = AppPaths::default_os_paths()?;
        Self::boot_with_paths(paths)
    }

    /// Boots STAYCORE against an explicit data root (used by tests & custom locations).
    ///
    /// # Errors
    /// Returns [`AppError`] on initialization failure.
    pub fn boot_with_paths(paths: AppPaths) -> Result<Self, AppError> {
        paths.ensure_dirs()?;
        let logger = TextLogger::new(
            paths.logs_current_dir.clone(),
            paths.logs_archive_dir.clone(),
        )?;
        logger.info(
            LogCategory::Application,
            &format!("Starting {APP_NAME} v{APP_VERSION}"),
        );
        let db = Database::open_and_migrate(
            &paths.database_file,
            &paths.pre_migration_dir,
            APP_VERSION,
        )?;
        let hmac_key = load_or_create_blind_index_key(&paths)?;
        Ok(Self {
            paths,
            db,
            logger,
            sessions: Mutex::new(HashMap::new()),
            hmac_key,
        })
    }

    /// Returns current local date (`YYYY-MM-DD`).
    #[must_use]
    pub fn today_local() -> String {
        Local::now().format("%Y-%m-%d").to_string()
    }

    /// Returns bootstrap state for UI startup (never leaks secrets or user list).
    ///
    /// # Errors
    /// Returns [`AppError`] on DB failure.
    pub fn bootstrap_state(&self, token: Option<&str>) -> Result<BootstrapStateDto, AppError> {
        let prefs = LocalPrefs::load(&self.paths.local_prefs_file()).unwrap_or_default();
        let setup_done: bool = self.db.with_conn(|c| {
            let v: i64 = c.query_row(
                "SELECT initial_setup_completed FROM schema_meta WHERE id = 1;",
                [],
                |r| r.get(0),
            )?;
            Ok(v == 1)
        })?;
        let (current_user, session_token) = match token {
            Some(tok) if !tok.is_empty() => match self.resolve_session_user(tok) {
                Ok(u) => (Some(u), Some(tok.to_owned())),
                Err(_) => (None, None),
            },
            _ => (None, None),
        };
        Ok(BootstrapStateDto {
            initial_setup_completed: setup_done,
            language: prefs.language,
            theme: prefs.theme,
            remembered_username: prefs.remembered_username,
            warnings: collect_environment_warnings(&self.paths),
            current_user,
            session_token,
        })
    }

    /// Saves display-only preferences (`language`, `theme`, optional `remembered_username`),
    /// preserving any configured update repository.
    ///
    /// # Errors
    /// Returns [`AppError`] on validation or I/O failure.
    pub fn save_ui_prefs(
        &self,
        language: &str,
        theme: &str,
        remembered_username: Option<String>,
    ) -> Result<(), AppError> {
        let lang = if language == "ms" { "ms" } else { "en" };
        let th = if theme == "dark" { "dark" } else { "light" };
        let mut prefs = LocalPrefs::load(&self.paths.local_prefs_file()).unwrap_or_default();
        prefs.language = lang.to_owned();
        prefs.theme = th.to_owned();
        prefs.remembered_username = remembered_username.filter(|u| !u.trim().is_empty());
        prefs.save(&self.paths.local_prefs_file())?;
        Ok(())
    }

    /// Returns the saved GitHub repository (`owner/repo`) for optional manual update checks.
    #[must_use]
    pub fn get_update_repo(&self) -> String {
        LocalPrefs::load(&self.paths.local_prefs_file())
            .ok()
            .and_then(|p| p.update_repo)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_GITHUB_REPO.to_owned())
    }

    /// Validates and saves the GitHub repository (`owner/repo`) used for manual update checks.
    ///
    /// # Errors
    /// Returns [`AppError::Validation`] if the repository slug is invalid.
    pub fn save_update_repo(&self, repo_input: &str) -> Result<String, AppError> {
        let trimmed = repo_input.trim();
        let mut prefs = LocalPrefs::load(&self.paths.local_prefs_file()).unwrap_or_default();
        if trimmed.is_empty() {
            prefs.update_repo = None;
            prefs.save(&self.paths.local_prefs_file())?;
            return Ok(String::new());
        }
        let normalized = validate_github_repo(trimmed).map_err(|m| AppError::Validation(m.to_owned()))?;
        prefs.update_repo = Some(normalized.clone());
        prefs.save(&self.paths.local_prefs_file())?;
        Ok(normalized)
    }

    /// Completes first-run Initial Setup (username + password only, NO email),
    /// creates the first Administrator, generates 6 one-time recovery codes, and locks setup.
    ///
    /// # Errors
    /// Returns [`AppError`] if setup was already completed or input violates policy.
    pub fn complete_initial_setup(
        &self,
        username: &str,
        display_name: &str,
        password: &str,
        confirm_password: &str,
    ) -> Result<SetupResultDto, AppError> {
        let uname = username.trim();
        validate_username(uname)?;
        validate_password(password)?;
        if password != confirm_password {
            return Err(AppError::Validation("Passwords do not match".to_owned()));
        }
        let dname = if display_name.trim().is_empty() {
            uname
        } else {
            display_name.trim()
        };
        let pw_hash = hash_password(password)?;
        let mut recovery_plain = Vec::with_capacity(6);
        let mut recovery_hashes = Vec::with_capacity(6);
        for _ in 0..6 {
            let code = generate_recovery_code()?;
            let chash = hash_password(&code)?;
            recovery_plain.push(code);
            recovery_hashes.push(chash);
        }

        let user_id = new_id();
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            let done: i64 = tx.query_row(
                "SELECT initial_setup_completed FROM schema_meta WHERE id = 1;",
                [],
                |r| r.get(0),
            )?;
            if done == 1 {
                return Err(staycore_db::DbError::Conflict(
                    "Initial setup is already completed and locked".to_owned(),
                ));
            }
            tx.execute(
                "INSERT INTO users (id, username, display_name, password_hash, is_active, all_properties_access, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1, 1, ?5, ?5);",
                params![user_id, uname, dname, pw_hash, now],
            )?;
            let admin_role_id: String = tx.query_row(
                "SELECT id FROM roles WHERE code = 'administrator';",
                [],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO user_roles (user_id, role_id) VALUES (?1, ?2);",
                params![user_id, admin_role_id],
            )?;
            for chash in &recovery_hashes {
                tx.execute(
                    "INSERT INTO recovery_codes (id, user_id, code_hash, created_at) VALUES (?1, ?2, ?3, ?4);",
                    params![new_id(), user_id, chash, now],
                )?;
            }
            tx.execute(
                "UPDATE schema_meta SET initial_setup_completed = 1, initial_setup_completed_at = ?1, updated_at = ?1 WHERE id = 1;",
                params![now],
            )?;
            record_audit(
                tx,
                None,
                Some(&user_id),
                "auth.initial_setup",
                "user",
                Some(&user_id),
                "Initial administrator account created and setup locked",
                None,
            )?;
            Ok(())
        })?;

        self.logger.info(
            LogCategory::Authentication,
            &format!("Initial setup completed user_id={user_id}"),
        );
        let (user, session_token) = self.create_session_for_user(&user_id)?;
        Ok(SetupResultDto {
            user,
            session_token,
            recovery_codes: recovery_plain,
        })
    }

    /// Authenticates a local user with Argon2id, failed-login tracking, and temporary lockout.
    ///
    /// # Errors
    /// Returns [`AppError::Unauthorized`] on invalid credentials or active lockout.
    pub fn login(
        &self,
        username: &str,
        password: &str,
        remember_username: bool,
    ) -> Result<LoginResultDto, AppError> {
        let uname = username.trim();
        let now = Utc::now();
        let now_str = now.to_rfc3339();

        let lookup = self.db.with_conn(|c| {
            c.query_row(
                "SELECT id, password_hash, is_active, failed_login_count, locked_until
                 FROM users WHERE username = ?1 COLLATE NOCASE;",
                params![uname],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(Into::into)
        })?;

        let Some((user_id, phc_hash, is_active, failed_count, locked_until)) = lookup else {
            let _ = self.record_login_history(None, uname, "invalid_credentials", &now_str);
            self.logger.warn(
                LogCategory::Authentication,
                "Login failed reason=invalid_credentials",
            );
            return Err(AppError::Unauthorized(
                "Invalid username or password".to_owned(),
            ));
        };

        if is_active != 1 {
            let _ = self.record_login_history(Some(&user_id), uname, "inactive", &now_str);
            return Err(AppError::Unauthorized("Account is deactivated".to_owned()));
        }

        if let Some(lock_str) = locked_until {
            if let Ok(lock_dt) = chrono::DateTime::parse_from_rfc3339(&lock_str) {
                if lock_dt.with_timezone(&Utc) > now {
                    let _ = self.record_login_history(Some(&user_id), uname, "locked", &now_str);
                    self.logger.warn(
                        LogCategory::Authentication,
                        &format!("Login blocked reason=locked user_id={user_id}"),
                    );
                    return Err(AppError::Unauthorized(
                        "Account temporarily locked due to repeated failed attempts".to_owned(),
                    ));
                }
            }
        }

        if !verify_password(password, &phc_hash) {
            let next_count = failed_count + 1;
            let lock_until = if next_count >= MAX_FAILED_LOGINS {
                Some((now + Duration::minutes(LOCKOUT_MINUTES)).to_rfc3339())
            } else {
                None
            };
            self.db.with_immediate_tx(|tx| {
                tx.execute(
                    "UPDATE users SET failed_login_count = ?1, locked_until = ?2, updated_at = ?3 WHERE id = ?4;",
                    params![next_count, lock_until, now_str, user_id],
                )?;
                Ok(())
            })?;
            let _ =
                self.record_login_history(Some(&user_id), uname, "invalid_credentials", &now_str);
            self.logger.warn(
                LogCategory::Authentication,
                &format!("Login failed reason=invalid_credentials user_id={user_id}"),
            );
            return Err(AppError::Unauthorized(
                "Invalid username or password".to_owned(),
            ));
        }

        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE users SET failed_login_count = 0, locked_until = NULL, last_login_at = ?1, updated_at = ?1 WHERE id = ?2;",
                params![now_str, user_id],
            )?;
            Ok(())
        })?;
        let _ = self.record_login_history(Some(&user_id), uname, "success", &now_str);

        if remember_username {
            let mut prefs = LocalPrefs::load(&self.paths.local_prefs_file()).unwrap_or_default();
            prefs.remembered_username = Some(uname.to_owned());
            let _ = prefs.save(&self.paths.local_prefs_file());
        } else if let Ok(mut prefs) = LocalPrefs::load(&self.paths.local_prefs_file()) {
            if prefs.remembered_username.is_some() {
                prefs.remembered_username = None;
                let _ = prefs.save(&self.paths.local_prefs_file());
            }
        }

        self.logger.info(
            LogCategory::Authentication,
            &format!("Login successful user_id={user_id}"),
        );
        let (user, session_token) = self.create_session_for_user(&user_id)?;
        Ok(LoginResultDto {
            user,
            session_token,
        })
    }

    /// Resets an administrator password using a valid one-time recovery code.
    /// Does NOT decrypt `.scbak` backups.
    ///
    /// # Errors
    /// Returns [`AppError`] on invalid code or weak password.
    pub fn reset_admin_with_recovery_code(
        &self,
        username: &str,
        recovery_code: &str,
        new_password: &str,
    ) -> Result<(), AppError> {
        validate_password(new_password)?;
        let code_norm = recovery_code.trim().to_ascii_uppercase();
        let new_hash = hash_password(new_password)?;
        let now = now_utc_rfc3339();

        let (user_id, candidates): (String, Vec<(String, String)>) = self.db.with_conn(|c| {
            let uid: String = c.query_row(
                "SELECT id FROM users WHERE username = ?1 COLLATE NOCASE AND is_active = 1;",
                params![username.trim()],
                |r| r.get(0),
            )?;
            let mut stmt = c.prepare(
                "SELECT id, code_hash FROM recovery_codes WHERE user_id = ?1 AND used_at IS NULL;",
            )?;
            let rows = stmt
                .query_map(params![uid], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok((uid, rows))
        })?;

        let matched = candidates
            .into_iter()
            .find(|(_, h)| verify_password(&code_norm, h));
        let Some((code_id, _)) = matched else {
            self.logger.warn(
                LogCategory::Security,
                &format!("Recovery code rejected user_id={user_id}"),
            );
            return Err(AppError::Unauthorized(
                "Invalid or already used recovery code".to_owned(),
            ));
        };

        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE recovery_codes SET used_at = ?1 WHERE id = ?2;",
                params![now, code_id],
            )?;
            tx.execute(
                "UPDATE users SET password_hash = ?1, failed_login_count = 0, locked_until = NULL, updated_at = ?2 WHERE id = ?3;",
                params![new_hash, now, user_id],
            )?;
            tx.execute(
                "INSERT INTO login_history (id, user_id, attempted_username, outcome, occurred_at) VALUES (?1, ?2, ?3, 'recovery_used', ?4);",
                params![new_id(), user_id, username.trim(), now],
            )?;
            record_audit(
                tx,
                None,
                Some(&user_id),
                "auth.recovery_used",
                "user",
                Some(&user_id),
                "Admin password reset via one-time recovery code",
                None,
            )?;
            Ok(())
        })?;

        self.clear_saved_login_credentials();
        self.logger.warn(
            LogCategory::Authentication,
            &format!("Admin password reset via recovery code user_id={user_id}"),
        );
        Ok(())
    }

    /// Saves login username & password encrypted with Windows DPAPI (`CurrentUser` scope)
    /// into `Configuration/saved_login.dpapi` — never stored as plaintext or logged.
    ///
    /// # Errors
    /// Returns [`AppError`] if OS credential protection is unavailable or fails.
    pub fn save_login_credentials(&self, username: &str, password: &str) -> Result<(), AppError> {
        let payload = serde_json::json!({
            "username": username.trim(),
            "password": password,
        })
        .to_string();
        let protected_b64 = dpapi_protect_base64(&encode_b64(payload.as_bytes()))?;
        fs::create_dir_all(&self.paths.configuration_dir)?;
        let path = self.paths.configuration_dir.join("saved_login.dpapi");
        fs::write(&path, protected_b64.as_bytes())?;
        Ok(())
    }

    /// Loads DPAPI-protected saved login credentials (current Windows user only).
    #[must_use]
    pub fn load_saved_login_credentials(&self) -> Option<(String, String)> {
        let path = self.paths.configuration_dir.join("saved_login.dpapi");
        let protected_b64 = fs::read_to_string(&path).ok()?;
        let plain_b64 = dpapi_unprotect_base64(protected_b64.trim()).ok()?;
        let plain_bytes = decode_b64(plain_b64.trim())?;
        let val: serde_json::Value = serde_json::from_slice(&plain_bytes).ok()?;
        let user = val.get("username")?.as_str()?.to_owned();
        let pass = val.get("password")?.as_str()?.to_owned();
        if user.is_empty() || pass.is_empty() {
            return None;
        }
        Some((user, pass))
    }

    /// Deletes any locally saved DPAPI login credentials.
    pub fn clear_saved_login_credentials(&self) {
        let path = self.paths.configuration_dir.join("saved_login.dpapi");
        let _ = fs::remove_file(&path);
    }

    /// Invalidates an active session token.
    pub fn logout(&self, token: &str) {
        let thash = sha256_hex(token.as_bytes());
        if let Ok(mut map) = self.sessions.lock() {
            if let Some(sess) = map.remove(&thash) {
                self.logger.info(
                    LogCategory::Authentication,
                    &format!("Logout user_id={}", sess.user_id),
                );
            }
        }
    }

    /// Lists roles available in the system.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_roles(&self, token: &str) -> Result<Vec<RoleDto>, AppError> {
        self.require_permission(token, "user:manage", None)?;
        Ok(self.db.with_conn(|c| {
            let mut stmt = c.prepare("SELECT id, code, name FROM roles ORDER BY code;")?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(RoleDto {
                        id: r.get(0)?,
                        code: r.get(1)?,
                        name: r.get(2)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?)
    }

    /// Lists all users (for Administrators).
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_users(&self, token: &str) -> Result<Vec<UserDto>, AppError> {
        self.require_permission(token, "user:manage", None)?;
        let ids: Vec<String> = self.db.with_conn(|c| {
            let mut stmt = c.prepare("SELECT id FROM users ORDER BY username;")?;
            let rows = stmt
                .query_map([], |r| r.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?;
        let mut out = Vec::new();
        for id in ids {
            out.push(self.load_user_dto(&id)?);
        }
        Ok(out)
    }

    /// Creates a new local staff user with role & property scoping.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or duplicate username failure.
    pub fn create_user(
        &self,
        token: &str,
        username: &str,
        display_name: &str,
        password: &str,
        role_code: &str,
        all_properties_access: bool,
        property_ids: &[String],
    ) -> Result<UserDto, AppError> {
        let actor = self.require_permission(token, "user:manage", None)?;
        let uname = username.trim();
        validate_username(uname)?;
        validate_password(password)?;
        let pw_hash = hash_password(password)?;
        let uid = new_id();
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            let role_id: String = tx.query_row(
                "SELECT id FROM roles WHERE code = ?1;",
                params![role_code],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO users (id, username, display_name, password_hash, is_active, all_properties_access, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?6);",
                params![uid, uname, display_name.trim(), pw_hash, i64::from(all_properties_access), now],
            )?;
            tx.execute(
                "INSERT INTO user_roles (user_id, role_id) VALUES (?1, ?2);",
                params![uid, role_id],
            )?;
            if !all_properties_access {
                for pid in property_ids {
                    tx.execute(
                        "INSERT OR IGNORE INTO user_property_access (user_id, property_id) VALUES (?1, ?2);",
                        params![uid, pid],
                    )?;
                }
            }
            let pretty_role = match role_code {
                "admin" | "administrator" => "Administrator",
                "manager" => "Manager",
                "front_desk" => "Front Desk",
                "housekeeping" => "Housekeeping",
                "cashier" => "Cashier",
                "accountant" => "Accountant",
                "maintenance" => "Maintenance",
                "auditor" => "Auditor",
                other => other,
            };
            record_audit(
                tx,
                None,
                Some(&actor.user_id),
                "user.create",
                "user",
                Some(&uid),
                &format!("Created staff account ({pretty_role})"),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Authentication,
            &format!("User created user_id={uid} by={}", actor.user_id),
        );
        self.load_user_dto(&uid)
    }

    /// Queries redacted text logs for the Log Explorer UI (`system:view_logs`).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or read failure.
    pub fn query_logs(
        &self,
        token: &str,
        category: Option<&str>,
        severity: Option<&str>,
        search: Option<&str>,
        limit: usize,
    ) -> Result<Vec<LogEntry>, AppError> {
        self.require_permission(token, "system:view_logs", None)?;
        let cat = match category {
            Some(c) if !c.is_empty() && c != "all" => Some(LogCategory::from_name(c)?),
            _ => None,
        };
        Ok(self.logger.query(cat, severity, search, limit)?)
    }

    /// Returns system health diagnostics (DB integrity, disk path warnings, backup age, logs).
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn system_health(&self, token: &str) -> Result<SystemHealthDto, AppError> {
        self.require_authenticated(token)?;
        let db_integrity = self.db.integrity_check()?;
        let schema_version = self.db.schema_version()?;
        let db_size_bytes = fs::metadata(&self.paths.database_file).map_or(0, |m| m.len());
        let last_backup_at: Option<String> = self.db.with_conn(|c| {
            c.query_row(
                "SELECT MAX(created_at) FROM backup_history WHERE status = 'verified' AND backup_type IN ('manual', 'automatic');",
                [],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let backup_overdue = is_backup_overdue(last_backup_at.as_deref(), 24);
        Ok(SystemHealthDto {
            app_version: APP_VERSION.to_owned(),
            schema_version,
            db_integrity,
            data_root: self.paths.root.to_string_lossy().into_owned(),
            db_size_bytes,
            warnings: collect_environment_warnings(&self.paths),
            last_backup_at,
            backup_overdue,
            log_files: self.logger.list_files(),
        })
    }

    pub(crate) fn hmac_key(&self) -> &[u8; 32] {
        &self.hmac_key
    }

    pub(crate) fn require_authenticated(&self, token: &str) -> Result<ActiveSession, AppError> {
        let thash = sha256_hex(token.as_bytes());
        let mut map = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".to_owned()))?;
        let Some(sess) = map.get_mut(&thash) else {
            return Err(AppError::Unauthorized(
                "Session invalid or expired".to_owned(),
            ));
        };
        let now = Utc::now();
        if now.signed_duration_since(sess.last_active_utc)
            > Duration::minutes(SESSION_TIMEOUT_MINUTES)
        {
            map.remove(&thash);
            return Err(AppError::Unauthorized("Session timed out".to_owned()));
        }
        sess.last_active_utc = now;
        Ok(sess.clone())
    }

    pub(crate) fn require_permission(
        &self,
        token: &str,
        permission: &str,
        property_id: Option<&str>,
    ) -> Result<ActiveSession, AppError> {
        let sess = self.require_authenticated(token)?;
        if !sess.permissions.contains(permission) {
            self.logger.warn(
                LogCategory::Security,
                &format!(
                    "RBAC denied user_id={} permission={permission}",
                    sess.user_id
                ),
            );
            return Err(AppError::Forbidden(format!(
                "Missing permission: {permission}"
            )));
        }
        if let Some(pid) = property_id {
            if !sess.all_properties_access && !sess.property_ids.contains(pid) {
                self.logger.warn(
                    LogCategory::Security,
                    &format!(
                        "Property scope denied user_id={} property_id={pid}",
                        sess.user_id
                    ),
                );
                return Err(AppError::Forbidden("No access to this property".to_owned()));
            }
        }
        Ok(sess)
    }

    fn resolve_session_user(&self, token: &str) -> Result<UserDto, AppError> {
        let sess = self.require_authenticated(token)?;
        self.load_user_dto(&sess.user_id)
    }

    fn create_session_for_user(&self, user_id: &str) -> Result<(UserDto, String), AppError> {
        let dto = self.load_user_dto(user_id)?;
        let token = generate_random_hex(32)?;
        let thash = sha256_hex(token.as_bytes());
        let sess = ActiveSession {
            user_id: dto.id.clone(),
            all_properties_access: dto.all_properties_access,
            permissions: dto.permissions.iter().cloned().collect(),
            property_ids: dto.property_ids.iter().cloned().collect(),
            last_active_utc: Utc::now(),
        };
        let mut map = self
            .sessions
            .lock()
            .map_err(|_| AppError::Internal("Session lock error".to_owned()))?;
        map.insert(thash, sess);
        Ok((dto, token))
    }

    fn load_user_dto(&self, user_id: &str) -> Result<UserDto, AppError> {
        self.db
            .with_conn(|c| {
                let (id, username, display_name, is_active, all_props): (
                    String,
                    String,
                    String,
                    i64,
                    i64,
                ) = c.query_row(
                    "SELECT id, username, display_name, is_active, all_properties_access FROM users WHERE id = ?1;",
                    params![user_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )?;
                let mut rstmt = c.prepare(
                    "SELECT r.code FROM roles r JOIN user_roles ur ON ur.role_id = r.id WHERE ur.user_id = ?1 ORDER BY r.code;",
                )?;
                let roles = rstmt
                    .query_map(params![user_id], |r| r.get(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                let mut pstmt = c.prepare(
                    "SELECT DISTINCT p.code
                     FROM permissions p
                     JOIN role_permissions rp ON rp.permission_id = p.id
                     JOIN user_roles ur ON ur.role_id = rp.role_id
                     WHERE ur.user_id = ?1
                     ORDER BY p.code;",
                )?;
                let permissions = pstmt
                    .query_map(params![user_id], |r| r.get(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                let mut astmt = c.prepare(
                    "SELECT property_id FROM user_property_access WHERE user_id = ?1;",
                )?;
                let property_ids = astmt
                    .query_map(params![user_id], |r| r.get(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(UserDto {
                    id,
                    username,
                    display_name,
                    is_active: is_active == 1,
                    all_properties_access: all_props == 1,
                    roles,
                    permissions,
                    property_ids,
                })
            })
            .map_err(Into::into)
    }

    fn record_login_history(
        &self,
        user_id: Option<&str>,
        username: &str,
        outcome: &str,
        now_str: &str,
    ) -> Result<(), AppError> {
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO login_history (id, user_id, attempted_username, outcome, occurred_at) VALUES (?1, ?2, ?3, ?4, ?5);",
                params![new_id(), user_id, username, outcome, now_str],
            )?;
            Ok(())
        })?;
        Ok(())
    }
}

fn load_or_create_blind_index_key(paths: &AppPaths) -> Result<[u8; 32], AppError> {
    let key_file = paths.configuration_dir.join("guest_index.key");
    if key_file.is_file() {
        let bytes = fs::read(&key_file)?;
        if bytes.len() == 32 {
            let mut key = [0u8; 32];
            key.copy_from_slice(&bytes);
            return Ok(key);
        }
    }
    let mut key = [0u8; 32];
    staycore_security::fill_random_bytes(&mut key)?;
    fs::write(&key_file, key)?;
    Ok(key)
}

fn dpapi_run(input_b64: &str, script: &str) -> Result<String, AppError> {
    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};

        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
            .spawn()
            .map_err(|e| AppError::Internal(format!("Credential protection failed: {e}")))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(input_b64.as_bytes())?;
        }
        let out = child.wait_with_output()?;
        if !out.status.success() {
            return Err(AppError::Internal(
                "Windows credential protection could not process saved login.".to_owned(),
            ));
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() {
            return Err(AppError::Internal(
                "Empty response from Windows credential protection.".to_owned(),
            ));
        }
        Ok(s)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = input_b64;
        let _ = script;
        Err(AppError::Internal(
            "Saved login requires Windows DPAPI.".to_owned(),
        ))
    }
}

fn dpapi_protect_base64(plain_b64: &str) -> Result<String, AppError> {
    dpapi_run(
        plain_b64,
        "Add-Type -AssemblyName System.Security; \
         $raw=[Convert]::FromBase64String([Console]::In.ReadToEnd().Trim()); \
         $e=[Security.Cryptography.ProtectedData]::Protect($raw,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser); \
         [Convert]::ToBase64String($e)",
    )
}

fn dpapi_unprotect_base64(cipher_b64: &str) -> Result<String, AppError> {
    dpapi_run(
        cipher_b64,
        "Add-Type -AssemblyName System.Security; \
         $e=[Convert]::FromBase64String([Console]::In.ReadToEnd().Trim()); \
         $d=[Security.Cryptography.ProtectedData]::Unprotect($e,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser); \
         [Convert]::ToBase64String($d)",
    )
}

fn encode_b64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = usize::from(chunk[0]);
        let b1 = usize::from(*chunk.get(1).unwrap_or(&0));
        let b2 = usize::from(*chunk.get(2).unwrap_or(&0));
        out.push(char::from(T[b0 >> 2]));
        out.push(char::from(T[((b0 & 0x03) << 4) | (b1 >> 4)]));
        if chunk.len() > 1 {
            out.push(char::from(T[((b1 & 0x0F) << 2) | (b2 >> 6)]));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(T[b2 & 0x3F]));
        } else {
            out.push('=');
        }
    }
    out
}

fn decode_b64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some(u32::from(b - b'A')),
            b'a'..=b'z' => Some(u32::from(b - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(b - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !clean.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for chunk in clean.chunks(4) {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let c = if chunk[2] == b'=' {
            None
        } else {
            Some(val(chunk[2])?)
        };
        let d = if chunk[3] == b'=' {
            None
        } else {
            Some(val(chunk[3])?)
        };
        let n = (a << 18) | (b << 12) | (c.unwrap_or(0) << 6) | d.unwrap_or(0);
        out.push(u8::try_from((n >> 16) & 0xFF).ok()?);
        if c.is_some() {
            out.push(u8::try_from((n >> 8) & 0xFF).ok()?);
        }
        if d.is_some() {
            out.push(u8::try_from(n & 0xFF).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod dpapi_tests {
    use super::*;

    #[test]
    fn saved_login_dpapi_roundtrip_without_plaintext() {
        let root = std::env::temp_dir().join(format!("staycore_dpapi_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let app = StayCoreApp::boot_with_paths(AppPaths::from_root(root.clone())).expect("boot");

        #[cfg(target_os = "windows")]
        {
            app.save_login_credentials("admin", "MySecret!Pass 99")
                .expect("save dpapi");
            let saved_file = app.paths.configuration_dir.join("saved_login.dpapi");
            let raw = fs::read_to_string(&saved_file).expect("read dpapi file");
            assert!(!raw.contains("MySecret!Pass 99"));
            assert!(!raw.contains("admin"));
            let loaded = app.load_saved_login_credentials().expect("load dpapi");
            assert_eq!(loaded.0, "admin");
            assert_eq!(loaded.1, "MySecret!Pass 99");
            app.clear_saved_login_credentials();
            assert!(app.load_saved_login_credentials().is_none());
        }

        let _ = fs::remove_dir_all(root);
    }
}
