# STAYCORE — Seni Bina Sistem (Architecture)

> **Status Dokumen:** Draf Perancangan V1.0 (Fasa 0)  
> **Gaya Seni Bina:** **Modular Monolith** (Satu Executable Desktop, Rust Workspace)  
> **Sasaran Platform:** Windows 10/11 (kod serasi untuk peluasan Linux kemudian)

---

## 1. Prinsip Seni Bina

1. **Offline-First & Standalone:** Tiada server HTTP, tiada pangkalan data jauh, tiada panggilan rangkaian luar semasa runtime.
2. **Backend sebagai Sumber Kebenaran:** WebView (React/TypeScript) ialah lapisan paparan sahaja. Semua pengesahan input, semakan kebenaran RBAC, pengiraan wang, logik pertindihan tempahan, enkripsi dan transaksi SQLite berlaku **di dalam Rust**.
3. **Tiada Akses SQL Terus dari Frontend:** Frontend tidak menggunakan `tauri-plugin-sql`; semua komunikasi melalui Tauri IPC `invoke` commands yang bertipe ketat.
4. **Tiada DLL Berasingan (V1.0):** Rust tidak menjamin ABI stabil untuk `extern "Rust"`. Pemisahan modul dicapai melalui **crate dalaman** dalam satu Rust workspace dan dikompilasi kepada satu binary `STAYCORE.exe`.
5. **Pemisahan Program & Data:** Fail binary dalam folder pemasangan; data pengguna (SQLite, backup, dokumen, lampiran terenkripsi, log, konfigurasi) dalam folder data pengguna Windows.
6. **Event-Driven Local Monitor:** Perubahan data tempatan mencetuskan Tauri Events kepada frontend supaya Dashboard, Room Timeline dan Notifikasi dikemas kini secara automatik tanpa polling agresif atau internet.

---

## 2. Diagram Komponen Sistem

```mermaid
flowchart TD
    subgraph UI["Frontend WebView (React + TypeScript)"]
        Views["Halaman & Modul UI (Dashboard, Calendar, Front Desk, Billing, Reports, Settings, Log Explorer)"]
        State["State Lokal & Cache Paparan (i18n EN/BM, Light/Dark, Status Palette)"]
        IPCClient["Typed Tauri IPC Client"]
    end

    subgraph Shell["Tauri 2 Desktop Shell (src-tauri)"]
        Cmd["IPC Command Handlers & DTO Validation"]
        SessionGuard["Session, RBAC & Property-Scope Guard"]
        EventBus["Local Event Emitter (Tauri Events)"]
        PrintBridge["OS Print Preview / Export Bridge"]
    end

    subgraph Core["Rust Workspace Crates (Modular Monolith)"]
        App["staycore-app (Application Services / Use Cases)"]
        Domain["staycore-domain (Entities, Rules, Money, Pricing, Overlap, RBAC Policy)"]
        DB["staycore-db (SQLite Repositories, Transactions, Migrations)"]
        Sec["staycore-security (Argon2id, AES-256-GCM, Key Wrap, Lockout, Masking)"]
        Backup["staycore-backup (.scbak Format, Snapshot, Compress, Encrypt, Verify, Restore)"]
        Report["staycore-report (Templates, PDF/CSV/XLSX Export, Metric Definitions)"]
        Log["staycore-logging (Async Text Log Writer, Rotation, Archive, Redaction)"]
        Config["staycore-config (OS Data Paths, App Config, Local Preferences)"]
    end

    subgraph Storage["Storan Tempatan Windows (User Data Dir)"]
        SQLite["staycore.db (SQLite WAL)"]
        BakFiles["Backups/ (.scbak Manual & Automatic)"]
        Docs["Documents/ (Invoices, Receipts, Reports)"]
        Att["Attachments/ (Encrypted Opt-in Guest Docs & Room Images)"]
        Logs["Logs/ (Current/ & Archive/ .log)"]
        Cfg["Configuration/ (app.toml / settings)"]
    end

    Views --> State
    Views --> IPCClient
    IPCClient -->|"Tauri IPC (invoke)"| Cmd
    Cmd --> SessionGuard
    SessionGuard --> App
    App --> Domain
    App --> DB
    App --> Sec
    App --> Backup
    App --> Report
    App --> Log
    App --> Config
    App --> EventBus
    EventBus -->|"Tauri Events (local push)"| State
    Report --> PrintBridge

    DB --> SQLite
    Backup --> SQLite
    Backup --> Att
    Backup --> BakFiles
    Report --> Docs
    Sec --> Att
    Log --> Logs
    Config --> Cfg
```

