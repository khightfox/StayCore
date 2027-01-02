# Changelog

Semua perubahan ketara pada projek StayCore akan direkodkan dalam fail ini.

## [1.0.10] — 2027-01-02 (Stable Production Release)

### Security & Multi-Property Isolation Hardening
- **Blocked Cross-Property IDOR & Metadata Leaks:** Verified property ownership on maintenance room assignments (`create_maintenance_request` / `update_maintenance_status`), room-type references (`create_room`, vouchers), and custom expense categories (`record_expense`), and prevented cross-property voucher lookups from leaking voucher details or other property names.
- **Strict Global-Scope Controls:** Enforced full multi-property access (`all_properties_access`) on full-database backups (`run_encrypted_backup`, `run_yearly_archive_backup`, `run_auto_exit_backup`), storage metrics, DB compaction, backup verification/restore, global guest document cleanup, property creation, and force-deletion.
- **File Path, SVG XSS & Subprocess Defenses:** Rejected Windows drive-relative logo paths and SVG/SVG-data-URL logos across the app and all 5 print HTML templates; strictly confined managed guest document deletion inside `GuestDocuments/` via canonicalization; filtered Dashboard Recent Activity events by user role permissions; pinned updater downloads strictly to `khightfox/StayCore` (with 150 MiB limit and bounded timeouts); hardened all native Windows file/folder pickers to pass arguments strictly via environment variables.

### Financial, Concurrency & Reliability Fixes (SRE Audit)
- **Fixed Checked-In Room Move (`reschedule_segment`):** Corrected old-room status transition to `cleaning` (`housekeeping_state = 'dirty'`) instead of an invalid operational status, rebuilt nightly rate snapshots on room/date changes, and blocked booking or check-in to inactive, Maintenance, or Out-of-Service rooms.
- **100% Accurate Tax Recalculation & Payment Guards:** Always attach active percentage tax rules (e.g. SST 8%) on invoices—even when initially 100% discounted—so later charge additions or voucher/discount removals automatically recalculate SST accurately. Prevented invoice overpayments, double payments, voiding invoices with unrefunded payments, deleting voided invoices, and applying discounts below payments already collected.
- **Atomic Transactions & Crash-Safe Backups/Restore:** Eliminated TOCTOU race conditions across check-in/out, payments, refunds, invoice edits, voucher redemptions, and recovery codes (verified under 8-thread concurrency stress). Hardened Windows SQLite restore (`write(true)` `sync_all()` + bounded sharing-lock retries), atomic `.tmp` + `fsync` + rename snapshots/backups, fail-closed boot on corrupted `guest_index.key`, and Chromium PDF watchdog cleanup (`taskkill /T /F`).

### UI & Usability Polish (513 / 513 Buttons Audited)
- **New Reservation & Pricing:** Supported cross-property booking submission and overlap checks even when the global property filter is active, labeled and disabled Maintenance/OOS rooms in the room selector, cleared stale voucher previews on guest change, and filtered Room Type Base Rates by the selected property and currency.
- **Billing, Calendar & Guests:** Added live foreign-currency (FX) base conversion preview and overpayment guard in **Record Payment**; excluded `cancelled` and `no_show` bookings from Calendar occupancy percentages and arrival/departure counts; added click-outside/Escape dismiss, a **Clear** option, and clean empty-state preservation in **Add/Edit Guest** & **Nationality Picker**; protected all **Save PDF** buttons against accidental double-clicks; fixed housekeeping `"ready"` filter in post-login checking; and added graceful fallback recovery if background preload/exit workers disconnect.

### Automated Verification
- **50 / 50 Automated Tests Passed (100%):** Includes full 10-year scale benchmarks (2,500 guests, 1,200 bookings, 1,000 invoices, 900 payments), 6-role RBAC & injection red-team tests, 8-thread concurrency race simulations, and crash/tampered-backup resilience tests (`0` Clippy errors, `0` unsafe blocks, `0` floating-point financial arithmetic).

## [1.0.9] — 2027-01-01

