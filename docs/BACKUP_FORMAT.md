# STAYCORE — Spesifikasi Format Backup Terenkripsi (`.scbak`)

> **Status Dokumen:** Draf Perancangan V1.0 (Fasa 0)  
> **Versi Format:** `v1`  
> **Dasar Kata Laluan:** **Option B (Keputusan Muktamad)** — pengguna memasukkan *backup password* **setiap kali** operasi backup atau restore dijalankan. Tiada penyimpanan password dan tiada fallback backup tidak terenkripsi.

---

## 1. Prinsip Keselamatan Format

1. **Guna Primitif Matang Sahaja:** AES-256-GCM (AEAD), Argon2id (KDF), Zstandard (mampatan), SHA-256 (checksum integriti tambahan), OS CSPRNG (`getrandom`).
2. **Jangan Campurkan Password:** *Backup encryption password* adalah berasingan daripada *application login password* (kedua-duanya tidak perlu sama).
3. **Header Diautentikasi (AAD):** Semua medan header dimasukkan ke dalam *Additional Authenticated Data (AAD)* AES-256-GCM supaya sebarang pengubahsuaian header (termasuk *downgrade attack* pada parameter KDF atau versi) akan menggagalkan autentikasi serta-merta.
4. **Anti-Truncation & Anti-Reorder (Chunked AEAD):** Payload besar dienkripsi dalam blok (chunk) berurut supaya memori kekal terkawal **tanpa** membuka ruang kepada serangan potong/susun semula fail.
5. **Perlindungan DoS / Fail Rosak:** Semua medan header, parameter KDF, saiz blok, bilangan entri, dan saiz nyahmampatan mempunyai had atas yang ketat sebelum memori diperuntukkan.
6. **Zero Fallback:** Jika password tiada, terlalu lemah, destinasi tidak tersedia, atau pengesahan gagal — **jangan sekali-kali** menulis backup plaintext.

---

## 2. Nama Fail & Lokasi

- **Backup Manual:** `Backups/Manual/STAYCORE_BACKUP_YYYYMMDD_HHMMSS.scbak`
- **Backup Terjadual (disahkan pengguna — Option B):** `Backups/Automatic/STAYCORE_AUTO_YYYYMMDD_HHMMSS.scbak`
- **Fail sementara semasa penulisan:** `<nama_akhir>.scbak.tmp` (hanya dinamakan semula secara *atomic* selepas `sync_all()` dan pengesahan penuh berjaya).
- *(Backup prapemindahan / prapemulihan tempatan)*: disimpan sementara dalam folder dalaman `Database/PreMigration/` atau `Database/PreRestore/` (jika pengguna memasukkan password untuk pra-restore `.scbak`, guna format `.scbak`; jika automatik prapemindahan DB tanpa password pengguna, ia adalah snapshot SQLite tempatan yang dilindungi ACL Windows dan ditanda jelas sebagai *internal migration rollback snapshot*, bukan backup luar).

---

## 3. Susun Atur Binari `.scbak` v1 (Big-Endian)

```text
+-------------------------------------------------------------------+
| HEADER (panjang tetap: 100 bait; TIDAK dienkripsi, tetapi AAD)    |
+-------------------------------------------------------------------+
| CHUNK 0: [ciphertext_len: u32] [ciphertext + 16-byte GCM tag]     |
| CHUNK 1: [ciphertext_len: u32] [ciphertext + 16-byte GCM tag]     |
| ...                                                               |
| CHUNK N: [ciphertext_len: u32] [ciphertext + 16-byte GCM tag]     |
+-------------------------------------------------------------------+
| FOOTER / CHECKSUM TAMBAHAN (pilihan semakan pantas: 32 bait)      |
| SHA-256(HEADER || seluruh CHUNKS)                                 |
+-------------------------------------------------------------------+
```

> **Nota Kriptografi:** SHA-256 footer hanya untuk *fast corruption check* (contohnya bit-rot pada USB/HDD) dan paparan diagnostik. **Pengesahan kriptografi utama tetap ialah tag AES-256-GCM bagi setiap chunk.**

### 3.1 Medan Header (100 bait tepat, Big-Endian)