---

## 3. Struktur Rust Workspace & Frontend yang Dicadangkan

```text
StayCore/
├── Cargo.toml                  # Workspace root (shared versions & lints)
├── Cargo.lock                  # Dikomit untuk bina boleh diulang (reproducible build)
├── crates/
│   ├── staycore-config/        # Pengurusan laluan OS, konfigurasi awal, environment guards
│   ├── staycore-domain/        # Model domain, jenis Money (integer), peraturan overlap, pricing, RBAC enums
│   ├── staycore-security/      # Argon2id, AES-256-GCM, zeroize, session tokens, lockout, PII masking
│   ├── staycore-logging/       # Penulis log teks berasingan (tracing + rotation + redaction)
│   ├── staycore-db/            # Pool SQLite, repositories, SQLx/rusqlite migrations, integrity checks
│   ├── staycore-backup/        # Pipeline .scbak, snapshot konsisten, verify, restore & rollback
│   ├── staycore-report/        # Definisi metrik laporan, templat HTML/thermal, eksport CSV/XLSX
│   └── staycore-app/           # Orkestrasi use-case (service layer), transaksi, pencetus event domain
├── src-tauri/                  # Tauri 2 shell: main.rs, IPC commands, capabilities, installer config
│   ├── capabilities/           # Kebenaran Tauri minimum (principle of least privilege)
│   ├── src/
│   │   ├── commands/           # Satu fail per modul (auth, property, room, guest, reservation, ...)
│   │   ├── state.rs            # AppState (Arc services, active session store dalam memori)
│   │   └── main.rs             # Boot sequence, single-instance lock, lifecycle hooks
│   └── tauri.conf.json
├── src/                        # React + TypeScript Frontend
│   ├── app/                    # Router, layout, theme (Light/Dark), error boundary
│   ├── i18n/                   # en.json (default), ms.json (Bahasa Melayu)
│   ├── components/             # Komponen UI boleh guna semula (StatusBadge, ConfirmDialog, DataTable)
│   ├── features/               # Modul UI sepadan dengan domain (dashboard, calendar, front-desk, ...)
│   ├── lib/                    # IPC client wrapper, formatters (tarikh/masa/mata wang paparan sahaja)
│   └── styles/                 # CSS tokens (Light/Dark palette, WCAG AA contrast, print CSS)
├── docs/                       # Dokumentasi seni bina, DB, keselamatan, backup, panduan pengguna
└── tests/                      # Ujian integrasi merentas-crate & ujian migrasi DB
```

### Sempadan Ketergantungan Crate (Dependency Direction)

```text
src-tauri
   └── staycore-app
          ├── staycore-domain       (tiada dependency DB/Tauri/IO)
          ├── staycore-security     (bergantung pada domain jenis asas sahaja)
          ├── staycore-config
          ├── staycore-logging
          ├── staycore-db           (bergantung pada domain)
          ├── staycore-backup       (bergantung pada db, security, config, logging)
          └── staycore-report       (bergantung pada domain, db, config)
```

> Peraturan keras: `staycore-domain` mestilah **tulen (pure)** tanpa I/O, SQLite atau Tauri supaya peraturan perniagaan (pertindihan tarikh, pengiraan wang, harga, cukai, RBAC) mudah diuji melalui unit test yang pantas.

---

## 4. Aliran Data Kritikal

### 4.1 Aliran Permintaan Standard (Create Reservation)

