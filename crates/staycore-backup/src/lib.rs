//! Encrypted `.scbak` backup & restore engine implementing `docs/BACKUP_FORMAT.md` v1.
//!
//! Enforces **Option B**: backup password is requested on every backup/restore
//! operation, never persisted, never logged, and never falls back to unencrypted output.

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use staycore_security::{
    aes256_gcm_decrypt, aes256_gcm_encrypt, derive_key_argon2id, fill_random_bytes, hex_encode,
    sha256_hex, validate_password, DEFAULT_BACKUP_ARGON2_ITERATIONS, DEFAULT_BACKUP_ARGON2_MEM_KIB,
    DEFAULT_BACKUP_ARGON2_PARALLELISM,
};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// Fixed 8-byte magic header prefix for `.scbak` v1 files.
pub const SCBAK_MAGIC: [u8; 8] = *b"SCBAK\x00\x00\x01";

/// Fixed binary header size in bytes (authenticated as AEAD AAD).
pub const SCBAK_HEADER_LEN: usize = 100;

/// Format version for `.scbak` v1.
pub const SCBAK_FORMAT_VERSION: u16 = 1;

/// Default plaintext chunk size (1 MiB).
pub const DEFAULT_CHUNK_SIZE: u32 = 1_048_576;

/// Hard maximum uncompressed payload limit (4 GiB default protection).
pub const MAX_UNCOMPRESSED_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Hard maximum entries inside one `.scbak` archive.
pub const MAX_ARCHIVE_ENTRIES: usize = 100_000;

/// Hard maximum `manifest.json` size (16 MiB).
pub const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;

/// Backup engine errors.
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    /// Filesystem I/O failure.
    #[error("Backup I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Serialization error.
    #[error("Manifest JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Password/security policy or decryption failure.
    #[error("{0}")]
    Security(String),
    /// Corrupt, truncated, or invalid `.scbak` header/payload.
    #[error("Invalid backup archive: {0}")]
    InvalidFormat(String),
    /// Size limit exceeded (decompression bomb guard).
    #[error("Backup exceeds safety limit: {0}")]
    LimitExceeded(String),
}

/// Entry metadata recorded inside `manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// Relative archive path using forward slashes.
    pub path: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// SHA-256 hex digest of the entry content.
    pub sha256: String,
}

/// Metadata stored inside the encrypted `.scbak` archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    /// Backup format version.
    pub format_version: u16,
    /// Backup type (`"manual"` or `"automatic"`).
    pub backup_type: String,
    /// Application version that created the backup.
    pub app_version: String,
    /// SQLite schema version inside the backup.
    pub schema_version: u32,
    /// Installation ID.
    pub installation_id: String,
    /// Creation timestamp (UTC RFC 3339).
    pub created_at_utc: String,
    /// Count of properties at backup time.
    pub property_count: u64,
    /// Included archive files and integrity hashes.
    pub entries: Vec<ManifestEntry>,
}

/// Summary returned after creating and verifying a `.scbak` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupResult {
    /// Final `.scbak` file name.
    pub file_name: String,
    /// Full destination path.
    pub file_path: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// SHA-256 hex digest of the entire `.scbak` file.
    pub sha256_file: String,
    /// Creation timestamp (UTC RFC 3339).
    pub created_at_utc: String,
}

/// Result of authenticating, decrypting, and extracting a `.scbak` file into staging.
#[derive(Debug, Clone)]
pub struct RestoredPayload {
    /// Decrypted and verified manifest.
    pub manifest: BackupManifest,
    /// Staging directory containing validated extracted files.
    pub staging_dir: PathBuf,
    /// Full path to extracted SQLite snapshot (`database/staycore.db`).
    pub database_snapshot: PathBuf,
}

/// Binary `.scbak` v1 header (100 bytes big-endian).
#[derive(Debug, Clone)]
pub struct ScbakHeader {
    /// Argon2id memory in KiB.
    pub mem_kib: u32,
    /// Argon2id iterations.
    pub iterations: u32,
    /// Argon2id parallelism.
    pub parallelism: u32,
    /// Plaintext chunk size in bytes.
    pub chunk_size: u32,
    /// Unique 32-byte random salt per backup.
    pub salt: [u8; 32],
    /// Unique 8-byte random nonce prefix per backup.
    pub nonce_prefix: [u8; 8],
    /// Number of encrypted chunks.
    pub total_chunks: u64,
    /// Total compressed payload length before encryption.
    pub compressed_total_len: u64,
}

