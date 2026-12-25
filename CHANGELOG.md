# Changelog

Semua perubahan ketara pada projek STAYCORE akan direkodkan dalam fail ini.

## [Unreleased] — V1.0 Development

### Phase 0 — Perancangan & Spesifikasi
- Menambah `docs/REQUIREMENTS_REVIEW.md`
- Menambah `docs/ARCHITECTURE.md`
- Menambah `docs/DATABASE.md`
- Menambah `docs/SECURITY_THREAT_MODEL.md`
- Menambah `docs/BACKUP_FORMAT.md`
- Menambah `docs/IMPLEMENTATION_PLAN.md`

### Phase 1 — Asas Repositori, Rangka Rust/Tauri & Frontend Foundation
- Menambah `.gitignore`, `LICENSE` (MIT), `README.md`, `CONTRIBUTING.md`, `SECURITY.md`, dan `CHANGELOG.md`.
- Menyediakan rangka Rust Modular Monolith workspace (`crates/*`) dan shell Tauri 2 (`src-tauri/`) dengan CSP ketat & capabilities minimum.
- Membina asas frontend React + TypeScript + Vite dengan Light/Dark Mode, i18n (`en` default & `ms`), dan sistem `StatusBadge` (warna + ikon + label).

### Phases 2–15 — Teras Backend, IPC, UI Operasi & Pengesahan
- Melengkapkan `staycore-config`, `staycore-logging` (log teks `.log`, rotasi 10 MB, arkib, redaction), `staycore-domain` (integer minor units, FX `10^8`, Round Half Up, RBAC, occupancy), `staycore-security` (Argon2id, AES-256-GCM, HMAC-SHA256, Luhn PAN guard), `staycore-db` (skema SQLite penuh, trigger anti-overlap, snapshot `VACUUM INTO`), `staycore-backup` (format `.scbak` v1, Option B), `staycore-report` (CSV selamat, `.xlsx`, HTML preview), dan `staycore-app` (perkhidmatan operasi & kewangan).
- Menyambungkan 46 perintah Tauri 2 IPC dalam `src-tauri/src/main.rs` bersama event lokal `staycore:data_changed`.
- Membina UI desktop lengkap (Initial Setup + Recovery Codes, Login, Dashboard gabungan/per-property, Properties & Rooms, Guests, Calendar Room Timeline 14 hari & Front Desk, Billing/FX Payments, Housekeeping/Maintenance/Expenses/EOD, Print & Report Center, Backup `.scbak` Option B, Staff, Log Explorer & System Health).
- Menambah `docs/BACKUP.md`, `docs/SECURITY.md`, dan `docs/USER_GUIDE.md`.
- Pengesahan: `npm run typecheck`, `npm run lint --max-warnings 0`, `npm run build`, `cargo test --workspace` (**26 lulus, 0 gagal**), dan `cargo build -p staycore-desktop` berjaya.