```mermaid
sequenceDiagram
    actor Staff as Pengguna UI
    participant UI as React Frontend
    participant IPC as Tauri Command Handler
    participant Guard as Session & RBAC Guard
    participant Svc as ReservationService
    participant DB as SQLite Repository
    participant Log as Text Logger
    participant Bus as Event Emitter

    Staff->>UI: Isi borang tempahan & klik Sahkan
    UI->>IPC: invoke("create_reservation", payload)
    IPC->>Guard: Sahkan session token, permission reservation:create & skop property_id
    alt Tidak dibenarkan / Sesi tamat
        Guard-->>IPC: Error (Unauthorized / Forbidden)
        IPC-->>UI: Papar mesej ralat jelas
    else Dibenarkan
        Guard->>Svc: Jalankan use case
        Svc->>Svc: Validate input, tarikh (check_in < check_out), harga snapshot (integer minor units)
        Svc->>DB: BEGIN IMMEDIATE TRANSACTION
        DB->>DB: Semak konflik bilik aktif (overlapping ranges)
        alt Ada konflik bilik
            DB-->>Svc: ConflictError
            DB->>DB: ROLLBACK
            Svc->>Log: [WARNING] [RESERVATION] Conflict detected
            Svc-->>UI: Ralat konflik dengan ID tempahan sedia ada (tanpa bocor PII luar skop)
        else Tiada konflik
            DB->>DB: INSERT reservation, reservation_rooms, reservation_rate_snapshots, audit_events
            DB->>DB: COMMIT
            Svc->>Log: [INFO] [RESERVATION] Created reservation_id=... property_id=...
            Svc->>Bus: Emit "domain:reservation_changed" (property_id, room_ids, date_range)
            Bus-->>UI: Kemas kini Calendar Timeline & Dashboard
            Svc-->>UI: Pulangkan ReservationSummaryDTO
        end
    end
```

### 4.2 Aliran Kemas Kini Operasi Langsung (Live Local Operations Monitor)

- Tiada server luaran atau polling tetap ke DB setiap saat.
- Apabila sebarang transaksi komit (`reservation`, `stay`, `room`, `housekeeping`, `maintenance`, `payment`, `backup`, `eod`), `staycore-app` menerbitkan event Tauri dalaman (contoh: `domain:room_status_changed`, `domain:payment_recorded`, `domain:notification_created`).
- Frontend hanya memuat semula *slice* paparan yang relevan (contoh: hari/minggu pada Room Timeline yang sedang dilihat, atau kiraan kad Dashboard) dengan *debounce* kecil (~150 ms) untuk operasi pukal.

### 4.3 Aliran Mula Aplikasi (Startup Lifecycle)

