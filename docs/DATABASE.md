# STAYCORE — Reka Bentuk Pangkalan Data (Database Design)

> **Status Dokumen:** Draf Perancangan V1.0 (Fasa 0)  
> **Enjin:** SQLite 3 (tempatan, satu komputer sahaja)  
> **Skop Multi-Property:** **Aktif dalam V1.0** (`property_id` pada semua entiti operasi)  
> **Konvensyen Wang:** **Tiada `REAL`/`FLOAT` untuk wang.** Semua amaun disimpan sebagai `INTEGER` minor units + kod mata wang ISO 4217.

---

## 1. Tetapan SQLite Wajib (Setiap Sambungan)

```sql
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
PRAGMA busy_timeout = 5000;
PRAGMA temp_store = MEMORY;       -- Elakkan fail sementara mengandungi data sensitif di cakera bila sesuai
PRAGMA secure_delete = ON;        -- Timpa ruang yang dipadam (mengurangkan sisa data sensitif; bukan ganti enkripsi)
```

> **Peraturan Kritis:**
> - Jangan letakkan `staycore.db` di network share (SMB/NFS) atau folder cloud sync aktif (OneDrive/Google Drive).
> - Semua operasi kritikal (cipta/ubah tempahan, check-in/out, invois, bayaran, refund, void, EOD closing) mesti berjalan di dalam `BEGIN IMMEDIATE TRANSACTION ... COMMIT` dengan rollback automatik jika gagal.
> - **Tiada hard delete** bagi rekod kewangan (`invoices`, `invoice_items`, `payments`, `refunds`, `expenses`, `cashier_shifts`, `eod_closings`). Gunakan status `voided`/`cancelled` atau rekod pelarasan (*adjustment*) yang boleh diaudit.

---

## 2. Konvensyen Skema

| Elemen | Konvensyen | Contoh |
|---|---|---|
| Primary Key | `TEXT` UUIDv7 / ULID (tersusun masa, bebas perlanggaran jika digabung kelak) | `01JFTQ9...` |
| Tarikh Perniagaan / Penginapan | `TEXT` ISO 8601 `YYYY-MM-DD` (tanpa zon masa) | `'2026-12-24'` |
| Timestamp Peristiwa | `TEXT` UTC RFC 3339 | `'2026-12-24T00:00:00Z'` |
| Amaun Wang | `INTEGER` minor units (`i64`) | `12550` = MYR 125.50 |
| Kadar Pertukaran (FX) | `INTEGER` diskala `10^8` (`1.0 = 100000000`) | `445000000` = `4.45000000` |
| Peratusan / Kadar Cukai | `INTEGER` basis points (`10000 = 100%`, `600 = 6.00%`, `800 = 8.00%`) | `600` = 6% SST |
| Boolean | `INTEGER NOT NULL CHECK (col IN (0, 1))` | `0` / `1` |
| Status | `TEXT NOT NULL CHECK (col IN (...))` | `'confirmed'` |

---

## 3. Diagram Hubungan Entiti (ERD — Teras Operasi)

```mermaid
erDiagram
    PROPERTIES ||--o{ BUILDINGS : contains
    BUILDINGS ||--o{ FLOORS : contains
    PROPERTIES ||--o{ ROOM_TYPES : defines
    PROPERTIES ||--o{ ROOMS : owns
    FLOORS ||--o{ ROOMS : locates
    ROOM_TYPES ||--o{ ROOMS : classifies
    PROPERTIES ||--o{ RATE_PLANS : configures
    ROOM_TYPES ||--o{ RATE_PLANS : prices

    PROPERTIES ||--o{ RESERVATIONS : manages
    GUESTS ||--o{ RESERVATIONS : books_as_primary
    RESERVATIONS ||--|{ RESERVATION_ROOMS : reserves
    ROOMS ||--o{ RESERVATION_ROOMS : assigned_to
    RESERVATION_ROOMS ||--o{ RESERVATION_RATE_SNAPSHOTS : freezes_price
    RESERVATIONS ||--o{ RESERVATION_GUESTS : includes
    GUESTS ||--o{ RESERVATION_GUESTS : participates
    RESERVATIONS ||--o{ STAYS : executes
    GUESTS ||--o{ GUEST_DOCUMENTS : stores_opt_in

    RESERVATIONS ||--o{ INVOICES : bills
    PROPERTIES ||--o{ INVOICES : issues
    INVOICES ||--|{ INVOICE_ITEMS : lists
    INVOICES ||--o{ PAYMENTS : receives
    PAYMENTS ||--o{ REFUNDS : reverses
    PAYMENTS ||--o{ PAYMENT_ALLOCATIONS : allocates

    ROOMS ||--o{ HOUSEKEEPING_TASKS : cleaned_by
    ROOMS ||--o{ MAINTENANCE_REQUESTS : repaired_by
    PROPERTIES ||--o{ EXPENSES : incurs
    PROPERTIES ||--o{ INVENTORY_ITEMS : stocks
    INVENTORY_ITEMS ||--o{ INVENTORY_MOVEMENTS : tracks
    PROPERTIES ||--o{ CASHIER_SHIFTS : runs
    PROPERTIES ||--o{ EOD_CLOSINGS : closes

    USERS ||--o{ USER_ROLES : assigned
    ROLES ||--o{ USER_ROLES : granted
    ROLES ||--o{ ROLE_PERMISSIONS : contains
    PERMISSIONS ||--o{ ROLE_PERMISSIONS : enables
    USERS ||--o{ USER_PROPERTY_ACCESS : scoped_to
    PROPERTIES ||--o{ USER_PROPERTY_ACCESS : accessed_by
```