### Improved
- **Cleaner In-App Update Panel:** Removed the **Open Release Page** button from **Help → About StayCore → Check for Updates** so users see a cleaner direct **Download Update** and **Install Now** flow.

## [1.0.8] — 2027-01-01

### Added & Improved
- **Upgraded Post-Login System Checking & Diagnostics:**
  - Deepened startup reliability verification with relational link consistency checks (`PRAGMA foreign_key_check`), real write-access probes on both the local StayCore data folder and default Backup folder, live session verification, guest search security key check, database size reporting, and core operational table checks.
  - Eliminated silent error swallowing during workspace preloading — restricted staff roles display cleanly as *Scoped to your role*, while real database or storage errors surface honestly at the failing step with **Retry Checks** and **Back to Sign In**.
  - Redesigned the post-login verification screen to match the sleek **Royal Blue `StayCore`** Login identity with live per-step summaries, completion timer, non-blocking **Warning (`!`)** notices (e.g., backup overdue reminder), a **Re-check** button, and snug compact window sizing (`508 × 444`) with zero wasted whitespace.
- **Spacious Add / Edit Guest Profile Dialog & Nationality Picker:** Expanded the **Add / Edit Guest Profile** modal (`960px` wide, `76vh–92vh` tall) with generous padding and a wider, unclipped searchable **Nationality** dropdown (`340px` width, `270px` list height).
- **Display Name in Bottom Status Bar:** Replaced the raw login username in the bottom-left status bar with the logged-in user's **Display Name** (e.g., `● Idwon Sibin (Administrator)`).

### Fixed
- **Calendar-Year Determinism in Multi-Year Archive Tests:** Anchored test invoice issue dates to `2026-12-28` so multi-year storage breakdown tests stay deterministic across calendar year rollovers (`2027+`).

## [1.0.7] — 2026-12-31

### Fixed
- **Dashboard Stuck on `"Loading dashboard..."` (Fresh Install / All Properties View):** Fixed a SQL parameter count mismatch in `dashboard_summary` when viewing **All Properties** (`property_id = None`), which caused the Executive Dashboard to stay on `"Loading dashboard..."` after fresh installation or login.
- **Dashboard Error Visibility & Auto-Recovery:** Post-login verification now surfaces dashboard load errors clearly instead of silently continuing with empty state, and **Dashboard** includes automatic retry plus a **Reload Dashboard** fallback button.
- **Automated Regression Guard:** Added fresh-install (`0 properties`) and populated `dashboard_summary(None)` checks directly into the automated **Master Brain** test suite.

## [1.0.6] — 2026-12-31

### Licensing & Branding
- **Official Freeware License (All Rights Reserved):** Transitioned StayCore from MIT Open Source to the official **StayCore Freeware End-User License Agreement (All Rights Reserved)** across the application (**About StayCore**), Windows installer, and documentation — 100% free to download and use for hotels, resorts, homestays, and guesthouses with every feature unlocked.
- **Refined Compact Login Window & Royal Blue Wordmark:** Replaced the full-screen startup Login view and blue banner box with a sleek, compact, centered Windows frame featuring a clean **Royal Blue `StayCore`** wordmark + **`Hotel & Guest Management System`** subtitle (no outer box-in-box border) that automatically expands to full screen upon entering the Dashboard.
- **Cleaner Window Title & About Dialog:** Simplified the Windows title bar to **`StayCore`** and removed the manual GitHub repository source editor row from **Help → About StayCore**.

