//! SQLite persistence layer, PRAGMA hardening, versioned migrations, consistent snapshots,
//! and atomic sequence generation for STAYCORE.

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use staycore_domain::{all_permissions, default_permissions_for_role, default_roles};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use uuid::Uuid;

/// Current target SQLite schema version defined in `docs/DATABASE.md`.
pub const TARGET_SCHEMA_VERSION: u32 = 4;

const MIGRATION_0001: &str = include_str!("../migrations/0001_initial_schema.sql");
const MIGRATION_0002: &str = include_str!("../migrations/0002_property_fax_website.sql");
const MIGRATION_0003: &str = include_str!("../migrations/0003_guest_profile_details.sql");
const MIGRATION_0004: &str = include_str!("../migrations/0004_room_details.sql");

/// Database layer errors.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// Underlying SQLite error.
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Filesystem error (e.g. snapshot directory).
    #[error("Database I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Integrity check failed.
    #[error("Database integrity check failed: {0}")]
    Integrity(String),
    /// Lock poisoned.
    #[error("Database lock unavailable")]
    Lock,
    /// Business/conflict constraint error.
    #[error("{0}")]
    Conflict(String),
}

/// Generates a time-ordered UUIDv7 string ID.
#[must_use]
pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

/// Returns current UTC timestamp formatted as RFC 3339.
#[must_use]
pub fn now_utc_rfc3339() -> String {
    Utc::now().to_rfc3339()
}

/// Thread-safe standalone SQLite database handle.
pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    /// Opens (or creates) `db_path`, applies hardened SQLite PRAGMAs, creates a
    /// pre-migration snapshot when upgrading an existing database, and runs pending migrations.
    ///
    /// # Errors
    /// Returns [`DbError`] if opening, integrity checks, snapshot, or migration fails.
    pub fn open_and_migrate(
        db_path: &Path,
        pre_migration_dir: &Path,
        app_version: &str,
    ) -> Result<Self, DbError> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::create_dir_all(pre_migration_dir)?;
        let existed = db_path.exists() && fs::metadata(db_path).is_ok_and(|m| m.len() > 0);
        let mut conn = Connection::open(db_path)?;
        apply_pragmas(&conn)?;
        let current_ver = current_schema_version(&conn)?;
        if existed && current_ver < TARGET_SCHEMA_VERSION {
            let check = quick_check_conn(&conn)?;
            if check != "ok" {
                return Err(DbError::Integrity(check));
            }
            let ts = Utc::now().format("%Y%m%d_%H%M%S");
            let snap = pre_migration_dir.join(format!(
                "staycore_pre_mig_{current_ver}_to_{TARGET_SCHEMA_VERSION}_{ts}.db"
            ));
            snapshot_conn(&conn, &snap)?;
        }
        run_migrations(&mut conn, app_version)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Opens an in-memory database migrated to the latest schema (for unit/integration tests).
    ///
    /// # Errors
    /// Returns [`DbError`] on SQLite or migration failure.
    pub fn open_in_memory() -> Result<Self, DbError> {
        let mut conn = Connection::open_in_memory()?;
        apply_pragmas(&conn)?;
        run_migrations(&mut conn, "0.1.0-test")?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Executes a read closure against the locked SQLite connection.
    ///
    /// # Errors
    /// Returns [`DbError::Lock`] if mutex is poisoned, or the closure error.
    pub fn with_conn<T, F>(&self, f: F) -> Result<T, DbError>
    where
        F: FnOnce(&Connection) -> Result<T, DbError>,
    {
        let guard = self.conn.lock().map_err(|_| DbError::Lock)?;
        f(&guard)
    }

    /// Executes a write closure inside a `BEGIN IMMEDIATE` transaction with automatic rollback.
    ///
    /// # Errors
    /// Returns [`DbError`] if transaction start, closure, or commit fails.
    pub fn with_immediate_tx<T, F>(&self, f: F) -> Result<T, DbError>
    where
        F: FnOnce(&Transaction<'_>) -> Result<T, DbError>,
    {
        let mut guard = self.conn.lock().map_err(|_| DbError::Lock)?;
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let res = f(&tx)?;
        tx.commit()?;
        Ok(res)
    }

    /// Takes a consistent SQLite snapshot using `VACUUM INTO` and verifies it passes `quick_check`.
    ///
    /// # Errors
    /// Returns [`DbError`] if snapshot creation or verification fails.
    pub fn snapshot_to(&self, dest: &Path) -> Result<(), DbError> {
        let guard = self.conn.lock().map_err(|_| DbError::Lock)?;
        snapshot_conn(&guard, dest)
    }

    /// Runs `PRAGMA integrity_check` and returns `"ok"` or error description.
    ///
    /// # Errors
    /// Returns [`DbError`] on SQLite error.
    pub fn integrity_check(&self) -> Result<String, DbError> {
        self.with_conn(integrity_check_conn)
    }

    /// Returns the applied schema version.
    ///
    /// # Errors
    /// Returns [`DbError`] on SQLite error.
    pub fn schema_version(&self) -> Result<u32, DbError> {
        self.with_conn(current_schema_version)
    }
}

/// Applies mandatory SQLite PRAGMAs on every connection.
///
/// # Errors
/// Returns [`DbError::Sqlite`] if any PRAGMA fails.
pub fn apply_pragmas(conn: &Connection) -> Result<(), DbError> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA busy_timeout = 5000;
         PRAGMA temp_store = MEMORY;
         PRAGMA secure_delete = ON;",
    )?;
    Ok(())
}