---

## 4. Katalog Jadual Terperinci

### 4.1 Sistem, Konfigurasi & Mata Wang

#### `schema_meta`
Menyimpan maklumat pemasangan & penguncian setup awal (satu baris sahaja).
- `id` `INTEGER PRIMARY KEY CHECK (id = 1)`
- `installation_id` `TEXT NOT NULL UNIQUE`
- `app_version` `TEXT NOT NULL`
- `initial_setup_completed` `INTEGER NOT NULL DEFAULT 0 CHECK (initial_setup_completed IN (0,1))`
- `initial_setup_completed_at` `TEXT`
- `default_language` `TEXT NOT NULL DEFAULT 'en' CHECK (default_language IN ('en','ms'))`
- `default_currency_code` `TEXT NOT NULL DEFAULT 'MYR'`
- `guest_doc_storage_enabled` `INTEGER NOT NULL DEFAULT 0 CHECK (guest_doc_storage_enabled IN (0,1))`
- `guest_doc_retention_days` `INTEGER CHECK (guest_doc_retention_days IS NULL OR guest_doc_retention_days > 0)`
- `created_at`, `updated_at` `TEXT NOT NULL`

#### `currencies`
- `code` `TEXT PRIMARY KEY` (ISO 4217: `'MYR'`, `'USD'`, `'SGD'`, `'EUR'`, `'GBP'`, `'JPY'`, dll.)
- `name` `TEXT NOT NULL`
- `symbol` `TEXT NOT NULL` (cth. `'RM'`, `'$'`, `'S$'`)
- `minor_unit_exponent` `INTEGER NOT NULL CHECK (minor_unit_exponent BETWEEN 0 AND 4)` (cth. `2` untuk MYR, `0` untuk JPY)
- `is_active` `INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1))`

#### `app_settings`
- `key` `TEXT PRIMARY KEY` (cth. `'backup.schedule_time'`, `'backup.retention_daily'`, `'auth.session_timeout_min'`, `'ui.theme'`)
- `value_json` `TEXT NOT NULL`
- `updated_by` `TEXT REFERENCES users(id)`
- `updated_at` `TEXT NOT NULL`
> **Larangan:** Tiada password, hash, atau encryption key backup boleh disimpan dalam `app_settings`.