### Master Brain Button Audit & Functional Fixes (513 / 513 Buttons Verified)
- **Automated Master Brain Verification Suite:** Audited all 513 `<button>` elements and 35 `<form>` elements across all 9 UI modules (`0` dead buttons, `0` accidental form-submit traps) and added permanent automated Master Brain regression tests.
- **Removed 200-Record Scale Limits:** Eliminated 200-row caps in **Invoice Preview / Print**, 3 Financial Reports (**Revenue & Invoices**, **Expenses**, **Unpaid Balances**), and **Calendar / Check-Out / Invoice / Refund** modals; sorted **Activity & Logs ("All Categories")** chronologically descending before truncation.
- **Multi-Property & Workflow Fixes:** Fixed multi-property room/room-type loading in **New Reservation** and **Add Room**, fixed **Monthly Closing Statement History → Save PDF** targeting the opened historical month, protected `Edit Room` nightly override from overwriting Room Type rates, added **Cancel Booking** confirmation in Calendar & **Delete Voucher** confirmation, enforced EOD lock on deleting additional invoices, prevented housekeeping `Mark Ready` from overwriting `occupied` rooms, preserved `id_doc_type` updates on guest edits, fixed **Reports → Data Table → Print Now** hidden iframe rendering, and elevated global error/status toasts (`z-index: 3000`) above all modal backdrops.

### Production Stability, Zero-Freeze & Security Hardening (Stability Audit Grade A)
- **Zero-Freeze Desktop Performance:** Eliminated synchronous UI-thread PowerShell DPAPI calls in **Login** and **Support Signer**, moved **Backup & Restore** storage scans off the render loop, moved all 8 **Save PDF** buttons to background threads with a **30-second headless Chromium watchdog timeout**, and hardened all 5 native Windows file/folder pickers with UTF-8 output and `TopMost` parent windows.
- **Atomic Database Restore & New-PC Backup Portability:** Hardened `replace_from_snapshot` with `PRAGMA wal_checkpoint(TRUNCATE)`, `fsync`, two-phase atomic rename with rollback, schema downgrade guard, and `PRAGMA temp_store = FILE` during `VACUUM`. Packaged `guest_index.key` inside encrypted `.scbak` archives so guest ID numbers remain readable after restoring onto a brand-new PC.
- **Hardened RBAC, Sessions, WebView & Updater:** Strengthened RBAC/property-scope/EOD isolation on guest force-delete, booking cancel, voucher editing, dashboard KPIs, global search, and room rescheduling; revoked active sessions on every password reset path; added `"sandbox": "allow-same-origin allow-modals"` to all 8 print preview iframes; fixed Windows UAC elevation (Error 740) when launching downloaded updates; and enabled `overflow-checks = true` + `lto = "thin"` in release builds (`0 unsafe`, `0 .unwrap()/panic!()`, `0 Clippy errors`, `43 / 43 tests passed`).

## [1.0.5] — 2026-12-31

### Added & Improved
- **Delete Additional Invoice (Original Invoice Protected):** Added safe **Delete** actions for additional / duplicate unpaid invoices inside **Existing Invoice(s)**, **Reservation Details**, and **Billing & Payment** (with confirmation dialog, automatic voucher reversal, and `invoice.delete` audit logging). The **Original** invoice for each reservation is clearly badged (`Original`) and strictly protected as **edit-only** (both in the UI and backend), and invoices with recorded payments cannot be deleted.
- **Searchable Nationality Picker (195+ Countries):** Replaced the plain nationality code field in **Guest Registration & Profile** with an instant searchable dropdown covering 195+ nationalities (searchable by country name, nationality, or ISO code, with clean friendly display).
- **Room Rate Consistency Lock:** In **New Reservation**, **Rate / Night** is now automatically read-only whenever a room's rate is already configured in **Room Management** (enforced in both UI and backend) so booking rates stay consistent with official room pricing.
- **Cleaner Print Layout (Invoices, Receipts, Reports & Voucher Cards):**
  - Removed browser print headers and footers (`date/time`, `Dioxus app`, URL) across all print templates via `@page { margin: 0; }` with proper print body margins and `document.title = 'StayCore'`.
  - Fixed spacing and alignment in the printed invoice totals summary (`TOTAL`, `TOTAL PAID`, `BALANCE DUE`) and kept voucher discount amounts cleanly on a single line.
  - Updated print footer wording to match the unified **StayCore** brand identity.