| Offset | Saiz (bait) | Medan | Nilai / Kekangan |
|---:|---:|---|---|
| 0 | 8 | `magic` | ASCII tepat: `"SCBAK\x00\x00\x01"` *(menolak fail bukan `.scbak` serta-merta)* |
| 8 | 2 | `format_version` | `u16` = `1` |
| 10 | 1 | `cipher_id` | `u8` = `1` (`AES-256-GCM`, tag 16 bait, nonce 12 bait) |
| 11 | 1 | `kdf_id` | `u8` = `1` (`Argon2id` versi `0x13`) |
| 12 | 1 | `compression_id` | `u8` = `1` (`Zstandard`) |
| 13 | 1 | `flags` | `u8` = `0x00` (dikhaskan untuk peluasan masa depan; mesti `0` pada v1) |
| 14 | 2 | `reserved` | `u16` = `0` (mesti `0` pada v1) |
| 16 | 4 | `argon2_mem_kib` | `u32` (default: `65536` = 64 MiB; had semakan: `16384`..=`524288` KiB) |
| 20 | 4 | `argon2_iterations` | `u32` (default: `3`; had semakan: `1`..=`16`) |
| 24 | 4 | `argon2_parallelism` | `u32` (default: `4`; had semakan: `1`..=`16`) |
| 28 | 4 | `chunk_plaintext_size` | `u32` (default: `1_048_576` = 1 MiB; had semakan: `65536`..=`16_777_216`) |
| 32 | 32 | `salt` | 32 bait rawak daripada OS CSPRNG (unik bagi **setiap** fail backup) |
| 64 | 8 | `nonce_prefix` | 8 bait rawak daripada OS CSPRNG (unik bagi **setiap** fail backup) |
| 72 | 8 | `total_chunks` | `u64` (bilangan chunk sebenar; ≥ `1`, had atas munasabah cth. `1_000_000`) |
| 80 | 8 | `compressed_total_len` | `u64` (jumlah saiz plaintext termampat sebelum enkripsi; disahkan terhadap jumlah sebenar) |
| 88 | 12 | `header_reserved` | 12 bait sifar (`0x00`); wajib `0` pada v1 |

**Jumlah:** `100` bait.

### 3.2 Pembinaan Nonce Per-Chunk (96-bit / 12 bait)

Untuk chunk ke-`i` (`i` bermula dari `0` hingga `total_chunks - 1`, jenis `u32` — atau `u32` dengan had `total_chunks <= u32::MAX`):

```text
nonce[0..8]  = header.nonce_prefix          (8 bait rawak per-fail)
nonce[8..12] = i.to_be_bytes()              (4 bait indeks chunk, big-endian)
```

Kerana setiap fail backup menjana `salt` 32-bait rawak dan `nonce_prefix` 8-bait rawak baharu, **tidak ada pasangan `(key, nonce)` yang boleh berulang**.

### 3.3 Pembinaan AAD Per-Chunk (113 bait)

```text
AAD = header[0..100]                        (100 bait header penuh)
   || i.to_be_bytes()                       (8 bait u64 indeks chunk)
   || is_final                              (1 bait: 0x01 jika i == total_chunks - 1, selainnya 0x00)
   || chunk_plain_len.to_be_bytes()         (4 bait u32 panjang plaintext chunk)
```

**Kesan keselamatan:**
- Penyerang tidak boleh memotong chunk terakhir (kerana `is_final = 0x01` tidak ditemui & `total_chunks` tidak sepadan).
- Penyerang tidak boleh menyusun semula atau menggandakan chunk (kerana `i` terikat pada kedua-dua nonce dan AAD).
- Penyerang tidak boleh menurunkan parameter Argon2id atau menukar `magic`/`version` (kerana `header` terikat pada AAD).

### 3.4 Had Polisi Backup Password

- Minimum panjang: **12 aksara** (cadangan UI: galakkan passphrase panjang 16+ aksara).
- Penunjuk kekuatan visual lokal (tanpa hantar ke internet).
- Pengesahan input dwi-medan (*Password* + *Confirm Password*) semasa backup.
- Penimbal kata laluan dan kunci 32-bait dibungkus dalam jenis `Zeroizing<[u8; 32]>` / `Zeroizing<String>` supaya dibersihkan dari RAM selepas operasi tamat.
- Jika pengguna lupa backup password: **tiada pintu belakang, tiada admin recovery bypass.** Amaran ini wajib dipaparkan dengan jelas sebelum backup pertama dan dalam `README.md`.