#### `audit_events`
Jejak audit domain transaksi kritikal (append-only; diselaraskan dengan log teks `.log`).
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT REFERENCES properties(id)` (NULL untuk peristiwa global)
- `actor_user_id` `TEXT REFERENCES users(id)` (NULL untuk sistem/recovery fizikal)
- `action` `TEXT NOT NULL` (cth. `'invoice.void'`, `'reservation.reschedule'`, `'eod.close'`, `'auth.recovery_used'`)
- `entity_type` `TEXT NOT NULL`
- `entity_id` `TEXT`
- `summary` `TEXT NOT NULL` (bebas PII sensitif / rahsia)
- `metadata_json` `TEXT` (nilai lama/baharu yang telah ditapis/masked)
- `created_at` `TEXT NOT NULL`
- *Indeks:* `(property_id, created_at)`, `(entity_type, entity_id)`, `(actor_user_id, created_at)`

---

### 4.2 Autentikasi, RBAC & Skop Multi-Property

#### `users`
- `id` `TEXT PRIMARY KEY`
- `username` `TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(username) >= 4)`
- `display_name` `TEXT NOT NULL`
- `password_hash` `TEXT NOT NULL` (PHC string Argon2id termasuk salt & parameter)
- `is_active` `INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1))`
- `must_change_password` `INTEGER NOT NULL DEFAULT 0 CHECK (must_change_password IN (0,1))`
- `all_properties_access` `INTEGER NOT NULL DEFAULT 0 CHECK (all_properties_access IN (0,1))` (Admin pertama = `1`)
- `failed_login_count` `INTEGER NOT NULL DEFAULT 0`
- `locked_until` `TEXT` (UTC RFC 3339 jika lockout sementara)
- `last_login_at` `TEXT`
- `created_at`, `updated_at` `TEXT NOT NULL`

#### `roles`
- `id` `TEXT PRIMARY KEY`
- `code` `TEXT NOT NULL UNIQUE` (`'administrator'`, `'manager'`, `'receptionist'`, `'accountant'`, `'housekeeping'`, `'maintenance'`, atau role tersuai)
- `name` `TEXT NOT NULL`
- `description` `TEXT`
- `is_system` `INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0,1))`
- `created_at` `TEXT NOT NULL`

#### `permissions`
- `id` `TEXT PRIMARY KEY`
- `code` `TEXT NOT NULL UNIQUE` (cth. `'property:manage'`, `'room:read'`, `'room:status_update'`, `'reservation:create'`, `'guest:read_sensitive'`, `'guest:doc_view'`, `'billing:void'`, `'refund:approve'`, `'eod:close'`, `'backup:run'`, `'backup:restore'`, `'system:view_logs'`, `'user:manage'`)
- `module` `TEXT NOT NULL`
- `description` `TEXT`

#### `role_permissions`
- `role_id` `TEXT NOT NULL REFERENCES roles(id) ON DELETE CASCADE`
- `permission_id` `TEXT NOT NULL REFERENCES permissions(id) ON DELETE CASCADE`
- `PRIMARY KEY (role_id, permission_id)`

#### `user_roles`
- `user_id` `TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE`
- `role_id` `TEXT NOT NULL REFERENCES roles(id) ON DELETE RESTRICT`
- `PRIMARY KEY (user_id, role_id)`

#### `user_property_access`
- `user_id` `TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE`
- `property_id` `TEXT NOT NULL REFERENCES properties(id) ON DELETE RESTRICT`
- `PRIMARY KEY (user_id, property_id)`

#### `recovery_codes`
*One-time admin recovery codes* (dijana semasa Initial Setup atau regenerasi oleh admin; dicetak/simpan di luar komputer).
- `id` `TEXT PRIMARY KEY`
- `user_id` `TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE`
- `code_hash` `TEXT NOT NULL` (Argon2id hash)
- `used_at` `TEXT`
- `created_at` `TEXT NOT NULL`

#### `login_history` & `user_sessions`
*(Pilihan pengurusan sesi aktif dalam memori atau DB; simpan **hash** SHA-256 bagi session token sahaja, bukan token mentah).*
- `user_sessions`: `id`, `user_id`, `token_hash`, `created_at`, `last_active_at`, `expires_at`, `revoked_at`
- `login_history`: `id`, `user_id` (nullable jika username tidak wujud), `attempted_username`, `outcome` (`'success'|'invalid_credentials'|'locked'|'inactive'`), `occurred_at`

---

### 4.3 Property, Bangunan, Tingkat, Bilik & Harga

#### `properties`
- `id` `TEXT PRIMARY KEY`
- `code` `TEXT NOT NULL UNIQUE` (cth. `'HQ'`, `'LANGKAWI'`)
- `name` `TEXT NOT NULL`
- `property_type` `TEXT NOT NULL` (`'hotel'|'homestay'|'guesthouse'|'resort'|'motel'|'hostel'|'other'`)
- `address`, `city`, `state`, `postal_code`, `country_code` `TEXT`
- `phone`, `email_optional`, `business_reg_no`, `tax_reg_no` `TEXT`
- `logo_path` `TEXT` (laluan relatif di dalam `Attachments/PropertyLogos/`)
- `currency_code` `TEXT NOT NULL DEFAULT 'MYR' REFERENCES currencies(code)`
- `timezone` `TEXT NOT NULL DEFAULT 'Asia/Kuala_Lumpur'`
- `date_format` `TEXT NOT NULL DEFAULT 'YYYY-MM-DD'`
- `default_check_in_time` `TEXT NOT NULL DEFAULT '15:00'`
- `default_check_out_time` `TEXT NOT NULL DEFAULT '12:00'`
- `invoice_prefix` `TEXT NOT NULL DEFAULT 'INV'`
- `receipt_prefix` `TEXT NOT NULL DEFAULT 'RCP'`
- `reservation_prefix` `TEXT NOT NULL DEFAULT 'RES'`
- `invoice_terms` `TEXT`
- `is_active` `INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1))`
- `created_at`, `updated_at` `TEXT NOT NULL`

#### `tax_rules`
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `code` `TEXT NOT NULL` (cth. `'SST'`, `'SVC'`, `'TOURISM_TAX'`)
- `name` `TEXT NOT NULL`
- `calc_type` `TEXT NOT NULL CHECK (calc_type IN ('percent_bp','fixed_per_night_minor','fixed_per_stay_minor'))`
- `rate_value` `INTEGER NOT NULL CHECK (rate_value >= 0)`
- `apply_order` `INTEGER NOT NULL DEFAULT 10`
- `compound_on_previous` `INTEGER NOT NULL DEFAULT 0 CHECK (compound_on_previous IN (0,1))`
- `applies_to` `TEXT NOT NULL CHECK (applies_to IN ('room_only','all_charges','selected_charges'))`
- `effective_from` `TEXT NOT NULL` (`YYYY-MM-DD`)
- `effective_to` `TEXT` (`YYYY-MM-DD`)
- `is_active` `INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1))`
- `UNIQUE (property_id, code, effective_from)`

#### `buildings`
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `code` `TEXT NOT NULL`, `name` `TEXT NOT NULL`, `description` `TEXT`
- `is_active` `INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1))`
- `UNIQUE (property_id, code)`

#### `floors`
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `building_id` `TEXT NOT NULL REFERENCES buildings(id)`
- `floor_number` `INTEGER NOT NULL`, `label` `TEXT NOT NULL`
- `UNIQUE (building_id, floor_number)`

#### `room_types`
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `code` `TEXT NOT NULL`, `name` `TEXT NOT NULL`, `description` `TEXT`
- `max_adults` `INTEGER NOT NULL CHECK (max_adults >= 1)`
- `max_children` `INTEGER NOT NULL DEFAULT 0 CHECK (max_children >= 0)`
- `base_rate_minor` `INTEGER NOT NULL CHECK (base_rate_minor >= 0)`
- `amenities_json` `TEXT NOT NULL DEFAULT '[]'`
- `is_active` `INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0,1))`
- `UNIQUE (property_id, code)`

#### `rooms`
> **Pemisahan konsep penting:** `operational_status` mewakili keadaan fizikal/operasi bilik semasa (`available`, `occupied`, `reserved`, `cleaning`, `maintenance`, `out_of_service`), **bukan** sama ada bilik mempunyai tempahan masa hadapan.
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `building_id` `TEXT REFERENCES buildings(id)`
- `floor_id` `TEXT REFERENCES floors(id)`
- `room_type_id` `TEXT NOT NULL REFERENCES room_types(id)`
- `room_number` `TEXT NOT NULL`
- `display_name` `TEXT`
- `capacity_override` `INTEGER CHECK (capacity_override IS NULL OR capacity_override >= 1)`
- `base_rate_override_minor` `INTEGER CHECK (base_rate_override_minor IS NULL OR base_rate_override_minor >= 0)`
- `operational_status` `TEXT NOT NULL DEFAULT 'available' CHECK (operational_status IN ('available','reserved','occupied','cleaning','maintenance','out_of_service'))`
- `housekeeping_state` `TEXT NOT NULL DEFAULT 'clean' CHECK (housekeeping_state IN ('clean','dirty','cleaning_in_progress','inspection','ready'))`
- `description` `TEXT`, `image_path` `TEXT`, `is_active` `INTEGER NOT NULL DEFAULT 1`
- `created_at`, `updated_at` `TEXT NOT NULL`
- `UNIQUE (property_id, room_number)`
- *Indeks:* `(property_id, operational_status)`, `(property_id, room_type_id)`

#### `rate_plans` & `rate_rules`
- `rate_plans`: `id`, `property_id`, `room_type_id`, `name`, `plan_type` (`'base'|'weekday_weekend'|'seasonal'|'promo'|'long_stay'`), `priority`, `effective_from`, `effective_to`, `min_stay_nights`, `days_of_week_mask` (bitmask Mon..Sun), `rate_minor` (nullable), `discount_bp` (nullable), `is_active`, `created_at`, `updated_at`.
- `CHECK (effective_to IS NULL OR effective_to >= effective_from)`

---

### 4.4 Pengurusan Tetamu (Guest) & Dokumen Opt-In

#### `guests`
*(Keputusan sementara O-10: global pada pemasangan supaya tetamu ulangan dikenali merentas property; akses dihadkan mengikut permission.)*
- `id` `TEXT PRIMARY KEY`
- `guest_code` `TEXT NOT NULL UNIQUE` (cth. `'GST-000001'`)
- `full_name` `TEXT NOT NULL`
- `normalized_name` `TEXT NOT NULL` (untuk carian & pengesanan pendua)
- `phone` `TEXT`, `email` `TEXT`
- `address`, `city`, `state`, `postal_code`, `country_code`, `nationality_code` `TEXT`
- `category` `TEXT NOT NULL DEFAULT 'regular' CHECK (category IN ('regular','returning','vip','corporate','group'))`
- `preferences_json` `TEXT NOT NULL DEFAULT '{}'`
- `notes` `TEXT`
- `id_doc_type` `TEXT CHECK (id_doc_type IS NULL OR id_doc_type IN ('ic','passport','driving_license','other'))`
- `id_doc_last4` `TEXT` (4 aksara terakhir sahaja untuk paparan masked)
- `id_doc_number_enc` `BLOB` *(dienkripsi AES-256-GCM jika direkod; **tiada plaintext**)*
- `id_doc_lookup_hmac` `TEXT` *(HMAC-SHA256 berkunci untuk semakan pendua tanpa simpan plaintext)*
- `is_archived` `INTEGER NOT NULL DEFAULT 0 CHECK (is_archived IN (0,1))`
- `created_at`, `updated_at` `TEXT NOT NULL`
- *Indeks:* `(normalized_name)`, `(phone)`, `(email)`, `(id_doc_lookup_hmac)`

#### `guest_documents` *(OPT-IN — dimatikan secara default)*
- `id` `TEXT PRIMARY KEY`
- `guest_id` `TEXT NOT NULL REFERENCES guests(id)`
- `property_id` `TEXT REFERENCES properties(id)`
- `doc_type` `TEXT NOT NULL CHECK (doc_type IN ('ic_front','ic_back','passport','other'))`
- `original_ext` `TEXT NOT NULL CHECK (original_ext IN ('jpg','jpeg','png','pdf'))`
- `storage_rel_path` `TEXT NOT NULL UNIQUE` (fail `.scdoc` terenkripsi dalam `Attachments/GuestDocuments/`)
- `sha256_ciphertext` `TEXT NOT NULL`
- `encryption_version` `INTEGER NOT NULL DEFAULT 1`
- `wrapped_dek` `BLOB NOT NULL` (Data Encryption Key per-fail yang di-wrap)
- `nonce` `BLOB NOT NULL`
- `consent_recorded_at` `TEXT`
- `retention_delete_after` `TEXT` (`YYYY-MM-DD`)
- `deleted_at` `TEXT`, `deleted_by` `TEXT REFERENCES users(id)`
- `uploaded_by` `TEXT NOT NULL REFERENCES users(id)`, `created_at` `TEXT NOT NULL`

#### `guest_feedback` *(Pilihan / O-05)*
- `id`, `property_id`, `guest_id`, `reservation_id`, `entry_type` (`'feedback'|'complaint'|'lost_and_found'`), `status`, `description`, `resolution_note`, `created_by`, `created_at`, `updated_at`

---

### 4.5 Tempahan (Reservations), Penginapan (Stays) & Pencegahan Konflik

#### `reservations`
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `reservation_no` `TEXT NOT NULL` (unik per property melalui `document_sequences`)
- `primary_guest_id` `TEXT NOT NULL REFERENCES guests(id)`
- `source` `TEXT NOT NULL DEFAULT 'walk_in' CHECK (source IN ('walk_in','phone','direct','corporate','group','other'))`
- `group_name` `TEXT`
- `status` `TEXT NOT NULL CHECK (status IN ('waitlist','pending','confirmed','checked_in','completed','cancelled','no_show'))`
- `check_in_date` `TEXT NOT NULL` (`YYYY-MM-DD`)
- `check_out_date` `TEXT NOT NULL` (`YYYY-MM-DD`)
- `adults_count` `INTEGER NOT NULL DEFAULT 1 CHECK (adults_count >= 1)`
- `children_count` `INTEGER NOT NULL DEFAULT 0 CHECK (children_count >= 0)`
- `currency_code` `TEXT NOT NULL REFERENCES currencies(code)` (salinan mata wang operasi property semasa tempahan)
- `notes` `TEXT`, `special_requests` `TEXT`
- `cancel_reason` `TEXT`, `cancelled_at` `TEXT`, `cancelled_by` `TEXT REFERENCES users(id)`
- `created_by` `TEXT NOT NULL REFERENCES users(id)`, `created_at`, `updated_at` `TEXT NOT NULL`
- `CHECK (check_out_date > check_in_date)`
- `UNIQUE (property_id, reservation_no)`
- *Indeks:* `(property_id, status, check_in_date, check_out_date)`, `(primary_guest_id)`

#### `reservation_rooms`
Menyokong tempahan satu bilik, pelbagai bilik, dan penukaran bilik (*room move*) dengan julat tarikh per segmen.
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `reservation_id` `TEXT NOT NULL REFERENCES reservations(id)`
- `room_id` `TEXT NOT NULL REFERENCES rooms(id)`
- `room_type_id` `TEXT NOT NULL REFERENCES room_types(id)` (snapshot)
- `check_in_date` `TEXT NOT NULL` (`YYYY-MM-DD`, inklusif)
- `check_out_date` `TEXT NOT NULL` (`YYYY-MM-DD`, eksklusif)
- `segment_status` `TEXT NOT NULL CHECK (segment_status IN ('active','checked_in','checked_out','moved','cancelled','no_show'))`
- `adults_count` `INTEGER NOT NULL DEFAULT 1 CHECK (adults_count >= 1)`
- `children_count` `INTEGER NOT NULL DEFAULT 0 CHECK (children_count >= 0)`
- `created_at`, `updated_at` `TEXT NOT NULL`
- `CHECK (check_out_date > check_in_date)`
- *Indeks:* `(room_id, check_in_date, check_out_date, segment_status)`, `(reservation_id)`

#### `reservation_rate_snapshots`
Membekukan harga setiap malam supaya perubahan kadar masa hadapan **tidak pernah** mengubah tempahan atau invois lama.
- `id` `TEXT PRIMARY KEY`
- `reservation_room_id` `TEXT NOT NULL REFERENCES reservation_rooms(id)`
- `stay_date` `TEXT NOT NULL` (`YYYY-MM-DD`)
- `rate_plan_id` `TEXT REFERENCES rate_plans(id)`
- `rate_plan_name_snapshot` `TEXT NOT NULL`
- `nightly_rate_minor` `INTEGER NOT NULL CHECK (nightly_rate_minor >= 0)`
- `discount_minor` `INTEGER NOT NULL DEFAULT 0 CHECK (discount_minor >= 0)`
- `currency_code` `TEXT NOT NULL REFERENCES currencies(code)`
- `UNIQUE (reservation_room_id, stay_date)`

#### `reservation_guests`
- `id` `TEXT PRIMARY KEY`
- `reservation_id` `TEXT NOT NULL REFERENCES reservations(id)`
- `reservation_room_id` `TEXT REFERENCES reservation_rooms(id)`
- `guest_id` `TEXT NOT NULL REFERENCES guests(id)`
- `is_primary` `INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0,1))`
- `UNIQUE (reservation_id, guest_id)`

#### `stays`
Rekod operasi sebenar Front Desk (check-in/out sebenar, early/late, penyerahan kunci).
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `reservation_room_id` `TEXT NOT NULL UNIQUE REFERENCES reservation_rooms(id)`
- `actual_check_in_at` `TEXT NOT NULL` (UTC RFC 3339)
- `actual_check_out_at` `TEXT`
- `is_early_check_in` `INTEGER NOT NULL DEFAULT 0 CHECK (is_early_check_in IN (0,1))`
- `is_late_check_out` `INTEGER NOT NULL DEFAULT 0 CHECK (is_late_check_out IN (0,1))`
- `key_card_ref` `TEXT`, `key_returned_at` `TEXT`
- `checked_in_by` `TEXT NOT NULL REFERENCES users(id)`
- `checked_out_by` `TEXT REFERENCES users(id)`
- `notes` `TEXT`

#### Peraturan Pencegahan Pertindihan (Anti-Overlap Query)
Dua segmen tempahan bagi `room_id` yang sama dianggap **bertindih** jika dan hanya jika:

```sql
existing.room_id = :room_id
AND existing.segment_status IN ('active', 'checked_in')
AND existing.check_in_date < :new_check_out_date
AND existing.check_out_date > :new_check_in_date
AND (:exclude_segment_id IS NULL OR existing.id != :exclude_segment_id);
```

- Kerana `check_in_date` inklusif dan `check_out_date` eksklusif, tetamu A `2026-12-01` → `2026-12-03` dan tetamu B `2026-12-03` → `2026-12-05` **dibenarkan** (back-to-back).
- Query ini **wajib** dijalankan di dalam transaksi `BEGIN IMMEDIATE` **dan** diperkuatkan dengan SQLite `BEFORE INSERT`/`BEFORE UPDATE` trigger pada `reservation_rooms` yang memanggil `RAISE(ABORT, 'ROOM_BOOKING_OVERLAP')` sebagai pertahanan kedua (*defense-in-depth*).

---

### 4.6 Pengebilan (Billing), Invois, Pembayaran & Refund

#### `document_sequences`
Menghasilkan nombor invois/resit/tempahan berurutan tanpa jurang di dalam transaksi yang sama.
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `doc_type` `TEXT NOT NULL CHECK (doc_type IN ('reservation','invoice','receipt','refund','expense'))`
- `period_key` `TEXT NOT NULL` (cth. `'2026'` atau `'ALL'`)
- `last_number` `INTEGER NOT NULL DEFAULT 0`
- `PRIMARY KEY (property_id, doc_type, period_key)`

#### `invoices`
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `reservation_id` `TEXT REFERENCES reservations(id)`
- `guest_id` `TEXT NOT NULL REFERENCES guests(id)`
- `invoice_no` `TEXT NOT NULL`
- `issue_date` `TEXT NOT NULL` (`YYYY-MM-DD`)
- `due_date` `TEXT` (`YYYY-MM-DD`)
- `currency_code` `TEXT NOT NULL REFERENCES currencies(code)` (mata wang operasi property)
- `subtotal_minor` `INTEGER NOT NULL CHECK (subtotal_minor >= 0)`
- `discount_minor` `INTEGER NOT NULL DEFAULT 0 CHECK (discount_minor >= 0)`
- `tax_minor` `INTEGER NOT NULL DEFAULT 0 CHECK (tax_minor >= 0)`
- `total_minor` `INTEGER NOT NULL CHECK (total_minor >= 0)`
- `status` `TEXT NOT NULL CHECK (status IN ('draft','issued','voided'))`
- `payment_status` `TEXT NOT NULL CHECK (payment_status IN ('unpaid','partial','fully_paid','refunded'))`
- `void_reason` `TEXT`, `voided_at` `TEXT`, `voided_by` `TEXT REFERENCES users(id)`
- `created_by` `TEXT NOT NULL REFERENCES users(id)`, `created_at`, `updated_at` `TEXT NOT NULL`
- `UNIQUE (property_id, invoice_no)`
- *Indeks:* `(property_id, issue_date, status)`, `(property_id, payment_status)`, `(reservation_id)`

#### `invoice_items`
- `id` `TEXT PRIMARY KEY`
- `invoice_id` `TEXT NOT NULL REFERENCES invoices(id)`
- `item_type` `TEXT NOT NULL CHECK (item_type IN ('room_charge','extra_charge','discount','tax','service_charge','adjustment'))`
- `description` `TEXT NOT NULL`
- `service_date` `TEXT` (`YYYY-MM-DD`)
- `quantity` `INTEGER NOT NULL DEFAULT 1` (atau `qty_milli` jika perlu pecahan)
- `unit_amount_minor` `INTEGER NOT NULL` (negatif dibenarkan untuk `discount`/`adjustment`)
- `line_total_minor` `INTEGER NOT NULL`
- `tax_rule_id` `TEXT REFERENCES tax_rules(id)`
- `created_at` `TEXT NOT NULL`

#### `payments`
Menyokong pelbagai bayaran per invois, deposit, **dan rekod bayaran mata wang asing**.
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `invoice_id` `TEXT REFERENCES invoices(id)` (nullable jika deposit awal sebelum invois dikeluarkan)
- `reservation_id` `TEXT REFERENCES reservations(id)`
- `receipt_no` `TEXT NOT NULL`
- `payment_date` `TEXT NOT NULL` (`YYYY-MM-DD`)
- `paid_at` `TEXT NOT NULL` (UTC RFC 3339)
- `payment_method` `TEXT NOT NULL CHECK (payment_method IN ('cash','card','bank_transfer','e_wallet','other'))`
- `is_deposit` `INTEGER NOT NULL DEFAULT 0 CHECK (is_deposit IN (0,1))`
- `reference_no` `TEXT` (rujukan manual resit bank/terminal — **jangan** simpan nombor kad penuh/CVV)
- **Mata wang asing & mata wang operasi property:**
  - `original_currency_code` `TEXT NOT NULL REFERENCES currencies(code)`
  - `original_amount_minor` `INTEGER NOT NULL CHECK (original_amount_minor > 0)`
  - `fx_rate_scaled` `INTEGER NOT NULL CHECK (fx_rate_scaled > 0)` (`10^8` untuk mata wang sama)
  - `base_currency_code` `TEXT NOT NULL REFERENCES currencies(code)`
  - `base_amount_minor` `INTEGER NOT NULL CHECK (base_amount_minor > 0)`
- `status` `TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted','voided'))`
- `void_reason` `TEXT`, `voided_at` `TEXT`, `voided_by` `TEXT REFERENCES users(id)`
- `cashier_shift_id` `TEXT REFERENCES cashier_shifts(id)`
- `recorded_by` `TEXT NOT NULL REFERENCES users(id)`, `notes` `TEXT`, `created_at` `TEXT NOT NULL`
- `UNIQUE (property_id, receipt_no)`
- *Indeks:* `(property_id, payment_date, status)`, `(invoice_id)`, `(reservation_id)`