impl ScbakHeader {
    fn encode(&self) -> [u8; SCBAK_HEADER_LEN] {
        let mut h = [0u8; SCBAK_HEADER_LEN];
        h[0..8].copy_from_slice(&SCBAK_MAGIC);
        h[8..10].copy_from_slice(&SCBAK_FORMAT_VERSION.to_be_bytes());
        h[10] = 1; // cipher_id: AES-256-GCM
        h[11] = 1; // kdf_id: Argon2id
        h[12] = 1; // compression_id: Zstandard
        h[13] = 0; // flags
        h[14..16].copy_from_slice(&0u16.to_be_bytes());
        h[16..20].copy_from_slice(&self.mem_kib.to_be_bytes());
        h[20..24].copy_from_slice(&self.iterations.to_be_bytes());
        h[24..28].copy_from_slice(&self.parallelism.to_be_bytes());
        h[28..32].copy_from_slice(&self.chunk_size.to_be_bytes());
        h[32..64].copy_from_slice(&self.salt);
        h[64..72].copy_from_slice(&self.nonce_prefix);
        h[72..80].copy_from_slice(&self.total_chunks.to_be_bytes());
        h[80..88].copy_from_slice(&self.compressed_total_len.to_be_bytes());
        // 88..100 reserved zeros
        h
    }

    fn decode(h: &[u8; SCBAK_HEADER_LEN]) -> Result<Self, BackupError> {
        if h[0..8] != SCBAK_MAGIC {
            return Err(BackupError::InvalidFormat(
                "Unrecognized .scbak magic bytes".to_owned(),
            ));
        }
        let ver = u16::from_be_bytes([h[8], h[9]]);
        if ver != SCBAK_FORMAT_VERSION {
            return Err(BackupError::InvalidFormat(format!(
                "Unsupported format version: {ver}"
            )));
        }
        if h[10] != 1 || h[11] != 1 || h[12] != 1 || h[13] != 0 || h[14] != 0 || h[15] != 0 {
            return Err(BackupError::InvalidFormat(
                "Unsupported cipher/KDF/compression flags".to_owned(),
            ));
        }
        if h[88..100].iter().any(|b| *b != 0) {
            return Err(BackupError::InvalidFormat(
                "Non-zero reserved header bytes".to_owned(),
            ));
        }
        let mem_kib = u32::from_be_bytes([h[16], h[17], h[18], h[19]]);
        let iterations = u32::from_be_bytes([h[20], h[21], h[22], h[23]]);
        let parallelism = u32::from_be_bytes([h[24], h[25], h[26], h[27]]);
        let chunk_size = u32::from_be_bytes([h[28], h[29], h[30], h[31]]);
        if !(16_384..=524_288).contains(&mem_kib)
            || !(1..=16).contains(&iterations)
            || !(1..=16).contains(&parallelism)
            || !(65_536..=16_777_216).contains(&chunk_size)
        {
            return Err(BackupError::LimitExceeded(
                "Header KDF/chunk parameters out of allowed bounds".to_owned(),
            ));
        }
        let mut salt = [0u8; 32];
        salt.copy_from_slice(&h[32..64]);
        let mut nonce_prefix = [0u8; 8];
        nonce_prefix.copy_from_slice(&h[64..72]);
        let total_chunks =
            u64::from_be_bytes([h[72], h[73], h[74], h[75], h[76], h[77], h[78], h[79]]);
        let compressed_total_len =
            u64::from_be_bytes([h[80], h[81], h[82], h[83], h[84], h[85], h[86], h[87]]);
        if total_chunks == 0 || total_chunks > 1_000_000 {
            return Err(BackupError::LimitExceeded(
                "Invalid chunk count in header".to_owned(),
            ));
        }
        Ok(Self {
            mem_kib,
            iterations,
            parallelism,
            chunk_size,
            salt,
            nonce_prefix,
            total_chunks,
            compressed_total_len,
        })
    }
}

fn build_nonce(prefix: &[u8; 8], chunk_index: u64) -> Result<[u8; 12], BackupError> {
    let idx = u32::try_from(chunk_index)
        .map_err(|_| BackupError::LimitExceeded("Chunk index exceeds u32".to_owned()))?;
    let mut nonce = [0u8; 12];
    nonce[0..8].copy_from_slice(prefix);
    nonce[8..12].copy_from_slice(&idx.to_be_bytes());
    Ok(nonce)
}

