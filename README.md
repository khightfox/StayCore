# STAYCORE

**Open-Source Offline Hospitality Management System (PMS)**  
*Powerful Hotel & Homestay Management. Free, Private, and Offline-First.*

![License](https://img.shields.io/badge/license-MIT-blue.svg)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4.svg)
![Mode](https://img.shields.io/badge/mode-100%25%20Offline-16a34a.svg)

**STAYCORE** is a free, open-source, standalone Windows desktop Property Management System built for **hotels, resorts, homestays, guesthouses, and motels**. Everything runs **100% locally** on your computer — **no cloud subscription, no mandatory email account, no telemetry, and no arbitrary room/user limits.**

---

## Key Features

- **Executive Dashboard** — Live room occupancy donut, 7-day occupancy trend, today's arrivals/departures, revenue overview, room floor status tiles, recent activities, and quick actions.
- **Reservation Calendar & List** — Interactive monthly grid and list view with live availability checks, arrival markers, occupancy progress bars, collapsible summary/bookings/legend panels (`Window → View`), and full Check-in / Check-out / Invoice / Cancel dialogs.
- **New Reservation** — Property filter, live double-booking prevention, quick night presets (`1–7 Nights`), custom nightly rate & discount, estimated total calculation, special request chips, booking status (`Confirmed` / `Pending` / `Waitlist`), and optional automatic invoice creation.
- **Complete Guest Management** — Registration card profiles with **General, Sabah & Sarawak, and Federal titles/honorifics**, gender, date of birth, dual phone, company, full address, encrypted ID/passport storage (hidden/masked in the UI), emergency contact, vehicle plate number, room preferences, and stay history.
- **Room Management** — Full CRUD for **Room List**, **Room Types**, **Room Plan (Floor)**, and **Room Status** board, plus bed type, bed count, room size (`m²`), view type, smoking policy, amenities chips, and booking history.
- **Rate, Pricing & Tax Rules** — Room type base rates and full **Add / Edit / Remove** for percentage (`%`) or fixed tax/service charge rules (historical invoices stay protected).
- **Billing, Payments & Refunds** — Invoices, multi-currency payment recording (exact integer math, zero floating-point rounding bugs), **Add & Manage Charges** (with remove support), discounts (percentage or fixed), detailed refund workflow, and folio view.
- **Official Printing & PDF Export** — Branded **A4 / A5 / Letter** and **Thermal 80mm / 58mm** hotel invoices, official payment receipts, and real offline `.pdf` export (using local Microsoft Edge or Google Chrome).
- **Reports Center & Print & Documents** — 7 real-data reports (*Daily Summary, Revenue & Invoices, Payments Collection, Reservations, Expenses, Unpaid Balances, Tax & SST*) with date presets, formatted preview, data table, **Print Now**, **Save PDF**, **Export CSV**, and **Export Excel (`.xlsx`)**, plus a dedicated **Saved Files** browser.
- **Housekeeping, Maintenance, Inventory & Expenses** — Daily operations, automatic check-out cleaning tasks, maintenance tickets, stock alerts, expense tracking, and End-of-Day closing.
- **Encrypted Backups (Option B)** — Create and verify encrypted `.scbak` archives (default folder: `My Documents\StayCore\Backup`) with native folder browsing. Backup passwords are requested every time and **never stored**.
- **Security Hardening** — Local authentication with Windows DPAPI `Save Login`, role-based permissions, one-time recovery codes, automatic redaction in activity logs, strict offline CSP, no external network calls, and **DevTools disabled** in release builds.

---

## Installation (Windows)

1. Download and run **`STAYCORE-Setup-v1.0.0.exe`**.
2. Follow the setup wizard (choose install folder and optional Desktop shortcut).
3. Launch **STAYCORE** from your Start Menu or Desktop icon.
4. On first launch, create your local administrator account and **save the 6 one-time recovery codes offline**.

> **Data Safety Note:** Your hotel database, logos, exported PDFs, and backups are stored separately from the application files so **updating or uninstalling STAYCORE does not delete your data**.
> - App Data: `%LOCALAPPDATA%\STAYCORE\`
> - Default Manual Backups: `My Documents\StayCore\Backup\`

---

## System Requirements

- **OS:** Windows 10 (64-bit) or Windows 11 (64-bit)
- **WebView2 Runtime:** Pre-installed on Windows 11 (and most Windows 10 systems via Microsoft Edge)
- **Optional (for direct PDF export):** Microsoft Edge or Google Chrome installed locally

---

## Building from Source

### Prerequisites
- **Rust toolchain** (`rustup`, `rustc`, `cargo`)
- **Visual Studio Build Tools 2022** (*Desktop development with C++* + Windows SDK)
- **Inno Setup 6** *(optional — only needed to build the Windows installer `.exe`)*

### Run Tests & Build Release Binary
```powershell
cargo test --workspace
cargo build --release -p staycore-ui
```

The release executable will be created at:
```text
target\release\staycore-ui.exe
```

### Build Windows Installer (`.exe`)
```powershell
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer\STAYCORE.iss
```
Installer output:
```text
dist-installer\STAYCORE-Setup-v1.0.0.exe
```

---

## Honest Limitations & Security Notes

- **Windows 10 End of Support:** Standard Windows 10 support ended on October 14, 2025. STAYCORE still runs on Windows 10/11, but running a currently supported OS with full-disk encryption (e.g. BitLocker) is strongly recommended.
- **Offline Standalone Only:** Designed for single-computer local use. Do not place active database files inside OneDrive/Google Drive/network shares.
- **Forgotten Backup Password:** Under **Option B**, there is no backdoor or recovery for encrypted backup passwords. Store your backup password safely offline.
- **Manual Payment Recording:** Card, bank transfer, and e-wallet entries are manual bookkeeping records; there is no online payment gateway integration.

---

## Support & Donations ❤️

STAYCORE is **free and open source**, built with a lot of time and hard work so hotels and homestays can run a reliable PMS without monthly fees.

All features remain **100% free**. If STAYCORE saves you time or helps your business, a voluntary donation is deeply appreciated to support ongoing maintenance, bug fixes, and new features!

### Malaysia — Touch 'n Go eWallet / DuitNow QR
- **Recipient Name:** `IDWON BIN SIBIN` *(please verify recipient name before transferring)*
- Scan with any Malaysian banking app or eWallet supporting DuitNow QR:

<img src="assets/donate_duitnow_qr.jpg" alt="STAYCORE Official DuitNow QR — IDWON BIN SIBIN" width="260" />

### International — GitHub Sponsors
- **GitHub Repository:** https://github.com/khightfox/STAYCORE
- **GitHub Sponsors:** https://github.com/sponsors/khightfox *(available once enabled on GitHub)*

More details in [DONATE.md](DONATE.md). You can also support STAYCORE for free by sharing it with other property owners, reporting bugs, or contributing via [CONTRIBUTING.md](CONTRIBUTING.md).

## Contributing & Security

- Offline software updates check via **Help → About STAYCORE → Check for Updates** (manual only, never runs automatically)
- Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md).
- To report a security issue privately, see [SECURITY.md](SECURITY.md).
- Full project history: [CHANGELOG.md](CHANGELOG.md).

## License

Released under the open-source **[MIT License](LICENSE)**.  
Copyright (c) 2026 STAYCORE Contributors.