#### `payment_allocations`
Mengagihkan satu bayaran/deposit ke satu atau beberapa invois (contoh: *group booking* atau deposit awal yang kemudian dipadankan dengan invois).
- `id` `TEXT PRIMARY KEY`
- `payment_id` `TEXT NOT NULL REFERENCES payments(id)`
- `invoice_id` `TEXT NOT NULL REFERENCES invoices(id)`
- `allocated_base_amount_minor` `INTEGER NOT NULL CHECK (allocated_base_amount_minor > 0)`
- `created_by` `TEXT NOT NULL REFERENCES users(id)`, `created_at` `TEXT NOT NULL`
- `UNIQUE (payment_id, invoice_id)`

#### `refunds`
- `id` `TEXT PRIMARY KEY`
- `property_id` `TEXT NOT NULL REFERENCES properties(id)`
- `payment_id` `TEXT NOT NULL REFERENCES payments(id)`
- `invoice_id` `TEXT REFERENCES invoices(id)`
- `refund_no` `TEXT NOT NULL`
- `refund_date` `TEXT NOT NULL` (`YYYY-MM-DD`)
- `refund_method` `TEXT NOT NULL CHECK (refund_method IN ('cash','card','bank_transfer','e_wallet','other'))`
- `base_currency_code` `TEXT NOT NULL REFERENCES currencies(code)`
- `base_amount_minor` `INTEGER NOT NULL CHECK (base_amount_minor > 0)`
- `original_currency_code` `TEXT NOT NULL REFERENCES currencies(code)`
- `original_amount_minor` `INTEGER NOT NULL CHECK (original_amount_minor > 0)`
- `fx_rate_scaled` `INTEGER NOT NULL CHECK (fx_rate_scaled > 0)`
- `reason` `TEXT NOT NULL`
- `status` `TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted','voided'))`
- `approved_by` `TEXT REFERENCES users(id)`
- `recorded_by` `TEXT NOT NULL REFERENCES users(id)`, `created_at` `TEXT NOT NULL`
- `UNIQUE (property_id, refund_no)`