fn build_aad(
    header_bytes: &[u8; SCBAK_HEADER_LEN],
    chunk_index: u64,
    is_final: bool,
    chunk_plain_len: u32,
) -> [u8; 113] {
    let mut aad = [0u8; 113];
    aad[0..100].copy_from_slice(header_bytes);
    aad[100..108].copy_from_slice(&chunk_index.to_be_bytes());
    aad[108] = u8::from(is_final);
    aad[109..113].copy_from_slice(&chunk_plain_len.to_be_bytes());
    aad
}

fn validate_archive_rel_path(rel: &str) -> Result<(), BackupError> {
    if rel.is_empty() || rel.len() > 260 {
        return Err(BackupError::InvalidFormat(
            "Invalid archive entry path length".to_owned(),
        ));
    }
    if rel.contains('\\') || rel.contains(':') || rel.contains('\0') || rel.starts_with('/') {
        return Err(BackupError::InvalidFormat(
            "Unsafe archive entry path characters".to_owned(),
        ));
    }
    if rel
        .split('/')
        .any(|seg| seg.is_empty() || seg == "." || seg == "..")
    {
        return Err(BackupError::InvalidFormat(
            "Path traversal detected in archive".to_owned(),
        ));
    }
    let allowed = rel == "manifest.json"
        || rel.starts_with("database/")
        || rel.starts_with("attachments/")
        || rel.starts_with("configuration/");
    if !allowed {
        return Err(BackupError::InvalidFormat(format!(
            "Disallowed archive entry path: {rel}"
        )));
    }
    Ok(())
}

/// Creates, encrypts, writes atomically, and verifies a `.scbak` v1 backup file.
///
/// The `password` is used strictly transiently inside zeroizing buffers (**Option B**).
///
/// # Errors
/// Returns [`BackupError`] on weak password, I/O failure, crypto failure, or verification failure.
#[allow(clippy::too_many_arguments)]
pub fn create_encrypted_backup(
    db_snapshot_path: &Path,
    extra_files: &[(String, PathBuf)],
    destination_dir: &Path,
    backup_type: &str,
    app_version: &str,
    schema_version: u32,
    installation_id: &str,
    property_count: u64,
    password: &str,
) -> Result<BackupResult, BackupError> {
    create_encrypted_backup_with_kdf(
        db_snapshot_path,
        extra_files,
        destination_dir,
        backup_type,
        app_version,
        schema_version,
        installation_id,
        property_count,
        password,
        DEFAULT_BACKUP_ARGON2_MEM_KIB,
        DEFAULT_BACKUP_ARGON2_ITERATIONS,
        DEFAULT_BACKUP_ARGON2_PARALLELISM,
    )
}