- **Tidied Interface & Clearer Labels:** Removed the bottom-left sidebar status box (`System : Ready / Storage : Local`) for a cleaner sidebar, improved **Add Floor** form labels (`Floor Number` & `Floor Name`) to plain everyday language, and highlighted selected **Refund Reason** quick-select chips.

### Fixed
- **Refund & Preset Chip Form Validation:** Fixed an issue where clicking a quick-select preset chip (such as `Booking Cancelled` in **Issue Refund**) after an empty submit left the previous validation error (`Please enter Reason.`) stuck on the input field — stale custom validation messages now reset automatically before any form button click or `Enter` submit across the entire app.

## [1.0.4] — 2026-12-31

### Added & Improved
- **New Brand Identity (`StayCore — Hotel & Guest Management System`):** Updated application branding consistently across the window title, Login screen, Initial Setup, sidebar header, status card (`Storage : Local`), About dialog, installer, and documentation — removing redundant "Offline" identity tags for a cleaner, more professional hotel PMS identity.
- **Complete Vouchers System (System-Wide Integration):**
  - Added a dedicated **Vouchers** menu (Left Sidebar, Icon Ribbon, **Operations → Vouchers**, and Dashboard quick action with live active voucher count).
  - Supports **Percentage Discount (%)** (with optional Max Discount Cap), **Fixed Amount / Gift Vouchers**, and **Complimentary Free Night(s)**, plus validity dates, total & per-guest usage limits, minimum spend, minimum nights, property scope, room type restrictions, and exclusive guest assignment.
  - Added **Bulk Generate (1–100 Unique Codes)** for events and corporate gifts, **Quick Voucher Verification** for front desk, **Redemption History** (with clickable jump to linked invoices), and **Printable Official Hotel Voucher Cards** (**A5 / A4 / Letter / Thermal 80mm & 58mm**) with **Print Now** and **Save PDF**.
  - Integrated seamlessly into **New Reservation** (live validation & net estimated total), **Create Invoice from Reservation** (automatic carry-over without double-counting), **Billing & Payment / Folio** (direct **Voucher** redemption + automatic `Paid` status on 100% voucher coverage), **Reservation Details**, **Reports Center** (new 8th **Vouchers & Discounts** report with PDF/CSV/Excel export), **Global Search**, **Activity Logs**, and `.scbak` backups.
  - Automatic usage reversal: cancelling a reservation, voiding an invoice, or removing a voucher discount line automatically reverses the redemption and restores remaining usage (including single-use vouchers back to `Active`).
- **Auto-Calculated Monthly Closing & End-of-Day Closing:**
  - Added **Monthly Closing (Auto-Calc)** inside **Expenses & Closing** (and **Reports → Monthly Closing (Auto-Calc)**) that automatically calculates bookings, invoiced revenue, discounts, tax/SST, collections by payment method, refunds, operational expenses by category, and net cash surplus, with printable/PDF **Monthly Closing Statement**, month lock protection, closed-months history, and Admin **Reopen Month** with mandatory audit reason.
  - Upgraded **End-of-Day Closing** with automatic expected cash preview, **End-of-Day Closing History**, and Admin **Reopen Date** with mandatory audit reason.
- **Clickable Reservation Details Modal:** Clicking any **Guest Name** or **Reservation No.** in **Reservation List** now opens a full **Reservation Details** dialog showing guest profile details, stay dates, check-in/out & key card info, applied voucher badge, nightly frozen rate breakdown, linked invoices (with direct jump to Billing), and contextual stay actions.
- **Cleaner Sidebar Grouping & Natural Validation Messages:**
  - Grouped **User Management**, **Activity Logs**, and **Backup & Restore** under a collapsible **Administration** section, and set all sidebar tree groups collapsed by default on launch.
  - Replaced technical browser validation tooltips with clear, human-friendly hospitality messages across all forms.

### Fixed
- **Issuing Invoices & Payments After End-of-Day Closing (Night Audit Rollover):** Resolved the error blocking new invoices, payments, and refunds after today's End-of-Day Closing was completed — StayCore now automatically rolls new transactions forward to the next open business date (standard hotel Night Audit behavior) so late-night guests immediately receive invoices and receipts without altering already-closed day totals.