> **Formula Baki Tertunggak (sumber kebenaran backend):**  
> `net_paid = SUM(payments.base_amount_minor WHERE status='posted') − SUM(refunds.base_amount_minor WHERE status='posted')`  
> `outstanding = MAX(0, invoice.total_minor − net_paid)`

---

### 4.7 Operasi: Housekeeping, Maintenance, Inventori, Perbelanjaan & EOD

#### `housekeeping_tasks`
- `id`, `property_id`, `room_id`, `task_date` (`YYYY-MM-DD`), `task_type` (`'checkout_clean'|'stayover_clean'|'deep_clean'|'inspection'`), `status` (`'pending'|'in_progress'|'inspection'|'ready'|'cancelled'`), `assigned_to` (`users.id`), `inspected_by` (`users.id`), `started_at`, `completed_at`, `notes`, `created_at`, `updated_at`

#### `maintenance_requests`
- `id`, `property_id`, `room_id` (nullable untuk kawasan umum), `asset_name`, `title`, `description`, `priority` (`'low'|'normal'|'high'|'critical'`), `status` (`'open'|'scheduled'|'in_progress'|'completed'|'cancelled'`), `assigned_to` (`users.id`), `scheduled_date`, `completed_at`, `estimated_cost_minor`, `actual_cost_minor`, `currency_code`, `created_by`, `created_at`, `updated_at`