1. **Single-Instance Lock:** Elakkan dua proses `STAYCORE.exe` menulis secara serentak ke SQLite / fail log yang sama.
2. **Inisialisasi Config & Folder Data:** Kenal pasti laluan `%LOCALAPPDATA%\STAYCORE\` (atau folder custom yang disahkan), cipta struktur subfolder jika tiada, dan semak amaran OS (cth. Windows 10 EOL, cakera hampir penuh, folder berada dalam laluan OneDrive/network drive).
3. **Inisialisasi Text Logger:** Mulakan penulis log asinkron dengan rotation & redaction; pastikan kegagalan menulis log tidak melumpuhkan sistem secara senyap (papar amaran system health).
4. **Inisialisasi SQLite & Integrity Check:**
   - Aktifkan `PRAGMA foreign_keys = ON`, `PRAGMA journal_mode = WAL`, `PRAGMA synchronous = FULL` (atau `NORMAL` dengan pertimbangan ketahanan kuasa — `FULL` disyorkan untuk data kewangan), `PRAGMA busy_timeout = 5000`.
   - Jalankan `PRAGMA quick_check` pada pelancaran (dan `PRAGMA integrity_check` penuh sebelum backup / mengikut jadual).
   - Semak sama ada migrasi pending wujud. **Jika ya:** buat snapshot backup prapemindahan yang selamat ke folder tempatan (`PreMigration/` dengan polisi pembersihan), jalankan migrasi dalam transaksi, dan gagal secara selamat (rollback/halt dengan panduan) jika ralat.
5. **Semak Keadaan Initial Setup:** Jika jadual `users` kosong, kunci semua command operasi dan benarkan UI memaparkan skrin **Initial Setup** (cipta Administrator pertama tanpa e-mel).
6. **Semak Status Backup & Notifikasi:** Kira tempoh sejak backup terakhir berjaya. Jika melebihi jadual yang ditetapkan, jana notifikasi tempatan untuk meminta pengguna menjalankan backup berpassword (Option B).
7. **Buka Tetingkap UI:** Muatkan frontend dengan CSP ketat dan tiada panggilan rangkaian luar.

---

## 5. Strategi Wang, Mata Wang & Tarikh

### 5.1 Pengiraan Kewangan (Tiada Floating-Point)

- Semua nilai wang dalam domain dan DB menggunakan **`i64` minor units** (contoh: `MYR 125.50` = `12550` sen; mata wang tanpa desimal seperti `JPY 1000` = `1000`).
- Maklumat mata wang (`currency_code`, `minor_unit_exponent` contoh `2` untuk MYR/USD/SGD, `0` untuk JPY) disimpan dalam jadual `currencies`.
- Untuk **bayaran mata wang asing**:
  - Simpan `original_amount_minor` + `original_currency_code`.
  - Simpan `fx_rate_scaled` (`i64`, skala `10^8` — contoh `1 USD = 4.45000000 MYR` → `445_000_000`).
  - Simpan `base_amount_minor` (nilai tukaran ke mata wang operasi utama property menggunakan pembundaran *Half Up*, dikira dengan `i128` untuk mengelakkan overflow).
- Pembundaran, diskaun, dan cukai dikira dalam `staycore-domain::money` menggunakan aritmetik `i128` pertengahan dan pengesanan overflow (`checked_*`).
- UI hanya memformat `minor_units` untuk paparan — UI **tidak pernah** menghantar jumlah baki/cukai muktamad untuk dipercayai backend tanpa pengiraan semula.

### 5.2 Tarikh & Zon Masa

- Setiap **property** mempunyai `timezone` IANA (contoh: `Asia/Kuala_Lumpur`).
- **Tarikh penginapan & tempahan (`check_in_date`, `check_out_date`, `business_date`)** disimpan sebagai teks ISO `YYYY-MM-DD` (tanpa jam) supaya tempoh malam konsisten: `check_in_date <= target_date < check_out_date`.
- **Peristiwa masa nyata (`created_at`, `actual_check_in_at`, `paid_at`, `logged_at`)** disimpan sebagai **UTC RFC 3339** (`YYYY-MM-DDTHH:MM:SSZ`) dan dipaparkan mengikut zon masa property atau pilihan sistem.

---

## 6. Struktur Folder Data Pengguna (Windows)

Fail aplikasi dan fail data pengguna diasingkan sepenuhnya:

```text
C:\Program Files\STAYCORE\                  # Read-only; diganti semasa update
├── STAYCORE.exe
└── resources\

%LOCALAPPDATA%\STAYCORE\                    # Data pengguna; TIDAK dipadam semasa update
├── Database\
│   ├── staycore.db
│   ├── staycore.db-wal
│   ├── staycore.db-shm
│   └── PreMigration\                       # Snapshot keselamatan sebelum migrasi skema
├── Backups\
│   ├── Automatic\                          # Backup terjadual yang disahkan pengguna (Option B)
│   └── Manual\                             # Backup manual (.scbak)
├── Documents\
│   ├── Invoices\
│   ├── Receipts\
│   └── Reports\                            # Arkib PDF/CSV/XLSX (pilihan jika diaktifkan)
├── Attachments\
│   ├── PropertyLogos\                      # Tidak sensitif (dihadkan saiz/jenis)
│   ├── RoomImages\                         # Tidak sensitif (dihadkan saiz/jenis)
│   └── GuestDocuments\                     # OPT-IN; fail terenkripsi (.scdoc), tiada plaintext
├── Logs\
│   ├── Current\                            # .log aktif mengikut kategori
│   └── Archive\                            # .log lama / termampat mengikut tarikh
└── Configuration\
    ├── app_paths.json                      # Pilihan lokasi data & konfigurasi bootstrap
    └── local_prefs.json                    # Tema default/bahasa skrin login/remember username sahaja