/// Same as [`create_encrypted_backup`] with explicit KDF parameters (for tests or tuning).
///
/// # Errors
/// Returns [`BackupError`] on validation, crypto, I/O, or verification errors.
#[allow(clippy::too_many_arguments)]
pub fn create_encrypted_backup_with_kdf(
    db_snapshot_path: &Path,
    extra_files: &[(String, PathBuf)],
    destination_dir: &Path,
    backup_type: &str,
    app_version: &str,
    schema_version: u32,
    installation_id: &str,
    property_count: u64,
    password: &str,
    mem_kib: u32,
    iterations: u32,
    parallelism: u32,
) -> Result<BackupResult, BackupError> {
    validate_password(password).map_err(|e| BackupError::Security(e.to_string()))?;
    fs::create_dir_all(destination_dir)?;

    let mut entries_meta = Vec::new();
    let mut payload_blobs: Vec<(String, Vec<u8>)> = Vec::new();

    // Required SQLite snapshot
    let db_bytes = fs::read(db_snapshot_path)?;
    entries_meta.push(ManifestEntry {
        path: "database/staycore.db".to_owned(),
        size_bytes: db_bytes.len() as u64,
        sha256: sha256_hex(&db_bytes),
    });
    payload_blobs.push(("database/staycore.db".to_owned(), db_bytes));

    for (rel_path, disk_path) in extra_files {
        validate_archive_rel_path(rel_path)?;
        if !disk_path.is_file() {
            continue;
        }
        let data = fs::read(disk_path)?;
        entries_meta.push(ManifestEntry {
            path: rel_path.clone(),
            size_bytes: data.len() as u64,
            sha256: sha256_hex(&data),
        });
        payload_blobs.push((rel_path.clone(), data));
    }

    let created_at_utc = Utc::now().to_rfc3339();
    let manifest = BackupManifest {
        format_version: SCBAK_FORMAT_VERSION,
        backup_type: backup_type.to_owned(),
        app_version: app_version.to_owned(),
        schema_version,
        installation_id: installation_id.to_owned(),
        created_at_utc: created_at_utc.clone(),
        property_count,
        entries: entries_meta,
    };
    let manifest_bytes = serde_json::to_vec(&manifest)?;

    // Build deterministic length-prefixed archive: [path_len: u16][utf8_path][content_len: u64][bytes]
    let mut archive = Vec::new();
    write_archive_entry(&mut archive, "manifest.json", &manifest_bytes)?;
    for (rel, data) in &payload_blobs {
        write_archive_entry(&mut archive, rel, data)?;
    }
    if archive.len() as u64 > MAX_UNCOMPRESSED_BYTES {
        return Err(BackupError::LimitExceeded(
            "Archive exceeds max size".to_owned(),
        ));
    }

    // Compress with Zstandard
    let compressed = zstd::bulk::compress(&archive, 3)
        .map_err(|e| BackupError::InvalidFormat(format!("Compression failed: {e}")))?;

    let chunk_size = DEFAULT_CHUNK_SIZE as usize;
    let total_chunks = compressed.chunks(chunk_size).len().max(1) as u64;

    let mut salt = [0u8; 32];
    let mut nonce_prefix = [0u8; 8];
    fill_random_bytes(&mut salt).map_err(|e| BackupError::Security(e.to_string()))?;
    fill_random_bytes(&mut nonce_prefix).map_err(|e| BackupError::Security(e.to_string()))?;

    let pw = Zeroizing::new(password.as_bytes().to_vec());
    let key = derive_key_argon2id(&pw, &salt, mem_kib, iterations, parallelism)
        .map_err(|e| BackupError::Security(e.to_string()))?;

    let header = ScbakHeader {
        mem_kib,
        iterations,
        parallelism,
        chunk_size: DEFAULT_CHUNK_SIZE,
        salt,
        nonce_prefix,
        total_chunks,
        compressed_total_len: compressed.len() as u64,
    };
    let header_bytes = header.encode();

    let prefix = if backup_type == "automatic" {
        "STAYCORE_AUTO"
    } else {
        "STAYCORE_BACKUP"
    };
    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let file_name = format!("{prefix}_{stamp}.scbak");
    let final_path = destination_dir.join(&file_name);
    let tmp_path = destination_dir.join(format!("{file_name}.tmp"));

    let mut hasher = Sha256::new();
    {
        let mut out = File::create(&tmp_path)?;
        out.write_all(&header_bytes)?;
        hasher.update(header_bytes);

        let chunks: Vec<&[u8]> = if compressed.is_empty() {
            vec![&[]]
        } else {
            compressed.chunks(chunk_size).collect()
        };
        for (i, chunk) in chunks.iter().enumerate() {
            let idx = i as u64;
            let is_final = idx + 1 == total_chunks;
            let nonce = build_nonce(&nonce_prefix, idx)?;
            let plain_len = u32::try_from(chunk.len())
                .map_err(|_| BackupError::LimitExceeded("Chunk length overflow".to_owned()))?;
            let aad = build_aad(&header_bytes, idx, is_final, plain_len);
            let ct = aes256_gcm_encrypt(&key, &nonce, &aad, chunk)
                .map_err(|e| BackupError::Security(e.to_string()))?;
            let ct_len = u32::try_from(ct.len())
                .map_err(|_| BackupError::LimitExceeded("Ciphertext chunk overflow".to_owned()))?;
            out.write_all(&ct_len.to_be_bytes())?;
            out.write_all(&ct)?;
            hasher.update(ct_len.to_be_bytes());
            hasher.update(&ct);
        }
        let footer = hasher.finalize();
        out.write_all(&footer)?;
        out.flush()?;
        out.sync_all()?;
    }

    // Mandatory post-write verification (header + footer SHA-256 + full AEAD decrypt tag check)
    let verify_staging = destination_dir.join(format!(".verify_{stamp}_{}", std::process::id()));
    let verify_res = decrypt_and_extract_to_staging(&tmp_path, password, &verify_staging);
    let _ = fs::remove_dir_all(&verify_staging);
    if let Err(err) = verify_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    fs::rename(&tmp_path, &final_path)?;
    let size_bytes = fs::metadata(&final_path)?.len();
    let sha256_file = file_sha256_hex(&final_path)?;

    Ok(BackupResult {
        file_name,
        file_path: final_path.to_string_lossy().into_owned(),
        size_bytes,
        sha256_file,
        created_at_utc,
    })
}