#### `suppliers`, `inventory_items`, `inventory_movements`
- `suppliers`: `id`, `property_id`, `name`, `contact_person`, `phone`, `email`, `notes`, `is_active`
- `inventory_items`: `id`, `property_id`, `sku`, `name`, `category`, `unit`, `current_qty` (`INTEGER`), `min_stock_alert` (`INTEGER`), `unit_cost_minor`, `currency_code`, `is_active`
- `inventory_movements`: `id`, `property_id`, `item_id`, `movement_type` (`'stock_in'|'stock_out'|'adjustment'`), `qty_delta` (`INTEGER`, `CHECK (qty_delta != 0)`), `unit_cost_minor`, `supplier_id`, `reference_no`, `notes`, `recorded_by`, `created_at`

#### `expense_categories` & `expenses`
- `expense_categories`: `id`, `property_id` (nullable untuk kategori global), `name`, `category_type` (`'operating'|'utility'|'maintenance'|'supplier'|'petty_cash'|'other'`), `is_active`
- `expenses`: `id`, `property_id`, `category_id`, `expense_no`, `expense_date`, `vendor_name`, `description`, `payment_method`, `currency_code`, `amount_minor` (`CHECK (amount_minor > 0)`), `status` (`'posted'|'voided'`), `void_reason`, `supplier_id`, `maintenance_request_id`, `cashier_shift_id`, `recorded_by`, `created_at`