/// Runs `PRAGMA quick_check` on a connection.
///
/// # Errors
/// Returns [`DbError::Sqlite`] on query failure.
pub fn quick_check_conn(conn: &Connection) -> Result<String, DbError> {
    Ok(conn.query_row("PRAGMA quick_check;", [], |r| r.get::<_, String>(0))?)
}

/// Runs full `PRAGMA integrity_check` on a connection.
///
/// # Errors
/// Returns [`DbError::Sqlite`] on query failure.
pub fn integrity_check_conn(conn: &Connection) -> Result<String, DbError> {
    Ok(conn.query_row("PRAGMA integrity_check;", [], |r| r.get::<_, String>(0))?)
}

/// Takes a consistent snapshot via `VACUUM INTO` (removing any stale destination first).
///
/// # Errors
/// Returns [`DbError`] if `VACUUM INTO` or verification fails.
pub fn snapshot_conn(conn: &Connection, dest: &Path) -> Result<(), DbError> {
    if dest.exists() {
        fs::remove_file(dest)?;
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let path_str = dest.to_string_lossy();
    let escaped = path_str.replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{escaped}';"))?;
    let verify_conn = Connection::open(dest)?;
    let status = quick_check_conn(&verify_conn)?;
    if status != "ok" {
        return Err(DbError::Integrity(status));
    }
    Ok(())
}

/// Reads the highest applied migration version (`0` if `schema_migrations` does not exist yet).
///
/// # Errors
/// Returns [`DbError::Sqlite`] on query failure.
pub fn current_schema_version(conn: &Connection) -> Result<u32, DbError> {
    let exists: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master WHERE type='table' AND name='schema_migrations';",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Ok(0);
    }
    let ver: Option<u32> =
        conn.query_row("SELECT MAX(version) FROM schema_migrations;", [], |r| {
            r.get(0)
        })?;
    Ok(ver.unwrap_or(0))
}