fn write_archive_entry(buf: &mut Vec<u8>, rel_path: &str, data: &[u8]) -> Result<(), BackupError> {
    validate_archive_rel_path(rel_path)?;
    let path_bytes = rel_path.as_bytes();
    let plen = u16::try_from(path_bytes.len())
        .map_err(|_| BackupError::InvalidFormat("Archive path too long".to_owned()))?;
    buf.extend_from_slice(&plen.to_be_bytes());
    buf.extend_from_slice(path_bytes);
    buf.extend_from_slice(&(data.len() as u64).to_be_bytes());
    buf.extend_from_slice(data);
    Ok(())
}

/// Validates header, footer SHA-256, derives key via Argon2id, decrypts all chunks,
/// enforces decompression size limits, validates all entry paths and SHA-256 digests,
/// and extracts into an isolated `staging_dir`.
///
/// The active database is **never touched** by this function.
///
/// # Errors
/// Returns [`BackupError`] if the password is wrong, archive is tampered, or limits are exceeded.
pub fn decrypt_and_extract_to_staging(
    scbak_path: &Path,
    password: &str,
    staging_dir: &Path,
) -> Result<RestoredPayload, BackupError> {
    let mut file = File::open(scbak_path)?;
    let file_len = file.metadata()?.len();
    if file_len < (SCBAK_HEADER_LEN as u64) + 32 {
        return Err(BackupError::InvalidFormat(
            "Backup file is truncated".to_owned(),
        ));
    }

    let mut header_bytes = [0u8; SCBAK_HEADER_LEN];
    file.read_exact(&mut header_bytes)?;
    let header = ScbakHeader::decode(&header_bytes)?;

    // Fast footer SHA-256 integrity check over header || chunks
    let body_len = file_len - (SCBAK_HEADER_LEN as u64) - 32;
    let mut body_bytes = vec![
        0u8;
        usize::try_from(body_len).map_err(|_| BackupError::LimitExceeded(
            "File too large for memory".to_owned()
        ))?
    ];
    file.read_exact(&mut body_bytes)?;
    let mut stored_footer = [0u8; 32];
    file.read_exact(&mut stored_footer)?;

    let mut hasher = Sha256::new();
    hasher.update(header_bytes);
    hasher.update(&body_bytes);
    let computed_footer = hasher.finalize();
    if computed_footer.as_slice() != stored_footer {
        return Err(BackupError::InvalidFormat(
            "Backup file checksum mismatch (corrupted or truncated)".to_owned(),
        ));
    }

    // Derive key from password (Option B — transient zeroizing memory)
    let pw = Zeroizing::new(password.as_bytes().to_vec());
    let key = derive_key_argon2id(
        &pw,
        &header.salt,
        header.mem_kib,
        header.iterations,
        header.parallelism,
    )
    .map_err(|e| BackupError::Security(e.to_string()))?;

    // Decrypt all chunks in strict sequence order
    let mut compressed = Vec::new();
    let mut cursor = 0usize;
    for idx in 0..header.total_chunks {
        if cursor + 4 > body_bytes.len() {
            return Err(BackupError::InvalidFormat(
                "Truncated chunk length".to_owned(),
            ));
        }
        let ct_len = u32::from_be_bytes([
            body_bytes[cursor],
            body_bytes[cursor + 1],
            body_bytes[cursor + 2],
            body_bytes[cursor + 3],
        ]) as usize;
        cursor += 4;
        if ct_len < 16 || cursor + ct_len > body_bytes.len() {
            return Err(BackupError::InvalidFormat(
                "Invalid or truncated chunk body".to_owned(),
            ));
        }
        let plain_len = ct_len - 16;
        if plain_len > header.chunk_size as usize {
            return Err(BackupError::LimitExceeded(
                "Chunk exceeds declared max plaintext size".to_owned(),
            ));
        }
        let is_final = idx + 1 == header.total_chunks;
        let nonce = build_nonce(&header.nonce_prefix, idx)?;
        let aad = build_aad(
            &header_bytes,
            idx,
            is_final,
            u32::try_from(plain_len)
                .map_err(|_| BackupError::LimitExceeded("Chunk length overflow".to_owned()))?,
        );
        let pt = aes256_gcm_decrypt(&key, &nonce, &aad, &body_bytes[cursor..cursor + ct_len])
            .map_err(|_| {
                BackupError::Security("Wrong backup password or tampered ciphertext".to_owned())
            })?;
        compressed.extend_from_slice(&pt);
        cursor += ct_len;
    }
    if cursor != body_bytes.len() {
        return Err(BackupError::InvalidFormat(
            "Unexpected trailing bytes after final chunk".to_owned(),
        ));
    }
    if compressed.len() as u64 != header.compressed_total_len {
        return Err(BackupError::InvalidFormat(
            "Compressed payload size mismatch".to_owned(),
        ));
    }

    // Streaming Zstandard decompression with hard size limit (decompression bomb protection)
    let mut decoder = zstd::stream::read::Decoder::new(compressed.as_slice())
        .map_err(|e| BackupError::InvalidFormat(format!("Decompression init failed: {e}")))?;
    let mut archive = Vec::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = decoder
            .read(&mut buf)
            .map_err(|e| BackupError::InvalidFormat(format!("Decompression failed: {e}")))?;
        if n == 0 {
            break;
        }
        if (archive.len() + n) as u64 > MAX_UNCOMPRESSED_BYTES {
            return Err(BackupError::LimitExceeded(
                "Decompressed payload exceeded safety limit".to_owned(),
            ));
        }
        archive.extend_from_slice(&buf[..n]);
    }

    // Extract entries safely into staging_dir
    if staging_dir.exists() {
        fs::remove_dir_all(staging_dir)?;
    }
    fs::create_dir_all(staging_dir)?;

    let mut pos = 0usize;
    let mut count = 0usize;
    let mut manifest: Option<BackupManifest> = None;
    let mut extracted_hashes = std::collections::HashMap::new();

    while pos < archive.len() {
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
            return Err(BackupError::LimitExceeded(
                "Too many archive entries".to_owned(),
            ));
        }
        if pos + 2 > archive.len() {
            return Err(BackupError::InvalidFormat(
                "Truncated archive entry path length".to_owned(),
            ));
        }
        let plen = u16::from_be_bytes([archive[pos], archive[pos + 1]]) as usize;
        pos += 2;
        if pos + plen + 8 > archive.len() {
            return Err(BackupError::InvalidFormat(
                "Truncated archive entry header".to_owned(),
            ));
        }
        let rel = std::str::from_utf8(&archive[pos..pos + plen])
            .map_err(|_| BackupError::InvalidFormat("Non-UTF8 entry path".to_owned()))?;
        validate_archive_rel_path(rel)?;
        pos += plen;
        let clen = u64::from_be_bytes([
            archive[pos],
            archive[pos + 1],
            archive[pos + 2],
            archive[pos + 3],
            archive[pos + 4],
            archive[pos + 5],
            archive[pos + 6],
            archive[pos + 7],
        ]);
        pos += 8;
        let clen_usize = usize::try_from(clen)
            .map_err(|_| BackupError::LimitExceeded("Entry size overflow".to_owned()))?;
        if pos + clen_usize > archive.len() {
            return Err(BackupError::InvalidFormat(
                "Truncated archive entry content".to_owned(),
            ));
        }
        let content = &archive[pos..pos + clen_usize];
        pos += clen_usize;

        if rel == "manifest.json" {
            if clen > MAX_MANIFEST_BYTES {
                return Err(BackupError::LimitExceeded(
                    "Manifest exceeds 16 MiB".to_owned(),
                ));
            }
            manifest = Some(serde_json::from_slice(content)?);
        } else {
            let dest = staging_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&dest, content)?;
            extracted_hashes.insert(rel.to_owned(), (clen, sha256_hex(content)));
        }
    }

    let manifest =
        manifest.ok_or_else(|| BackupError::InvalidFormat("Missing manifest.json".to_owned()))?;
    for entry in &manifest.entries {
        validate_archive_rel_path(&entry.path)?;
        let Some((sz, hash)) = extracted_hashes.get(&entry.path) else {
            return Err(BackupError::InvalidFormat(format!(
                "Missing manifest entry: {}",
                entry.path
            )));
        };
        if *sz != entry.size_bytes || *hash != entry.sha256 {
            return Err(BackupError::InvalidFormat(format!(
                "Entry integrity mismatch: {}",
                entry.path
            )));
        }
    }

    let db_snap = staging_dir.join("database").join("staycore.db");
    if !db_snap.is_file() {
        return Err(BackupError::InvalidFormat(
            "Backup does not contain database/staycore.db".to_owned(),
        ));
    }
    Ok(RestoredPayload {
        manifest,
        staging_dir: staging_dir.to_path_buf(),
        database_snapshot: db_snap,
    })
}