---

## 4. Kandungan Payload (Selepas Nyahmampatan Zstandard)

Payload adalah **arkib binari berurutan yang ringkas & deterministik** (length-prefixed entries — lebih mudah disahkan berbanding parser `tar` penuh yang rumit):

```text
ENTRY = [path_len: u16] [utf8_rel_path] [content_len: u64] [bytes]
```

### Entri Wajib & Pilihan

| Laluan Relatif Dalam Arkib | Wajib? | Penerangan |
|---|---|---|
| `manifest.json` | Ya | Metadata: `backup_id`, `app_version`, `schema_version`, `installation_id`, `created_at_utc`, `property_count`, `backup_type`, senarai fail + `sha256` + `size_bytes`. |
| `database/staycore.db` | Ya | Snapshot SQLite konsisten yang diambil melalui SQLite Online Backup API atau `VACUUM INTO` (melepasi `integrity_check`). |
| `attachments/property_logos/*` | Pilihan | Logo premis. |
| `attachments/room_images/*` | Pilihan | Imej bilik. |
| `attachments/guest_documents/*.scdoc` | Pilihan (jika opt-in aktif) | Fail dokumen tetamu yang **sudah dienkripsi** `.scdoc` (enkripsi berganda dalam `.scbak`). |
| `configuration/app_settings_export.json` | Pilihan | Tetapan bukan rahsia (bahasa, format tarikh, pilihan paparan). **Tiada** password/token/laluan OS sensitif. |

> **Dikecualikan daripada `.scbak` secara default:** `Logs/` (fail log diagnostik teks), fail `-wal`/`-shm` aktif, fail `.tmp`, dan cache WebView.

---

## 5. Had Saiz & Perlindungan Decompression Bomb

| Parameter | Had Maksimum V1.0 |
|---|---|
| `argon2_mem_kib` | `16 MiB` minimum, `512 MiB` maksimum |
| `argon2_iterations` | `1` minimum, `16` maksimum |
| `argon2_parallelism` | `1` minimum, `16` maksimum |
| `chunk_plaintext_size` | `64 KiB` minimum, `16 MiB` maksimum |
| Jumlah entri fail dalam arkib | `100,000` entri |
| Saiz maksimum satu entri `manifest.json` | `16 MiB` |
| Saiz maksimum jumlah nyahmampatan (*uncompressed payload*) | Default `4 GiB` (atau `2×` ruang cakera bebas yang ada — mana lebih kecil; boleh disahkan dengan pengguna jika DB amat besar) |
| Laluan entri arkib | Wajib relatif, hanya `/`, tiada `..`, tiada drive letter (`C:`), tiada null byte, tiada aksara kawalan, wajib sepadan *allowlist* awalan (`manifest.json`, `database/`, `attachments/`, `configuration/`). |

---

## 6. Aliran Kerja Backup (Atomic & Verified)

1. Semak kebenaran RBAC (`backup:run`) dan sahkan destinasi boleh ditulis + ruang cakera mencukupi (≥ `2×` anggaran saiz).
2. Minta pengguna masukkan **Backup Password** (+ pengesahan). *(Option B — tiada nilai cache disimpan).*
3. Ambil **snapshot SQLite konsisten** ke fail staging sementara (`VACUUM INTO` atau Online Backup API). Jalankan `PRAGMA integrity_check` pada snapshot tersebut.
4. Bina `manifest.json` dengan SHA-256 setiap entri.
5. Jana `salt` (32 bait) & `nonce_prefix` (8 bait) melalui OS CSPRNG. Derive kunci 256-bit menggunakan Argon2id.
6. Strim entri → Zstandard compressor → chunker 1 MiB → AES-256-GCM → tulis ke `<nama_akhir>.scbak.tmp`.
7. Kemas kini SHA-256 footer & tulis ke akhir fail. Panggil `flush()` & `sync_all()`.
8. **Verify:** Baca semula fail `.tmp`, sahkan header, semak footer SHA-256, dan nyah-enkripsi *sekurang-kurangnya* pengesahan tag semua chunk & metadata manifest (pengesahan penuh dengan kunci dalam memori sebelum `zeroize`).
9. **Atomic Rename:** Tukar `.scbak.tmp` → `.scbak`.
10. Bersihkan fail staging & `zeroize` kunci/password.
11. Rekod baris dalam `backup_history` & tulis entri ke `backup.log`.
12. *(Untuk backup bertag `Automatic`)* jalankan polisi retention **hanya selepas** backup baharu berjaya disahkan. Jangan padam backup `Manual` secara automatik.

