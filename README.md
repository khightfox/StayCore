# StayCore

**Hotel & Guest Management System**  
*Complete Hotel, Resort & Homestay Management. Free to Use, Fast, and Private.*

![License](https://img.shields.io/badge/license-Freeware%20(All%20Rights%20Reserved)-1d4ed8.svg)
![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4.svg)
![Storage](https://img.shields.io/badge/storage-100%25%20Local-16a34a.svg)
![Version](https://img.shields.io/badge/latest-v1.0.10-7c3aed.svg)

> 🌐 **Official Download Website:** **https://khightfox.github.io/StayCore/**  
> ⬇️ **Direct Windows Installer:** **[Download StayCore-Setup-v1.0.10.exe](https://github.com/khightfox/StayCore/releases/latest/download/StayCore-Setup-v1.0.10.exe)**

**StayCore** is a free standalone Windows desktop Property Management System built for **hotels, resorts, homestays, guesthouses, and motels**. Everything runs **100% locally** on your computer — **no cloud subscription, no mandatory email account, no telemetry, and no arbitrary room or user limits.**

---

## Screenshots

*(Displayed with fictional demo hotel data.)*

| Dashboard | Reservation Calendar |
| :---: | :---: |
| <img src="assets/screenshots/01-dashboard.png" alt="StayCore Dashboard" width="100%" /> | <img src="assets/screenshots/02-calendar.png" alt="StayCore Reservation Calendar" width="100%" /> |

| Room Management | Billing & Payment |
| :---: | :---: |
| <img src="assets/screenshots/03-rooms.png" alt="StayCore Room Management" width="100%" /> | <img src="assets/screenshots/04-billing.png" alt="StayCore Billing & Payment" width="100%" /> |

| Reports Center | Guest Management |
| :---: | :---: |
| <img src="assets/screenshots/05-reports.png" alt="StayCore Reports Center" width="100%" /> | <img src="assets/screenshots/06-guests.png" alt="StayCore Guest Management" width="100%" /> |

---

## Key Features

- **Executive Dashboard** — Live room occupancy donut, 7-day occupancy trend, today's arrivals/departures, revenue overview, room floor status tiles, recent activities, active vouchers count, and quick actions.
- **Reservation Calendar & Clickable Reservation Details** — Interactive monthly grid and paginated multi-year list view with live availability checks, arrival markers, collapsible side panels (`Window → View`), clickable **Guest Name / Reservation No.** detail modal, and full Check-in / Check-out / Invoice / Cancel dialogs.
- **Fast New Reservation** — Live searchable guest picker (name, phone, IC last 4 digits, guest code, company, vehicle plate), inline **`+ Quick Add Guest`**, live double-booking prevention, quick night presets (`1–7 Nights`), custom nightly rate & discount, optional **Voucher Code** validation, special request chips, and optional automatic invoice creation.
- **Complete Guest Management (10-Year Scalable)** — Collapsible registration card profiles with **General, Sabah & Sarawak, and Federal titles/honorifics**, dual phone, company, full address, encrypted ID/passport storage (masked in UI), emergency contact, vehicle plate, room preferences, stay history, and **Soft Archive / Restore**.
- **Room Management** — Full management for **Room List**, **Room Types**, **Room Plan (Floor)**, and **Room Status** board, plus bed type, bed count, room size (`m²`), view type, smoking policy, amenities chips, and booking history.
- **Vouchers & Promotions** — Percentage discount (`%`), fixed-amount gift vouchers, and complimentary free-night vouchers with **Bulk Generate (1–100 unique codes)**, live validation in **New Reservation** & **Billing**, printable official **Voucher Cards (PDF)**, **Quick Verify Code**, automatic usage reversal on cancel/void/remove, and full redemption history.
- **Rate, Pricing & Tax Rules** — Room type base rates and full **Add / Edit / Remove** for percentage (`%`) or fixed tax/service charge rules (historical invoices stay protected).
- **Billing, Payments & Refunds** — Multi-year paginated invoices & payments, multi-currency payment recording (exact integer math, zero floating-point rounding bugs), **Add & Manage Charges**, discounts, voucher redemption, detailed refund workflow, and folio view.
- **Official Printing & PDF Export** — Branded **A4 / A5 / Letter** and **Thermal 80mm / 58mm** hotel invoices, official payment receipts, printable voucher cards, monthly closing statements, and direct `.pdf` export (using local Microsoft Edge or Google Chrome).
- **Reports Center & Print & Documents** — 8 real-data reports (*Daily Summary, Revenue & Invoices, Payments Collection, Reservations, Expenses, Unpaid Balances, Tax & SST, Vouchers & Discounts*) with date presets, formatted preview, data table, **Print Now**, **Save PDF**, **Export CSV**, and **Export Excel (`.xlsx`)**, plus a dedicated **Saved Files** browser.
- **Housekeeping, Maintenance, Inventory & Closing** — Daily operations, automatic check-out cleaning tasks, maintenance tickets with room auto-recovery, stock alerts, expense tracking, **Auto-Calculated End-of-Day Closing** (with Night Audit date rollover & Admin Reopen), and **Auto-Calculated Monthly Closing** with printable/PDF statements.
- **Encrypted Backups & Storage Maintenance** — Create, verify, and restore encrypted `.scbak` archives (including logos & attachments), automatic safety backup on exit, **Optimize & Compact Storage**, **Year-End Archive**, and optional PDPA old ID scan cleanup.
- **Security Hardening** — Local authentication with Windows DPAPI `Save Login`, role-based permissions, one-time recovery codes, encrypted offline support recovery, and automatic redaction in activity logs.

---

## Installation (Windows)

1. Download **`StayCore-Setup-v1.0.10.exe`** from the **[Official Download Page](https://khightfox.github.io/StayCore/)** or [GitHub Releases](https://github.com/khightfox/StayCore/releases/latest).
2. Run the installer and follow the setup wizard (choose install folder and optional Desktop shortcut).
3. Launch **StayCore** from your Start Menu or Desktop icon.
4. On first launch, create your local administrator account and **save the 6 one-time recovery codes offline**.
5. For future updates, open **Help → About StayCore → Check for Updates** inside the app.

> **Data Safety Note:** Your hotel database, logos, exported PDFs, and backups are stored separately from the application files so **updating or uninstalling StayCore does not delete your data**.
> - App Data: `%LOCALAPPDATA%\STAYCORE\`
> - Default Manual Backups: `My Documents\StayCore\Backup\`

---

## System Requirements

- **OS:** Windows 10 (64-bit) or Windows 11 (64-bit)
- **WebView2 Runtime:** Pre-installed on Windows 11 (and most Windows 10 systems via Microsoft Edge)
- **Optional (for direct PDF export):** Microsoft Edge or Google Chrome installed locally

---

## Important Notes

- **Standalone Local Use:** Designed for single-computer local operation. Do not place active database files inside OneDrive/Google Drive/network shares.
- **Backup Password Responsibility:** Encrypted `.scbak` backup passwords are never stored by StayCore. Keep your backup password safely recorded offline.
- **Manual Payment Recording:** Card, bank transfer, and e-wallet entries are manual bookkeeping records; there is no online payment gateway integration.

---

## Support & Donations ❤️

StayCore is **free to use**, built with a lot of time and hard work so hotels and homestays can run a reliable management system without monthly fees.

All features remain **100% free and unlocked**. If StayCore saves you time or helps your business, a voluntary donation is deeply appreciated to support ongoing maintenance, bug fixes, and new features!

### Malaysia — Touch 'n Go eWallet / DuitNow QR
- **Recipient Name:** `IDWON BIN SIBIN` *(please verify recipient name before transferring)*
- Scan with any Malaysian banking app or eWallet supporting DuitNow QR:

<img src="assets/donate_duitnow_qr.jpg" alt="StayCore Official DuitNow QR — IDWON BIN SIBIN" width="260" />

### International — GitHub Sponsors
- **GitHub Sponsors:** https://github.com/sponsors/khightfox

More details in [DONATE.md](DONATE.md). Full version history in [CHANGELOG.md](CHANGELOG.md).

## License

**Freeware — All Rights Reserved.** See [LICENSE](LICENSE) for full terms.  
Copyright (c) 2026 Idwon Bin Sibin (StayCore). All Rights Reserved.