/// Computes SHA-256 hex digest of a file on disk using streaming reads.
///
/// # Errors
/// Returns [`BackupError::Io`] on read failure.
pub fn file_sha256_hex(path: &Path) -> Result<String, BackupError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_encode(&hasher.finalize()))
}

/// Prunes old **automatic** `.scbak` backups beyond `keep_daily` most recent files.
/// Never deletes manual backups.
///
/// # Errors
/// Returns [`BackupError::Io`] on directory scan error.
pub fn prune_automatic_backups(auto_dir: &Path, keep_daily: usize) -> Result<usize, BackupError> {
    if !auto_dir.is_dir() {
        return Ok(0);
    }
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in fs::read_dir(auto_dir)?.flatten() {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if p.is_file() && name.starts_with("STAYCORE_AUTO_") && name.ends_with(".scbak") {
            let modified = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            files.push((modified, p));
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0)); // newest first
    let mut removed = 0;
    for (_, path) in files.into_iter().skip(keep_daily.max(1)) {
        if fs::remove_file(path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Evaluates whether a backup is overdue based on the last verified timestamp and schedule hours.
#[must_use]
pub fn is_backup_overdue(last_verified_rfc3339: Option<&str>, max_age_hours: i64) -> bool {
    let Some(raw) = last_verified_rfc3339 else {
        return true;
    };
    let Ok(parsed) = DateTime::parse_from_rfc3339(raw) else {
        return true;
    };
    let age = Utc::now().signed_duration_since(parsed.with_timezone(&Utc));
    age.num_hours() >= max_age_hours
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scbak_roundtrip_and_tamper_rejection() {
        let root = std::env::temp_dir().join(format!("staycore_bak_test_{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let fake_db = root.join("staycore.db");
        fs::write(&fake_db, b"SQLite format 3\0test payload data 1234567890").unwrap();
        let out_dir = root.join("Manual");

        let res = create_encrypted_backup_with_kdf(
            &fake_db,
            &[],
            &out_dir,
            "manual",
            "0.1.0",
            1,
            "inst-1",
            2,
            "StrongBackupPass!99",
            16_384,
            1,
            1,
        )
        .expect("backup should succeed");
        let bak_path = PathBuf::from(&res.file_path);
        assert!(bak_path.is_file());

        // Valid password restores cleanly
        let stage_ok = root.join("stage_ok");
        let restored = decrypt_and_extract_to_staging(&bak_path, "StrongBackupPass!99", &stage_ok)
            .expect("restore should succeed");
        assert_eq!(restored.manifest.property_count, 2);
        assert_eq!(
            fs::read(&restored.database_snapshot).unwrap(),
            b"SQLite format 3\0test payload data 1234567890"
        );

        // Wrong password fails safely
        let stage_bad = root.join("stage_bad");
        assert!(decrypt_and_extract_to_staging(&bak_path, "WrongPassword!99", &stage_bad).is_err());

        // Bit-flipped file fails checksum / AEAD
        let mut raw = fs::read(&bak_path).unwrap();
        raw[SCBAK_HEADER_LEN + 10] ^= 0xAA;
        let bad_file = root.join("tampered.scbak");
        fs::write(&bad_file, raw).unwrap();
        assert!(
            decrypt_and_extract_to_staging(&bad_file, "StrongBackupPass!99", &stage_bad).is_err()
        );

        // Weak password rejected
        assert!(create_encrypted_backup_with_kdf(
            &fake_db,
            &[],
            &out_dir,
            "manual",
            "0.1.0",
            1,
            "inst-1",
            1,
            "short",
            16_384,
            1,
            1,
        )
        .is_err());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_traversal_archive_paths() {
        assert!(validate_archive_rel_path("../evil.db").is_err());
        assert!(validate_archive_rel_path("database/../../x").is_err());
        assert!(validate_archive_rel_path("C:/windows/win.ini").is_err());
        assert!(validate_archive_rel_path("database/staycore.db").is_ok());
    }
}