## [1.0.3] — 2026-12-30

### Added & Improved
- **Searchable Guest Picker & Inline Quick Add Guest:** Replaced the plain guest dropdown in **New Reservation** with an instant live search picker supporting **name, phone (with or without dashes), last 4 digits of IC/Passport, guest code (`GST-...`), company, and vehicle plate**, showing recent guests first, supporting `Enter`/`Esc` keyboard shortcuts, and including an inline **`+ Quick Add Guest`** card to register walk-in guests directly inside the booking modal.
- **Collapsible Guest Profile Modal:** Reorganized **Add / Edit Guest Profile** into 4 smooth collapsible accordion sections (**Personal Details** open by default; **Contact & Company**, **Address**, and **Identity, Emergency & Preferences** collapsed with live filled-field previews), plus guest code badge, **Expand All / Collapse All**, and toggleable preference chips.
- **Exit Without Backup Option:** Added an **Exit Without Backup** choice alongside **Cancel (Stay Open)** and recommended **Backup & Exit** on the **Exit StayCore?** confirmation dialog.
- **Long-Term 10-Year Data Scalability (Multi-Year Filters & Pagination):** Upgraded **Guest Management**, **Reservation List**, **Invoices**, **Payments / Payment Transactions**, and **Expenses** to query local storage directly with **Period / Year filters** (`All Years`, `Active / Last 90 Days`, and dynamic historical years), live search, configurable page sizes (`25 / 50 / 100 per page`), and full pagination — eliminating legacy 200-record display limits and keeping refreshes fast even across 10 years of hotel operations (`400` to `50,000+` guests).
- **Multi-Year Calendar Range Loading:** Reservation Calendar now loads bookings cleanly for any viewed past or future year while keeping workspace refreshes lightweight.
- **Guest Soft Archive & Restore:** Added **Active Guests** / **Archived Guests** views with one-click **Archive** and **Restore** controls in **Guest Management** so inactive guests stay out of daily front-desk searches while preserving 100% of their historical reservations, invoices, and payment receipts (with automatic protection against archiving checked-in guests).
- **Long-Term Storage Maintenance, Year-End Archive & PDPA Scan Cleanup:** Added a dedicated maintenance panel inside **Backup & Restore** featuring live storage size overview, yearly record breakdown, one-click **Optimize & Compact Storage**, labeled **Year-End Archive (`STAYCORE_YEAREND_YYYY_*.scbak`)** for 7-year accounting/LHDN retention, and optional admin-confirmed **Old Guest ID / Passport Scan Cleanup (PDPA)** that removes old stored scan attachments without touching guest profiles, stays, invoices, or receipts.

### Fixed
- **Guest Profile Updates Past 200 Guests:** Fixed `update_guest` and `create_guest_full` to resolve guests directly by ID instead of scanning a 200-row slice, ensuring editing guests in large hotel directories never fails.
- **Historical Invoice Payment History:** Billing invoice payment history now loads directly per invoice rather than relying on a capped recent-payments window.

## [1.0.2] — 2026-12-28

