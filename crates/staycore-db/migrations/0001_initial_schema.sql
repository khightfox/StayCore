-- STAYCORE V1.0 Initial Schema (0001_initial_schema.sql)
-- Standalone SQLite 3, multi-property active, integer minor units only (NO REAL/FLOAT for money).

CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schema_meta (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    installation_id TEXT NOT NULL UNIQUE,
    app_version TEXT NOT NULL,
    initial_setup_completed INTEGER NOT NULL DEFAULT 0 CHECK (initial_setup_completed IN (0, 1)),
    initial_setup_completed_at TEXT,
    default_language TEXT NOT NULL DEFAULT 'en' CHECK (default_language IN ('en', 'ms')),
    default_currency_code TEXT NOT NULL DEFAULT 'MYR',
    guest_doc_storage_enabled INTEGER NOT NULL DEFAULT 0 CHECK (guest_doc_storage_enabled IN (0, 1)),
    guest_doc_retention_days INTEGER CHECK (guest_doc_retention_days IS NULL OR guest_doc_retention_days > 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS currencies (
    code TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    symbol TEXT NOT NULL,
    minor_unit_exponent INTEGER NOT NULL CHECK (minor_unit_exponent BETWEEN 0 AND 4),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE IF NOT EXISTS roles (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT,
    is_system INTEGER NOT NULL DEFAULT 0 CHECK (is_system IN (0, 1)),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS permissions (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    module TEXT NOT NULL,
    description TEXT
);

CREATE TABLE IF NOT EXISTS role_permissions (
    role_id TEXT NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    permission_id TEXT NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    PRIMARY KEY (role_id, permission_id)
);

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (length(username) >= 4),
    display_name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    must_change_password INTEGER NOT NULL DEFAULT 0 CHECK (must_change_password IN (0, 1)),
    all_properties_access INTEGER NOT NULL DEFAULT 0 CHECK (all_properties_access IN (0, 1)),
    failed_login_count INTEGER NOT NULL DEFAULT 0,
    locked_until TEXT,
    last_login_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_roles (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role_id TEXT NOT NULL REFERENCES roles(id) ON DELETE RESTRICT,
    PRIMARY KEY (user_id, role_id)
);

CREATE TABLE IF NOT EXISTS properties (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    property_type TEXT NOT NULL CHECK (property_type IN ('hotel', 'homestay', 'guesthouse', 'resort', 'motel', 'hostel', 'other')),
    address TEXT,
    city TEXT,
    state TEXT,
    postal_code TEXT,
    country_code TEXT,
    phone TEXT,
    email_optional TEXT,
    business_reg_no TEXT,
    tax_reg_no TEXT,
    logo_path TEXT,
    currency_code TEXT NOT NULL DEFAULT 'MYR' REFERENCES currencies(code),
    timezone TEXT NOT NULL DEFAULT 'Asia/Kuala_Lumpur',
    date_format TEXT NOT NULL DEFAULT 'YYYY-MM-DD',
    default_check_in_time TEXT NOT NULL DEFAULT '15:00',
    default_check_out_time TEXT NOT NULL DEFAULT '12:00',
    invoice_prefix TEXT NOT NULL DEFAULT 'INV',
    receipt_prefix TEXT NOT NULL DEFAULT 'RCP',
    reservation_prefix TEXT NOT NULL DEFAULT 'RES',
    invoice_terms TEXT,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_property_access (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    property_id TEXT NOT NULL REFERENCES properties(id) ON DELETE RESTRICT,
    PRIMARY KEY (user_id, property_id)
);

CREATE TABLE IF NOT EXISTS recovery_codes (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    code_hash TEXT NOT NULL,
    used_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS login_history (
    id TEXT PRIMARY KEY,
    user_id TEXT REFERENCES users(id),
    attempted_username TEXT NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('success', 'invalid_credentials', 'locked', 'inactive', 'recovery_used')),
    occurred_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL,
    last_active_at TEXT NOT NULL,
    expires_at TEXT NOT NULL,
    revoked_at TEXT
);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_by TEXT REFERENCES users(id),
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_events (
    id TEXT PRIMARY KEY,
    property_id TEXT REFERENCES properties(id),
    actor_user_id TEXT REFERENCES users(id),
    action TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT,
    summary TEXT NOT NULL,
    metadata_json TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_prop_time ON audit_events(property_id, created_at);
CREATE INDEX IF NOT EXISTS idx_audit_entity ON audit_events(entity_type, entity_id);
CREATE INDEX IF NOT EXISTS idx_audit_actor ON audit_events(actor_user_id, created_at);

CREATE TABLE IF NOT EXISTS tax_rules (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    calc_type TEXT NOT NULL CHECK (calc_type IN ('percent_bp', 'fixed_per_night_minor', 'fixed_per_stay_minor')),
    rate_value INTEGER NOT NULL CHECK (rate_value >= 0),
    apply_order INTEGER NOT NULL DEFAULT 10,
    compound_on_previous INTEGER NOT NULL DEFAULT 0 CHECK (compound_on_previous IN (0, 1)),
    applies_to TEXT NOT NULL DEFAULT 'all_charges' CHECK (applies_to IN ('room_only', 'all_charges', 'selected_charges')),
    effective_from TEXT NOT NULL,
    effective_to TEXT,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    UNIQUE (property_id, code, effective_from)
);

CREATE TABLE IF NOT EXISTS buildings (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    UNIQUE (property_id, code)
);

CREATE TABLE IF NOT EXISTS floors (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    building_id TEXT NOT NULL REFERENCES buildings(id),
    floor_number INTEGER NOT NULL,
    label TEXT NOT NULL,
    UNIQUE (building_id, floor_number)
);

CREATE TABLE IF NOT EXISTS room_types (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    code TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT,
    max_adults INTEGER NOT NULL CHECK (max_adults >= 1),
    max_children INTEGER NOT NULL DEFAULT 0 CHECK (max_children >= 0),
    base_rate_minor INTEGER NOT NULL CHECK (base_rate_minor >= 0),
    amenities_json TEXT NOT NULL DEFAULT '[]',
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    UNIQUE (property_id, code)
);

CREATE TABLE IF NOT EXISTS rooms (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    building_id TEXT REFERENCES buildings(id),
    floor_id TEXT REFERENCES floors(id),
    room_type_id TEXT NOT NULL REFERENCES room_types(id),
    room_number TEXT NOT NULL,
    display_name TEXT,
    capacity_override INTEGER CHECK (capacity_override IS NULL OR capacity_override >= 1),
    base_rate_override_minor INTEGER CHECK (base_rate_override_minor IS NULL OR base_rate_override_minor >= 0),
    operational_status TEXT NOT NULL DEFAULT 'available' CHECK (operational_status IN ('available', 'reserved', 'occupied', 'cleaning', 'maintenance', 'out_of_service')),
    housekeeping_state TEXT NOT NULL DEFAULT 'clean' CHECK (housekeeping_state IN ('clean', 'dirty', 'cleaning_in_progress', 'inspection', 'ready')),
    description TEXT,
    image_path TEXT,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (property_id, room_number)
);
CREATE INDEX IF NOT EXISTS idx_rooms_prop_status ON rooms(property_id, operational_status);
CREATE INDEX IF NOT EXISTS idx_rooms_prop_type ON rooms(property_id, room_type_id);

CREATE TABLE IF NOT EXISTS rate_plans (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    room_type_id TEXT NOT NULL REFERENCES room_types(id),
    name TEXT NOT NULL,
    plan_type TEXT NOT NULL CHECK (plan_type IN ('base', 'weekday_weekend', 'seasonal', 'promo', 'long_stay')),
    priority INTEGER NOT NULL DEFAULT 10,
    effective_from TEXT NOT NULL,
    effective_to TEXT,
    min_stay_nights INTEGER NOT NULL DEFAULT 1 CHECK (min_stay_nights >= 1),
    days_of_week_mask INTEGER NOT NULL DEFAULT 127,
    rate_minor INTEGER CHECK (rate_minor IS NULL OR rate_minor >= 0),
    discount_bp INTEGER CHECK (discount_bp IS NULL OR (discount_bp >= 0 AND discount_bp <= 10000)),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (effective_to IS NULL OR effective_to >= effective_from)
);

CREATE TABLE IF NOT EXISTS guests (
    id TEXT PRIMARY KEY,
    guest_code TEXT NOT NULL UNIQUE,
    full_name TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    phone TEXT,
    email TEXT,
    address TEXT,
    city TEXT,
    state TEXT,
    postal_code TEXT,
    country_code TEXT,
    nationality_code TEXT,
    category TEXT NOT NULL DEFAULT 'regular' CHECK (category IN ('regular', 'returning', 'vip', 'corporate', 'group')),
    preferences_json TEXT NOT NULL DEFAULT '{}',
    notes TEXT,
    id_doc_type TEXT CHECK (id_doc_type IS NULL OR id_doc_type IN ('ic', 'passport', 'driving_license', 'other')),
    id_doc_last4 TEXT,
    id_doc_number_enc BLOB,
    id_doc_nonce BLOB,
    id_doc_lookup_hmac TEXT,
    is_archived INTEGER NOT NULL DEFAULT 0 CHECK (is_archived IN (0, 1)),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_guests_norm_name ON guests(normalized_name);
CREATE INDEX IF NOT EXISTS idx_guests_phone ON guests(phone);
CREATE INDEX IF NOT EXISTS idx_guests_email ON guests(email);
CREATE INDEX IF NOT EXISTS idx_guests_hmac ON guests(id_doc_lookup_hmac);

CREATE TABLE IF NOT EXISTS guest_documents (
    id TEXT PRIMARY KEY,
    guest_id TEXT NOT NULL REFERENCES guests(id),
    property_id TEXT REFERENCES properties(id),
    doc_type TEXT NOT NULL CHECK (doc_type IN ('ic_front', 'ic_back', 'passport', 'other')),
    original_ext TEXT NOT NULL CHECK (original_ext IN ('jpg', 'jpeg', 'png', 'pdf')),
    storage_rel_path TEXT NOT NULL UNIQUE,
    sha256_ciphertext TEXT NOT NULL,
    encryption_version INTEGER NOT NULL DEFAULT 1,
    wrapped_dek BLOB NOT NULL,
    nonce BLOB NOT NULL,
    consent_recorded_at TEXT,
    retention_delete_after TEXT,
    deleted_at TEXT,
    deleted_by TEXT REFERENCES users(id),
    uploaded_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS guest_feedback (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    guest_id TEXT REFERENCES guests(id),
    reservation_id TEXT,
    entry_type TEXT NOT NULL CHECK (entry_type IN ('feedback', 'complaint', 'lost_and_found')),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'in_progress', 'resolved', 'closed')),
    description TEXT NOT NULL,
    resolution_note TEXT,
    created_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS reservations (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    reservation_no TEXT NOT NULL,
    primary_guest_id TEXT NOT NULL REFERENCES guests(id),
    source TEXT NOT NULL DEFAULT 'walk_in' CHECK (source IN ('walk_in', 'phone', 'direct', 'corporate', 'group', 'other')),
    group_name TEXT,
    status TEXT NOT NULL CHECK (status IN ('waitlist', 'pending', 'confirmed', 'checked_in', 'completed', 'cancelled', 'no_show')),
    check_in_date TEXT NOT NULL,
    check_out_date TEXT NOT NULL,
    adults_count INTEGER NOT NULL DEFAULT 1 CHECK (adults_count >= 1),
    children_count INTEGER NOT NULL DEFAULT 0 CHECK (children_count >= 0),
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    notes TEXT,
    special_requests TEXT,
    cancel_reason TEXT,
    cancelled_at TEXT,
    cancelled_by TEXT REFERENCES users(id),
    created_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (check_out_date > check_in_date),
    UNIQUE (property_id, reservation_no)
);
CREATE INDEX IF NOT EXISTS idx_res_prop_status_dates ON reservations(property_id, status, check_in_date, check_out_date);
CREATE INDEX IF NOT EXISTS idx_res_guest ON reservations(primary_guest_id);

CREATE TABLE IF NOT EXISTS reservation_rooms (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    reservation_id TEXT NOT NULL REFERENCES reservations(id),
    room_id TEXT NOT NULL REFERENCES rooms(id),
    room_type_id TEXT NOT NULL REFERENCES room_types(id),
    check_in_date TEXT NOT NULL,
    check_out_date TEXT NOT NULL,
    segment_status TEXT NOT NULL CHECK (segment_status IN ('active', 'checked_in', 'checked_out', 'moved', 'cancelled', 'no_show')),
    adults_count INTEGER NOT NULL DEFAULT 1 CHECK (adults_count >= 1),
    children_count INTEGER NOT NULL DEFAULT 0 CHECK (children_count >= 0),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    CHECK (check_out_date > check_in_date)
);
CREATE INDEX IF NOT EXISTS idx_res_rooms_lookup ON reservation_rooms(room_id, check_in_date, check_out_date, segment_status);
CREATE INDEX IF NOT EXISTS idx_res_rooms_res ON reservation_rooms(reservation_id);

-- Defense-in-depth anti-overlap triggers ([check_in_date, check_out_date) half-open interval)
CREATE TRIGGER IF NOT EXISTS trg_res_rooms_no_overlap_insert
BEFORE INSERT ON reservation_rooms
WHEN NEW.segment_status IN ('active', 'checked_in')
BEGIN
    SELECT RAISE(ABORT, 'ROOM_BOOKING_OVERLAP')
    WHERE EXISTS (
        SELECT 1 FROM reservation_rooms existing
        WHERE existing.room_id = NEW.room_id
          AND existing.segment_status IN ('active', 'checked_in')
          AND existing.check_in_date < NEW.check_out_date
          AND existing.check_out_date > NEW.check_in_date
    );
END;

CREATE TRIGGER IF NOT EXISTS trg_res_rooms_no_overlap_update
BEFORE UPDATE OF room_id, check_in_date, check_out_date, segment_status ON reservation_rooms
WHEN NEW.segment_status IN ('active', 'checked_in')
BEGIN
    SELECT RAISE(ABORT, 'ROOM_BOOKING_OVERLAP')
    WHERE EXISTS (
        SELECT 1 FROM reservation_rooms existing
        WHERE existing.id != NEW.id
          AND existing.room_id = NEW.room_id
          AND existing.segment_status IN ('active', 'checked_in')
          AND existing.check_in_date < NEW.check_out_date
          AND existing.check_out_date > NEW.check_in_date
    );
END;

CREATE TABLE IF NOT EXISTS reservation_rate_snapshots (
    id TEXT PRIMARY KEY,
    reservation_room_id TEXT NOT NULL REFERENCES reservation_rooms(id),
    stay_date TEXT NOT NULL,
    rate_plan_id TEXT REFERENCES rate_plans(id),
    rate_plan_name_snapshot TEXT NOT NULL,
    nightly_rate_minor INTEGER NOT NULL CHECK (nightly_rate_minor >= 0),
    discount_minor INTEGER NOT NULL DEFAULT 0 CHECK (discount_minor >= 0),
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    UNIQUE (reservation_room_id, stay_date)
);

CREATE TABLE IF NOT EXISTS reservation_guests (
    id TEXT PRIMARY KEY,
    reservation_id TEXT NOT NULL REFERENCES reservations(id),
    reservation_room_id TEXT REFERENCES reservation_rooms(id),
    guest_id TEXT NOT NULL REFERENCES guests(id),
    is_primary INTEGER NOT NULL DEFAULT 0 CHECK (is_primary IN (0, 1)),
    UNIQUE (reservation_id, guest_id)
);

CREATE TABLE IF NOT EXISTS stays (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    reservation_room_id TEXT NOT NULL UNIQUE REFERENCES reservation_rooms(id),
    actual_check_in_at TEXT NOT NULL,
    actual_check_out_at TEXT,
    is_early_check_in INTEGER NOT NULL DEFAULT 0 CHECK (is_early_check_in IN (0, 1)),
    is_late_check_out INTEGER NOT NULL DEFAULT 0 CHECK (is_late_check_out IN (0, 1)),
    key_card_ref TEXT,
    key_returned_at TEXT,
    checked_in_by TEXT NOT NULL REFERENCES users(id),
    checked_out_by TEXT REFERENCES users(id),
    notes TEXT
);

CREATE TABLE IF NOT EXISTS document_sequences (
    property_id TEXT NOT NULL REFERENCES properties(id),
    doc_type TEXT NOT NULL CHECK (doc_type IN ('reservation', 'invoice', 'receipt', 'refund', 'expense', 'guest')),
    period_key TEXT NOT NULL,
    last_number INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (property_id, doc_type, period_key)
);

CREATE TABLE IF NOT EXISTS invoices (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    reservation_id TEXT REFERENCES reservations(id),
    guest_id TEXT NOT NULL REFERENCES guests(id),
    invoice_no TEXT NOT NULL,
    issue_date TEXT NOT NULL,
    due_date TEXT,
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    subtotal_minor INTEGER NOT NULL CHECK (subtotal_minor >= 0),
    discount_minor INTEGER NOT NULL DEFAULT 0 CHECK (discount_minor >= 0),
    tax_minor INTEGER NOT NULL DEFAULT 0 CHECK (tax_minor >= 0),
    total_minor INTEGER NOT NULL CHECK (total_minor >= 0),
    status TEXT NOT NULL DEFAULT 'issued' CHECK (status IN ('draft', 'issued', 'voided')),
    payment_status TEXT NOT NULL DEFAULT 'unpaid' CHECK (payment_status IN ('unpaid', 'partial', 'fully_paid', 'refunded')),
    void_reason TEXT,
    voided_at TEXT,
    voided_by TEXT REFERENCES users(id),
    created_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (property_id, invoice_no)
);
CREATE INDEX IF NOT EXISTS idx_invoices_prop_date ON invoices(property_id, issue_date, status);
CREATE INDEX IF NOT EXISTS idx_invoices_prop_pay_status ON invoices(property_id, payment_status);

CREATE TABLE IF NOT EXISTS invoice_items (
    id TEXT PRIMARY KEY,
    invoice_id TEXT NOT NULL REFERENCES invoices(id),
    item_type TEXT NOT NULL CHECK (item_type IN ('room_charge', 'extra_charge', 'discount', 'tax', 'service_charge', 'adjustment')),
    description TEXT NOT NULL,
    service_date TEXT,
    quantity INTEGER NOT NULL DEFAULT 1 CHECK (quantity > 0),
    unit_amount_minor INTEGER NOT NULL,
    line_total_minor INTEGER NOT NULL,
    tax_rule_id TEXT REFERENCES tax_rules(id),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS cashier_shifts (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    opened_by TEXT NOT NULL REFERENCES users(id),
    closed_by TEXT REFERENCES users(id),
    business_date TEXT NOT NULL,
    opened_at TEXT NOT NULL,
    closed_at TEXT,
    opening_cash_minor INTEGER NOT NULL CHECK (opening_cash_minor >= 0),
    expected_cash_minor INTEGER,
    actual_cash_minor INTEGER,
    variance_minor INTEGER,
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'closed')),
    notes TEXT
);

CREATE TABLE IF NOT EXISTS payments (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    invoice_id TEXT REFERENCES invoices(id),
    reservation_id TEXT REFERENCES reservations(id),
    receipt_no TEXT NOT NULL,
    payment_date TEXT NOT NULL,
    paid_at TEXT NOT NULL,
    payment_method TEXT NOT NULL CHECK (payment_method IN ('cash', 'card', 'bank_transfer', 'e_wallet', 'other')),
    is_deposit INTEGER NOT NULL DEFAULT 0 CHECK (is_deposit IN (0, 1)),
    reference_no TEXT,
    original_currency_code TEXT NOT NULL REFERENCES currencies(code),
    original_amount_minor INTEGER NOT NULL CHECK (original_amount_minor > 0),
    fx_rate_scaled INTEGER NOT NULL CHECK (fx_rate_scaled > 0),
    base_currency_code TEXT NOT NULL REFERENCES currencies(code),
    base_amount_minor INTEGER NOT NULL CHECK (base_amount_minor > 0),
    status TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'voided')),
    void_reason TEXT,
    voided_at TEXT,
    voided_by TEXT REFERENCES users(id),
    cashier_shift_id TEXT REFERENCES cashier_shifts(id),
    recorded_by TEXT NOT NULL REFERENCES users(id),
    notes TEXT,
    created_at TEXT NOT NULL,
    UNIQUE (property_id, receipt_no)
);
CREATE INDEX IF NOT EXISTS idx_payments_prop_date ON payments(property_id, payment_date, status);
CREATE INDEX IF NOT EXISTS idx_payments_invoice ON payments(invoice_id);

CREATE TABLE IF NOT EXISTS payment_allocations (
    id TEXT PRIMARY KEY,
    payment_id TEXT NOT NULL REFERENCES payments(id),
    invoice_id TEXT NOT NULL REFERENCES invoices(id),
    allocated_base_amount_minor INTEGER NOT NULL CHECK (allocated_base_amount_minor > 0),
    created_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    UNIQUE (payment_id, invoice_id)
);

CREATE TABLE IF NOT EXISTS refunds (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    payment_id TEXT NOT NULL REFERENCES payments(id),
    invoice_id TEXT REFERENCES invoices(id),
    refund_no TEXT NOT NULL,
    refund_date TEXT NOT NULL,
    refund_method TEXT NOT NULL CHECK (refund_method IN ('cash', 'card', 'bank_transfer', 'e_wallet', 'other')),
    base_currency_code TEXT NOT NULL REFERENCES currencies(code),
    base_amount_minor INTEGER NOT NULL CHECK (base_amount_minor > 0),
    original_currency_code TEXT NOT NULL REFERENCES currencies(code),
    original_amount_minor INTEGER NOT NULL CHECK (original_amount_minor > 0),
    fx_rate_scaled INTEGER NOT NULL CHECK (fx_rate_scaled > 0),
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'voided')),
    approved_by TEXT REFERENCES users(id),
    recorded_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    UNIQUE (property_id, refund_no)
);

CREATE TABLE IF NOT EXISTS housekeeping_tasks (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    room_id TEXT NOT NULL REFERENCES rooms(id),
    task_date TEXT NOT NULL,
    task_type TEXT NOT NULL CHECK (task_type IN ('checkout_clean', 'stayover_clean', 'deep_clean', 'inspection')),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'in_progress', 'inspection', 'ready', 'cancelled')),
    assigned_to TEXT REFERENCES users(id),
    inspected_by TEXT REFERENCES users(id),
    started_at TEXT,
    completed_at TEXT,
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS maintenance_requests (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    room_id TEXT REFERENCES rooms(id),
    asset_name TEXT,
    title TEXT NOT NULL,
    description TEXT,
    priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high', 'critical')),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'scheduled', 'in_progress', 'completed', 'cancelled')),
    assigned_to TEXT REFERENCES users(id),
    scheduled_date TEXT,
    completed_at TEXT,
    estimated_cost_minor INTEGER CHECK (estimated_cost_minor IS NULL OR estimated_cost_minor >= 0),
    actual_cost_minor INTEGER CHECK (actual_cost_minor IS NULL OR actual_cost_minor >= 0),
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    created_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS suppliers (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    name TEXT NOT NULL,
    contact_person TEXT,
    phone TEXT,
    email TEXT,
    notes TEXT,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE IF NOT EXISTS inventory_items (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    sku TEXT,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    unit TEXT NOT NULL,
    current_qty INTEGER NOT NULL DEFAULT 0,
    min_stock_alert INTEGER NOT NULL DEFAULT 0 CHECK (min_stock_alert >= 0),
    unit_cost_minor INTEGER NOT NULL DEFAULT 0 CHECK (unit_cost_minor >= 0),
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE IF NOT EXISTS inventory_movements (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    item_id TEXT NOT NULL REFERENCES inventory_items(id),
    movement_type TEXT NOT NULL CHECK (movement_type IN ('stock_in', 'stock_out', 'adjustment')),
    qty_delta INTEGER NOT NULL CHECK (qty_delta != 0),
    unit_cost_minor INTEGER CHECK (unit_cost_minor IS NULL OR unit_cost_minor >= 0),
    supplier_id TEXT REFERENCES suppliers(id),
    reference_no TEXT,
    notes TEXT,
    recorded_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS expense_categories (
    id TEXT PRIMARY KEY,
    property_id TEXT REFERENCES properties(id),
    name TEXT NOT NULL,
    category_type TEXT NOT NULL CHECK (category_type IN ('operating', 'utility', 'maintenance', 'supplier', 'petty_cash', 'other')),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE IF NOT EXISTS expenses (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    category_id TEXT NOT NULL REFERENCES expense_categories(id),
    expense_no TEXT NOT NULL,
    expense_date TEXT NOT NULL,
    vendor_name TEXT,
    description TEXT NOT NULL,
    payment_method TEXT NOT NULL CHECK (payment_method IN ('cash', 'card', 'bank_transfer', 'e_wallet', 'other')),
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    amount_minor INTEGER NOT NULL CHECK (amount_minor > 0),
    status TEXT NOT NULL DEFAULT 'posted' CHECK (status IN ('posted', 'voided')),
    void_reason TEXT,
    supplier_id TEXT REFERENCES suppliers(id),
    maintenance_request_id TEXT REFERENCES maintenance_requests(id),
    cashier_shift_id TEXT REFERENCES cashier_shifts(id),
    recorded_by TEXT NOT NULL REFERENCES users(id),
    created_at TEXT NOT NULL,
    UNIQUE (property_id, expense_no)
);

CREATE TABLE IF NOT EXISTS eod_closings (
    id TEXT PRIMARY KEY,
    property_id TEXT NOT NULL REFERENCES properties(id),
    business_date TEXT NOT NULL,
    closed_by TEXT NOT NULL REFERENCES users(id),
    closed_at TEXT NOT NULL,
    currency_code TEXT NOT NULL REFERENCES currencies(code),
    summary_json TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'closed' CHECK (status IN ('closed')),
    UNIQUE (property_id, business_date)
);

CREATE TABLE IF NOT EXISTS notifications (
    id TEXT PRIMARY KEY,
    property_id TEXT REFERENCES properties(id),
    severity TEXT NOT NULL CHECK (severity IN ('info', 'warning', 'high', 'critical')),
    category TEXT NOT NULL,
    title_key TEXT NOT NULL,
    message_params_json TEXT NOT NULL DEFAULT '{}',
    entity_type TEXT,
    entity_id TEXT,
    is_read INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    read_by TEXT REFERENCES users(id),
    read_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS backup_history (
    id TEXT PRIMARY KEY,
    backup_type TEXT NOT NULL CHECK (backup_type IN ('manual', 'automatic', 'pre_migration', 'pre_restore')),
    file_name TEXT NOT NULL,
    destination_path TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    sha256_file TEXT NOT NULL,
    schema_version INTEGER NOT NULL,
    app_version TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('verified', 'failed', 'pruned')),
    error_code TEXT,
    created_by TEXT REFERENCES users(id),
    created_at TEXT NOT NULL
);