---

## 7. Aliran Kerja Restore & Rollback

1. Semak kebenaran RBAC (`backup:restore`).
2. Pengguna pilih fail `.scbak` & masukkan **Backup Password**.
3. **Sahkan pra-ekstrak (DB aktif masih TIDAK disentuh):**
   - Baca & validasi header 100 bait (`magic`, `version`, `cipher_id`, `kdf_id`, had KDF).
   - Semak footer SHA-256 terhadap keseluruhan fail.
   - Derive kunci menggunakan Argon2id (dengan parameter daripada header yang telah disahkan hadnya).
   - Dekripsi semua chunk dalam direktori staging terpencil dengan pengesahan GCM tag + indeks + `is_final` + jumlah `compressed_total_len`.
   - Jika password salah atau mana-mana tag gagal: **berhenti segera**, padam fail staging, rekod ke `backup.log` & `security.log`, jangan sentuh DB aktif!
4. Nyahmampat Zstandard secara streaming dengan penguatkuasaan had saiz.
5. Validasi laluan semua entri, SHA-256 manifest, versi skema (`schema_version` ≤ versi aplikasi semasa — tolak backup dari masa depan yang tidak disokong), dan jalankan `PRAGMA integrity_check` ke atas DB dalam staging.
6. **Paparkan Preview Metadata** kepada pengguna (tarikh backup, versi aplikasi, versi skema, bilangan property, saiz data) dan minta **pengesahan eksplisit**.
7. **Safety Backup Sebelum Ganti:** Ambil snapshot SQLite data semasa ke `Database/PreRestore/pre_restore_<timestamp>.db` dan sahkan integritinya.
8. Tutup semua sambungan pool SQLite aktif (flush WAL), alihkan fail DB semasa (`staycore.db`, `-wal`, `-shm`) ke lokasi sementara rollback, dan letakkan DB/lampiran baharu ke tempatnya.
9. Buka semula DB, jalankan migrasi jika `schema_version` backup lebih lama daripada aplikasi semasa, dan jalankan `PRAGMA quick_check`.
10. **Rollback automatik** jika langkah 8–9 gagal: pulihkan fail DB lama daripada rollback sementara & maklumkan pengguna.
11. Catat kejayaan dalam `backup.log` & `audit_events`, bersihkan staging & `zeroize` semua bahan kriptografi, dan minta log masuk semula (kerana sesi lama tidak lagi sah).

---

## 8. Tingkah Laku Backup Automatik di Bawah Option B *(Perlu Pengesahan O-01 & O-02)*

Kerana **Option B** melarang penyimpanan password backup:
- **Apa yang sistem TIDAK lakukan:** tidak menjalankan backup tidak terenkripsi dan tidak menyimpan password dalam keyring/config/memori merentasi sesi untuk backup latar belakang senyap.
- **Apa yang sistem lakukan:**
  1. Memantau `last_verified_backup_at` berbanding jadual konfigurasi (cadangan awal: harian `23:00`).
  2. Apabila jadual tiba (semasa aplikasi dibuka) atau apabila aplikasi dilancarkan selepas tarikh backup terlepas: jana notifikasi tempatan `WARNING`/`HIGH` dan paparkan butang tindakan pantas **"Backup Sekarang"** (membuka dialog masukkan password).
  3. Pilihan Settings: **"Ingatkan saya sebelum menutup aplikasi jika backup telah tertunggak > 24 jam"**.
- Status *System Health* menunjukkan dengan jujur: *"Backup berjadual menggunakan mod Option B (memerlukan password setiap kali)"*.