### Added & Improved
- **Full Encrypted Backup Restore (`.scbak`):** Added real end-to-end **Restore from Backup (`.scbak`)** on both the **Initial Setup** screen (for moving to a new computer or after reinstalling Windows) and the **Backup & Restore** screen (with automatic `PreRestore` safety snapshot, atomic database replacement, schema migration support, logo/attachment restoration, and automatic sign-out).
- **Backup Logos & Attachments:** Encrypted `.scbak` backups now automatically bundle property logos, room images, and encrypted guest documents alongside the database snapshot.
- **Transparent Offline Support Password Recovery (Ed25519 + X25519 Sealed-Box):** Added optional public-key challenge-response password recovery for owners who forget both password and all 6 recovery codes — generates encrypted `.screq` request files (hiding raw request codes on screen and in files), supports single-use PC-bound 24-hour reset tokens, and includes an owner-controlled On/Off switch in **System Settings**.
- **Save One-Time Recovery Codes to Text & Regenerate Codes:** Added **Save Codes to Text (`.txt`)** on the One-Time Recovery Codes screen plus **Generate 6 New Recovery Codes** (with password confirmation) inside **User Management**.
- **User Management Password & Status Controls:** Added administrator **Reset Password** modal and **Activate / Deactivate** controls for staff accounts (with self-deactivation protection).
- **Delete Guest:** Added safe **Delete Guest** in both the **Edit Guest Profile** modal (upgraded with fixed header/footer) and the **Guest Management** table, showing linked record counts, requiring confirmation when linked records exist, and releasing any occupied room back to `Available`.
- **Automatic Invoice Removal on Booking Cancel:** Cancelling a reservation now automatically removes its linked invoices cleanly in one transaction, with clear warnings and audit log entries, and blocks creating invoices for cancelled bookings.
- **Maintenance Completion & Room Recovery:** Added **Start Work**, **Mark Completed**, **Cancel**, and **Reopen** actions plus status filter tabs in **Maintenance**; completing or cancelling the last active ticket automatically restores `Maintenance` / `Out of Service` rooms back to `Available`.
- **Calendar Invoice Flow & Sticky Notifications:** Clicking **Create Invoice** / **Open Invoice** in the Calendar booking modal now opens **Billing & Payment** directly on that invoice, shows existing invoice status inside the modal, and displays notifications in a fixed dismissible banner below the tab strip so alerts are never scrolled out of view.

### Fixed
- **Startup Console Flash Removed:** Eliminated the brief (~1s) command prompt flash on startup on Windows by applying `CREATE_NO_WINDOW` to the OS version check.
- **Maintenance Priority Constraint Error:** Fixed `Priority` dropdown values (`Low`, `Normal`, `High`, `Critical`) and added backend normalization so submitting maintenance tickets no longer triggers a database constraint error.
- **Unique Guest Code Generation:** Switched `GST-XXXXXXXX` guest code generation to OS CSPRNG random bytes to prevent collisions when creating multiple guests rapidly.
- **Default Staff Role Selection:** Fixed default role selection in **User Management** (`receptionist`) so creating a staff user without changing the dropdown works smoothly.

## [1.0.1] — 2026-12-27

### Added & Improved
- **UI Animation System:** Added native offline CSS animations (`animations.css`, `transitions.css`, `components.css`) with full `prefers-reduced-motion` accessibility support and viewport-safe modal rendering.
- **Post-Login Reliability Check & Workspace Preloader:** Added a 6-stage verification & preload screen after Sign In (data integrity, storage readiness, properties/rooms, guests/reservations, billing/operations, dashboard/backups) with an **Enter StayCore** confirmation button.
- **Safe Exit & Automatic Backup:** Added an **Exit StayCore?** confirmation alert when clicking window `X`, `Alt+F4`, or **File → Exit StayCore**, followed by an animated 4-stage automatic local safety backup & checksum verification before closing.
- **Delete Property & Tidied Modal:** Added safe **Delete Property** with linked-record impact counts and confirmation, plus fixed header/footer layout and aligned action buttons in **Edit Property Profile & Letterhead**.
- **Report Loading & Non-Blocking Exports:** Added skeleton + spinner loading animations when generating reports and non-blocking background export progress for PDF, CSV, and Excel (`.xlsx`).
- **Payments Guest Name & Payment Details:** Added **Guest Name** and **Invoice** columns to **Payments / Payment Transactions** and a clickable **Payment Details** modal with receipt preview, PDF export, and invoice jump.
- **Cancel Check-in:** Added **Cancel Check-in** in Reservation Calendar, Front Desk, and Reservation List to safely revert accidental check-ins back to `Confirmed`.
- **Maximized Startup:** Window now launches maximized by default for full hospitality dashboard visibility.

## [1.0.0] — 2026-12-25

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