#### `cashier_shifts`
- `id`, `property_id`, `opened_by` (`users.id`), `closed_by` (`users.id`), `business_date`, `opened_at`, `closed_at`, `opening_cash_minor`, `expected_cash_minor`, `actual_cash_minor`, `variance_minor`, `currency_code`, `status` (`'open'|'closed'`), `notes`

#### `eod_closings`
Mengunci tarikh perniagaan (`business_date`) per property selepas closing.
- `id`, `property_id`, `business_date` (`YYYY-MM-DD`), `closed_by` (`users.id`), `closed_at`, `currency_code`, `summary_json` (snapshot ringkasan transaksi, check-in/out, bayaran, refund, perbelanjaan, cash variance), `status` (`'closed'`), `UNIQUE (property_id, business_date)`
- **Kesan Kunci:** Selepas `eod_closings` wujud untuk `(property_id, business_date)`, servis backend **menolak** pengubahan/void senyap ke atas transaksi bertarikh tersebut; pembetulan mesti direkod sebagai transaksi `adjustment` baharu pada tarikh terbuka seterusnya (beserta rujukan & audit).

#### `notifications`
Notifikasi operasi lokal (bukan sistem log utama).
- `id`, `property_id` (nullable), `severity` (`'info'|'warning'|'high'|'critical'`), `category`, `title_key`, `message_params_json`, `entity_type`, `entity_id`, `is_read`, `read_by`, `read_at`, `created_at`