fn run_migrations(conn: &mut Connection, app_version: &str) -> Result<(), DbError> {
    let ver = current_schema_version(conn)?;
    if ver < 1 {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(MIGRATION_0001)?;
        let now = now_utc_rfc3339();
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (1, 'initial_schema', ?1);",
            params![now],
        )?;
        seed_initial_data(&tx, app_version, &now)?;
        tx.commit()?;
    }
    if ver < 2 {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(MIGRATION_0002)?;
        let now = now_utc_rfc3339();
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (2, 'property_fax_website', ?1);",
            params![now],
        )?;
        tx.commit()?;
    }
    if ver < 3 {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(MIGRATION_0003)?;
        let now = now_utc_rfc3339();
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (3, 'guest_profile_details', ?1);",
            params![now],
        )?;
        tx.commit()?;
    }
    if ver < 4 {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(MIGRATION_0004)?;
        let now = now_utc_rfc3339();
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at) VALUES (4, 'room_details', ?1);",
            params![now],
        )?;
        tx.commit()?;
    }
    Ok(())
}

fn seed_initial_data(tx: &Transaction<'_>, app_version: &str, now: &str) -> Result<(), DbError> {
    tx.execute(
        "INSERT OR IGNORE INTO schema_meta
         (id, installation_id, app_version, initial_setup_completed, default_language, default_currency_code, guest_doc_storage_enabled, created_at, updated_at)
         VALUES (1, ?1, ?2, 0, 'en', 'MYR', 0, ?3, ?3);",
        params![new_id(), app_version, now],
    )?;

    let currencies = [
        ("MYR", "Malaysian Ringgit", "RM", 2),
        ("USD", "US Dollar", "$", 2),
        ("SGD", "Singapore Dollar", "S$", 2),
        ("EUR", "Euro", "EUR", 2),
        ("GBP", "British Pound", "GBP", 2),
        ("JPY", "Japanese Yen", "JPY", 0),
        ("THB", "Thai Baht", "THB", 2),
        ("IDR", "Indonesian Rupiah", "Rp", 2),
        ("AUD", "Australian Dollar", "A$", 2),
        ("CNY", "Chinese Yuan", "CNY", 2),
    ];
    for (code, name, symbol, exp) in currencies {
        tx.execute(
            "INSERT OR IGNORE INTO currencies (code, name, symbol, minor_unit_exponent, is_active) VALUES (?1, ?2, ?3, ?4, 1);",
            params![code, name, symbol, exp],
        )?;
    }

    for (code, module, desc) in all_permissions() {
        tx.execute(
            "INSERT OR IGNORE INTO permissions (id, code, module, description) VALUES (?1, ?2, ?3, ?4);",
            params![new_id(), code, module, desc],
        )?;
    }

    for (code, name) in default_roles() {
        let role_id = new_id();
        tx.execute(
            "INSERT OR IGNORE INTO roles (id, code, name, is_system, created_at) VALUES (?1, ?2, ?3, 1, ?4);",
            params![role_id, code, name, now],
        )?;
        let actual_role_id: String = tx.query_row(
            "SELECT id FROM roles WHERE code = ?1;",
            params![code],
            |r| r.get(0),
        )?;
        for perm_code in default_permissions_for_role(code) {
            tx.execute(
                "INSERT OR IGNORE INTO role_permissions (role_id, permission_id)
                 SELECT ?1, id FROM permissions WHERE code = ?2;",
                params![actual_role_id, perm_code],
            )?;
        }
    }

    let expense_cats = [
        ("Utilities", "utility"),
        ("Maintenance & Repairs", "maintenance"),
        ("Supplies & Amenities", "supplier"),
        ("Petty Cash", "petty_cash"),
        ("Operating Expenses", "operating"),
        ("Other", "other"),
    ];
    for (name, ctype) in expense_cats {
        tx.execute(
            "INSERT INTO expense_categories (id, property_id, name, category_type, is_active)
             VALUES (?1, NULL, ?2, ?3, 1);",
            params![new_id(), name, ctype],
        )?;
    }

    let default_settings = [
        ("backup.schedule_time", r#""23:00""#),
        ("backup.retention_daily", "7"),
        ("backup.retention_weekly", "4"),
        ("backup.retention_monthly", "12"),
        ("backup.remind_on_close", "true"),
        ("auth.session_timeout_min", "30"),
        ("auth.max_failed_attempts", "5"),
        ("reports.occupancy_exclude_oos", "true"),
    ];
    for (k, v) in default_settings {
        tx.execute(
            "INSERT OR IGNORE INTO app_settings (key, value_json, updated_at) VALUES (?1, ?2, ?3);",
            params![k, v, now],
        )?;
    }
    Ok(())
}

/// Allocates the next sequential document number inside an active transaction.
///
/// # Errors
/// Returns [`DbError::Sqlite`] on failure.
pub fn next_document_number(
    tx: &Transaction<'_>,
    property_id: &str,
    doc_type: &str,
    prefix: &str,
    period_key: &str,
) -> Result<String, DbError> {
    tx.execute(
        "INSERT INTO document_sequences (property_id, doc_type, period_key, last_number)
         VALUES (?1, ?2, ?3, 1)
         ON CONFLICT(property_id, doc_type, period_key)
         DO UPDATE SET last_number = last_number + 1;",
        params![property_id, doc_type, period_key],
    )?;
    let num: i64 = tx.query_row(
        "SELECT last_number FROM document_sequences WHERE property_id=?1 AND doc_type=?2 AND period_key=?3;",
        params![property_id, doc_type, period_key],
        |r| r.get(0),
    )?;
    Ok(format!("{prefix}-{period_key}-{num:05}"))
}

/// Writes an append-only audit event inside an active transaction.
///
/// # Errors
/// Returns [`DbError::Sqlite`] on failure.
pub fn record_audit(
    tx: &Transaction<'_>,
    property_id: Option<&str>,
    actor_user_id: Option<&str>,
    action: &str,
    entity_type: &str,
    entity_id: Option<&str>,
    summary: &str,
    metadata_json: Option<&str>,
) -> Result<(), DbError> {
    tx.execute(
        "INSERT INTO audit_events (id, property_id, actor_user_id, action, entity_type, entity_id, summary, metadata_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9);",
        params![
            new_id(),
            property_id,
            actor_user_id,
            action,
            entity_type,
            entity_id,
            summary,
            metadata_json,
            now_utc_rfc3339()
        ],
    )?;
    Ok(())
}

/// Verifies whether a business date has been locked by End-of-Day Closing.
///
/// # Errors
/// Returns [`DbError::Conflict`] if the date is already closed.
pub fn ensure_business_date_open(
    tx: &Transaction<'_>,
    property_id: &str,
    business_date: &str,
) -> Result<(), DbError> {
    let closed: Option<String> = tx
        .query_row(
            "SELECT id FROM eod_closings WHERE property_id = ?1 AND business_date = ?2;",
            params![property_id, business_date],
            |r| r.get(0),
        )
        .optional()?;
    if closed.is_some() {
        return Err(DbError::Conflict(format!(
            "Business date {business_date} is closed by End-of-Day Closing. Record an auditable adjustment instead."
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_and_seeds_in_memory_db() {
        let db = Database::open_in_memory().expect("open_in_memory");
        assert_eq!(db.schema_version().unwrap(), TARGET_SCHEMA_VERSION);
        assert_eq!(db.integrity_check().unwrap(), "ok");
        db.with_conn(|c| {
            let role_count: i64 = c.query_row("SELECT COUNT(*) FROM roles;", [], |r| r.get(0))?;
            assert_eq!(role_count, 6);
            let cur_count: i64 =
                c.query_row("SELECT COUNT(*) FROM currencies;", [], |r| r.get(0))?;
            assert!(cur_count >= 5);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn anti_overlap_trigger_blocks_overlap_and_allows_back_to_back() {
        let db = Database::open_in_memory().unwrap();
        let now = now_utc_rfc3339();
        let prop = new_id();
        let rt = new_id();
        let room = new_id();
        let guest = new_id();
        let user = new_id();
        let res1 = new_id();
        let res2 = new_id();
        let res3 = new_id();

        db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO users (id, username, display_name, password_hash, all_properties_access, created_at, updated_at)
                 VALUES (?1, 'admin', 'Admin', 'hash', 1, ?2, ?2);",
                params![user, now],
            )?;
            tx.execute(
                "INSERT INTO properties (id, code, name, property_type, currency_code, created_at, updated_at)
                 VALUES (?1, 'P1', 'StayCore HQ', 'hotel', 'MYR', ?2, ?2);",
                params![prop, now],
            )?;
            tx.execute(
                "INSERT INTO room_types (id, property_id, code, name, max_adults, base_rate_minor)
                 VALUES (?1, ?2, 'DLX', 'Deluxe', 2, 15000);",
                params![rt, prop],
            )?;
            tx.execute(
                "INSERT INTO rooms (id, property_id, room_type_id, room_number, created_at, updated_at)
                 VALUES (?1, ?2, ?3, '101', ?4, ?4);",
                params![room, prop, rt, now],
            )?;
            tx.execute(
                "INSERT INTO guests (id, guest_code, full_name, normalized_name, created_at, updated_at)
                 VALUES (?1, 'GST-0001', 'Ali Bin Abu', 'ali bin abu', ?2, ?2);",
                params![guest, now],
            )?;
            for (rid, rno, ci, co) in [
                (&res1, "RES-1", "2026-12-01", "2026-12-03"),
                (&res2, "RES-2", "2026-12-03", "2026-12-05"),
                (&res3, "RES-3", "2026-12-02", "2026-12-04"),
            ] {
                tx.execute(
                    "INSERT INTO reservations (id, property_id, reservation_no, primary_guest_id, status, check_in_date, check_out_date, currency_code, created_by, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 'confirmed', ?5, ?6, 'MYR', ?7, ?8, ?8);",
                    params![rid, prop, rno, guest, ci, co, user, now],
                )?;
            }
            // Stay 1: Dec 1 - Dec 3
            tx.execute(
                "INSERT INTO reservation_rooms (id, property_id, reservation_id, room_id, room_type_id, check_in_date, check_out_date, segment_status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, '2026-12-01', '2026-12-03', 'active', ?6, ?6);",
                params![new_id(), prop, res1, room, rt, now],
            )?;
            // Stay 2 back-to-back: Dec 3 - Dec 5 (MUST succeed)
            tx.execute(
                "INSERT INTO reservation_rooms (id, property_id, reservation_id, room_id, room_type_id, check_in_date, check_out_date, segment_status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, '2026-12-03', '2026-12-05', 'active', ?6, ?6);",
                params![new_id(), prop, res2, room, rt, now],
            )?;
            Ok(())
        })
        .unwrap();

        // Stay 3 overlapping: Dec 2 - Dec 4 (MUST fail with ROOM_BOOKING_OVERLAP)
        let err = db
            .with_immediate_tx(|tx| {
                tx.execute(
                    "INSERT INTO reservation_rooms (id, property_id, reservation_id, room_id, room_type_id, check_in_date, check_out_date, segment_status, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, '2026-12-02', '2026-12-04', 'active', ?6, ?6);",
                    params![new_id(), prop, res3, room, rt, now],
                )?;
                Ok(())
            })
            .expect_err("overlap must be blocked");
        assert!(err.to_string().contains("ROOM_BOOKING_OVERLAP"));
    }

    #[test]
    fn creates_disk_db_and_verified_snapshot() {
        let root = std::env::temp_dir().join(format!("staycore_db_test_{}", std::process::id()));
        let db_path = root.join("staycore.db");
        let premig = root.join("PreMigration");
        let snap = root.join("snapshot.db");
        let db = Database::open_and_migrate(&db_path, &premig, "0.1.0").expect("open disk db");
        db.snapshot_to(&snap).expect("snapshot");
        assert!(snap.exists());
        let _ = fs::remove_dir_all(root);
    }
}