```

> **Peluasan Linux (masa depan):** Laluan data ditentukan melalui modul `staycore-config` menggunakan abstraksi direktori OS (XDG data home pada Linux, `LOCALAPPDATA` pada Windows) supaya logik perniagaan tidak mengandungi laluan hard-coded Windows.

---

## 7. Seni Bina Logging Teks (Text-Based Logging)

### Kategori Fail Log

- `application.log` — aliran operasi umum & kitaran hayat aplikasi
- `system.log` — konfigurasi, storan, cakera, status OS & health checks
- `authentication.log` — setup awal, login berjaya/gagal, lockout, logout, reset password, recovery
- `reservation.log` — cipta, ubah, batal, reschedule, konflik bilik, waiting list
- `guest.log` — cipta/kemas kini profil, akses dokumen sensitif (hanya ID, bukan nombor dokumen)
- `payment.log` — invois, bayaran, refund, void, EOD closing
- `backup.log` — backup, verify, restore, kegagalan/destinasi tidak tersedia
- `database.log` — migrasi, integrity check, transaksi gagal, tempoh perlahan
- `security.log` — pelanggaran RBAC, cubaan path traversal, kegagalan dekripsi
- `error.log` — agregat semua rekod `ERROR` dan `CRITICAL` untuk triage pantas

### Format Baris Standard

```text
[2026-12-24T08:00:00.123+08:00] [INFO] [AUTH] Login succeeded user_id=01J... username=admin
[2026-12-24T08:05:12.456+08:00] [WARNING] [BACKUP] Backup destination unavailable code=IO_NOT_FOUND
[2026-12-24T08:06:01.789+08:00] [ERROR] [DATABASE] Transaction rolled back code=SQLITE_CONSTRAINT op=create_reservation
```

### Polisi Rotation, Retention & Redaction

- **Rotation:** Harian **atau** apabila fail mencapai `10 MB` (mana lebih dahulu).
- **Archive:** Fail yang di-rotate dipindahkan ke `Logs/Archive/YYYY-MM/` dan boleh dimampatkan dengan `zstd`.
- **Retention:** Default `90 hari` (boleh dikonfigurasi dalam Settings; julat minimum 7 hari).
- **Redaction layer:** Pembungkus `staycore-logging` menapis kunci sensitif (`password`, `hash`, `token`, `secret`, `key`, `id_number`, `passport`, `ic`, `card_number`, `cvv`) dan menyekat logging struktur mentah DTO tetamu/dokumen.
- **Permission Windows:** Folder `Logs\` mewarisi ACL terhad kepada akaun pengguna Windows semasa (dan SYSTEM/Administrators).
- **Log Explorer:** Membaca secara streaming/chunked (termasuk fail dalam `Archive/`) dengan penapis tarikh, modul, severity, dan carian teks — disekat di backend mengikut kebenaran `system:view_logs`.

---

## 8. Seni Bina Print & Report Center

```mermaid
flowchart LR
    Req["Pengguna minta laporan / resit"] --> Perm["Semak RBAC + property scope"]
    Perm --> Query["staycore-db: Query konsisten (snapshot)"]
    Query --> Metrics["staycore-report: Kira metrik + definisi & metadata"]
    Metrics --> Format{"Format Output?"}
    Format -->|"Preview / Print / PDF"| HTML["Render templat HTML+CSS (A4/A5/Letter/Thermal 80mm/58mm)"]
    HTML --> WebViewPrint["Tauri WebView Print Preview / OS Print Dialog / Save as PDF"]
    Format -->|"CSV"| CSV["jana CSV RFC 4180 + formula-injection neutralization"]
    Format -->|"Excel (.xlsx)"| XLSX["jana .xlsx berformat di Rust (tanpa floating-point ralat)"]
    WebViewPrint --> Archive{"Arkib diaktifkan?"}
    CSV --> Archive
    XLSX --> Archive
    Archive -->|"Ya"| SaveDoc["Simpan di Documents/ (dengan penapisan nama fail selamat)"]