#### `backup_history`
Rekod metadata sejarah backup (tiada password/kunci).
- `id`, `backup_type` (`'manual'|'automatic'|'pre_migration'|'pre_restore'`), `file_name`, `destination_path`, `size_bytes`, `sha256_file`, `schema_version`, `app_version`, `status` (`'verified'|'failed'|'pruned'`), `error_code`, `created_by`, `created_at`

---

## 5. Strategi Migrasi & Rollback

1. Setiap migrasi ialah fail SQL berurut (`0001_initial_schema.sql`, `0002_...sql`) yang **tidak boleh diubah** selepas dikeluarkan.
2. Sebelum menjalankan sebarang migrasi baharu semasa startup:
   - Jalankan `PRAGMA integrity_check` pada DB sedia ada.
   - Ambil snapshot SQLite konsisten (`VACUUM INTO`) ke `Database/PreMigration/staycore_pre_mig_<from>_to_<to>_<timestamp>.db`.
   - Sahkan fail snapshot boleh dibuka dan melepasi `quick_check`.
3. Jalankan setiap fail migrasi di dalam transaksi (jika DDL SQLite disokong secara atomik; `PRAGMA foreign_keys` dikendalikan mengikut panduan SQLite semasa bina semula jadual jika perlu).
4. Jika migrasi gagal: hentikan proses startup dengan selamat, kekalkan fail snapshot `PreMigration/`, tulis ralat terperinci ke `database.log`, dan paparkan dialog pemulihan kepada pengguna.
5. Ujian automatik Fasa 2 & 15 wajib menguji: migrasi dari DB kosong, migrasi naik taraf dari setiap versi skema terdahulu dengan data sampel realistik, dan simulasi rollback apabila migrasi gagal.
