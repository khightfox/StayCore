# Changelog

All notable changes and releases of **StayCore — Hotel & Guest Management System** are documented here.

## [1.0.4] — 2026-12-31

### Added & Improved
- **New Brand Identity (`StayCore — Hotel & Guest Management System`):** Updated branding consistently across the window title, Login screen, Initial Setup, sidebar header, status card (`Storage : Local`), About dialog, installer, and documentation.
- **Complete Vouchers System (System-Wide Integration):**
  - Added a dedicated **Vouchers** menu (Left Sidebar, Icon Ribbon, **Operations → Vouchers**, and Dashboard quick action with live active voucher count).
  - Supports **Percentage Discount (%)** (with optional Max Discount Cap), **Fixed Amount / Gift Vouchers**, and **Complimentary Free Night(s)**, plus validity dates, usage & per-guest limits, minimum spend, minimum nights, property scope, room type restrictions, and exclusive guest assignment.
  - Added **Bulk Generate (1–100 Unique Codes)** for events and corporate gifts, **Quick Voucher Verification**, **Redemption History** (with clickable jump to linked invoices), and **Printable Official Hotel Voucher Cards** (**A5 / A4 / Letter / Thermal 80mm & 58mm**) with **Print Now** & **Save PDF**.
  - Integrated seamlessly into **New Reservation**, **Create Invoice from Reservation** (automatic carry-over without double-counting), **Billing & Payment / Folio**, **Reservation Details**, **Reports Center** (new 8th **Vouchers & Discounts** report with PDF/CSV/Excel export), **Global Search**, **Activity Logs**, and `.scbak` backups.
  - Automatic usage reversal: cancelling a reservation, voiding an invoice, or removing a voucher discount line automatically reverses the redemption and restores remaining usage.
- **Auto-Calculated Monthly Closing & End-of-Day Closing:**
  - Added **Monthly Closing (Auto-Calc)** inside **Expenses & Closing** (and **Reports → Monthly Closing**) with automatic calculations for bookings, invoiced revenue, discounts, tax/SST, collections by payment method, refunds, operational expenses by category, and net cash surplus, plus printable/PDF **Monthly Closing Statement**, month lock protection, and Admin **Reopen Month** with mandatory audit reason.
  - Upgraded **End-of-Day Closing** with automatic expected cash preview, **End-of-Day Closing History**, and Admin **Reopen Date** with mandatory audit reason.
- **Clickable Reservation Details Modal:** Click any **Guest Name** or **Reservation No.** in **Reservation List** to view full guest details, stay dates, check-in/out & key card info, applied voucher badge, nightly rate breakdown, linked invoices (with direct jump to Billing), and quick actions.
- **Cleaner Navigation & Human-Friendly Validation:** Grouped **User Management**, **Activity Logs**, and **Backup & Restore** under collapsible **Administration**, set all sidebar tree groups collapsed by default on launch, and replaced technical browser tooltips with natural hospitality messages across all forms.

### Fixed
- **Issuing Invoices & Payments After End-of-Day Closing (Night Audit Rollover):** New invoices, payments, and refunds created after today's End-of-Day Closing now automatically roll forward to the next open business date so late-night guests immediately receive invoices and receipts without altering already-closed day totals.

## [1.0.3] — 2026-12-30

### Added & Improved
- **Searchable Guest Picker & Inline Quick Add Guest** in **New Reservation** (search by name, phone, IC last 4 digits, guest code, company, or vehicle plate + instant `+ Quick Add Guest`).
- **Collapsible Guest Profile Modal** with 4 accordion sections, live summaries, and preference chips.
- **Exit Without Backup Option** on the **Exit StayCore?** confirmation dialog.
- **Long-Term 10-Year Data Scalability:** Multi-year period filters, search, and pagination (`25 / 50 / 100 per page`) across **Guests**, **Reservations**, **Invoices**, **Payments**, and **Expenses**, plus multi-year Calendar range loading.
- **Guest Soft Archive & Restore** with checked-in protection.
- **Long-Term Storage Maintenance:** Live storage overview, yearly breakdown, **Optimize & Compact Storage**, **Year-End Archive**, and optional PDPA old ID scan cleanup.

### Fixed
- Resolved guest profile updates in directories exceeding 200 guests and per-invoice historical payment lookups.

## [1.0.2] — 2026-12-28

### Added & Improved
- **Full Encrypted Backup Restore (`.scbak`)** on both Initial Setup and Backup & Restore, bundling logos and attachments.
- **Encrypted Support Password Recovery**, **Save One-Time Recovery Codes to Text**, and **User Management** password reset & status controls.
- **Delete Guest** with linked-record confirmation, **Automatic Invoice Removal on Booking Cancel**, and **Maintenance Completion** with automatic room recovery.
- **Calendar Invoice Flow & Sticky Notifications.**

### Fixed
- Eliminated brief startup console flash on Windows, fixed maintenance priority constraint handling, improved unique guest code generation, and fixed default staff role selection.

## [1.0.1] — 2026-12-27

### Added & Improved
- Native UI animations, 6-stage post-login reliability check & preloader, safe exit with automatic safety backup, Delete Property modal, non-blocking report exports, Payments guest column & details modal, Cancel Check-in, and maximized window startup.

## [1.0.0] — 2026-12-25

- Initial release of **StayCore** desktop hospitality management system featuring Dashboard, Reservation Calendar & List, Guest Management, Room Management, Rate & Tax Rules, Multi-Currency Billing & Payments, Official Invoices & Receipts (PDF/Thermal), Reports Center (PDF/Excel/CSV), Housekeeping, Maintenance, Inventory, Expenses & End-of-Day Closing, Encrypted Backups, User Roles, and Activity Logs.