```

- Setiap laporan harian/bulanan/tahunan wajib memaparkan: `report_title`, `property_name` (atau "All Properties"), `period_start`–`period_end`, `generated_at` (dengan offset zon masa), `generated_by`, `currency_code`, dan nota ringkas definisi metrik (terutama *Occupancy Rate* dan *Operational Summary vs Full Accounting*).
- Untuk CSV, nilai sel yang bermula dengan `=`, `+`, `-`, `@`, `\t`, atau `\r` dineutralkan (contohnya prefiks `'`) untuk mengelakkan formula injection dalam Excel.

---

## 9. Keputusan & Pengesahan Teknologi (Nota Dependency)

Semasa **Fasa 1**, semua dependency Rust dan npm **mesti disahkan** dengan `cargo` dan dokumentasi rasmi terlebih dahulu:

| Lapisan | Calon Crate / Pakej | Nota Pengesahan Fasa 1 |
|---|---|---|
| Desktop shell | `tauri` v2, `tauri-build` | Semak versi stabil terkini & `capabilities/` minimum (tanpa shell/network tidak perlu). |
| Frontend | `react`, `typescript`, `vite` | Kunci versi LTS/stabil; tiada CDN luar (fon/ikon dibundle secara lokal). |
| Database | `sqlx` (feature `sqlite`) **atau** `rusqlite` | Putuskan satu pilihan utama berdasarkan sokongan **SQLite Online Backup API**, `VACUUM INTO`, *prepared statements*, dan kualiti migrasi. |
| Serialization | `serde`, `serde_json` | Standard ekosistem Rust. |
| Async runtime | `tokio` | Hanya jika diperlukan oleh `sqlx` / tugas latar belakang non-blocking. |
| Tarikh/masa | `chrono` + `chrono-tz` (atau `jiff`) | Pastikan pengiraan DST & zon masa property tepat tanpa bergantung kepada TZ OS sahaja. |
| Logging | `tracing`, `tracing-subscriber`, `tracing-appender` | Bungkus dengan lapisan redaction & kategori fail teks. |
| Kriptografi | `argon2`, `aes-gcm`, `sha2`, `zeroize`, `getrandom`/`rand` | **Penting:** Semak versi stabil terkini & *breaking changes* antara siri `0.5`/`0.6` (`argon2`) dan `0.10`/`0.11` (`aes-gcm`) sebelum menulis kod. |
| Mampatan | `zstd` | Sahkan had nyahmampatan streaming untuk perlindungan decompression bomb. |
| ID unik | `uuid` (v4/v7) atau `ulid` | Gunakan `TEXT` ID tersusun masa (cth. UUIDv7 / ULID) untuk kebolehbacaan log dan pengindeksan B-tree yang cekap. |
| Eksport XLSX | `rust_xlsxwriter` (calon) | Semak sokongan Windows & saiz binary; CSV guna crate `csv`. |
| Pengurusan Laluan OS | `directories` atau `tauri::path` | Guna abstraksi standard OS untuk Windows & Linux. |

---

## 10. Pertimbangan Kebolehkembangan Masa Depan

- **Linux Support:** Hanya `staycore-config`, ACL folder, pemanggilan dialog cetak/simpan, dan packaging installer yang berbeza mengikut OS. Semua crate domain/DB/security/backup kekal *cross-platform*.
- **Mode B (LAN / Server masa depan, di luar skop V1.0):** Kerana `staycore-app` sudah memisahkan use case daripada Tauri IPC dan semua jadual sudah mempunyai `property_id` serta ID global (UUIDv7/ULID), pertukaran lapisan transport/DB pada masa depan tidak merosakkan model domain.
- **Keselamatan Windows 10:** `staycore-config` boleh mengesan versi OS dan memaparkan notis maklumat dalam *System Health* bahawa Windows 10 telah tamat sokongan umum pada 14 Oktober 2025 tanpa menyekat operasi aplikasi.
