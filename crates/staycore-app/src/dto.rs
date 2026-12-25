//! Serializable DTOs passed between `staycore-app`, Tauri IPC, and the React UI.

use serde::{Deserialize, Serialize};
use staycore_config::EnvironmentWarning;

/// Safe public information about an authenticated user.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserDto {
    /// User UUID.
    pub id: String,
    /// Login username.
    pub username: String,
    /// Display name.
    pub display_name: String,
    /// Whether account is active.
    pub is_active: bool,
    /// Whether user can access all properties.
    pub all_properties_access: bool,
    /// Assigned role codes.
    pub roles: Vec<String>,
    /// Effective permission codes.
    pub permissions: Vec<String>,
    /// Explicitly assigned property IDs (when `all_properties_access` is false).
    pub property_ids: Vec<String>,
}

/// Login/setup status returned at startup.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapStateDto {
    /// Whether the first administrator has been created.
    pub initial_setup_completed: bool,
    /// Active UI language (`"en"` or `"ms"`).
    pub language: String,
    /// Active theme (`"light"` or `"dark"`).
    pub theme: String,
    /// Optional remembered login username (never password).
    pub remembered_username: Option<String>,
    /// Environment advisories (e.g. Windows 10 EOL).
    pub warnings: Vec<EnvironmentWarning>,
    /// Active authenticated user, if any.
    pub current_user: Option<UserDto>,
    /// Session token returned only when authenticated.
    pub session_token: Option<String>,
}

/// Result of Initial Setup (includes one-time recovery codes shown ONLY once).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupResultDto {
    /// Created administrator user.
    pub user: UserDto,
    /// Active session token.
    pub session_token: String,
    /// One-time recovery codes (user must print/store offline).
    pub recovery_codes: Vec<String>,
}

/// Result of login.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginResultDto {
    /// Authenticated user.
    pub user: UserDto,
    /// Session token held in frontend memory for IPC requests.
    pub session_token: String,
}

/// Role summary for Staff Management.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleDto {
    /// Role ID.
    pub id: String,
    /// Role code.
    pub code: String,
    /// Role display name.
    pub name: String,
}

/// Currency entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrencyDto {
    /// ISO 4217 code.
    pub code: String,
    /// Name.
    pub name: String,
    /// Symbol.
    pub symbol: String,
    /// Minor-unit decimal exponent.
    pub minor_unit_exponent: u8,
}

/// Property summary with full letterhead, contact, tax, logo & invoice-policy fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PropertyDto {
    /// Property ID.
    pub id: String,
    /// Unique short code.
    pub code: String,
    /// Display name.
    pub name: String,
    /// Property type.
    pub property_type: String,
    /// Street address line.
    pub address: Option<String>,
    /// City.
    pub city: Option<String>,
    /// State / province.
    pub state: Option<String>,
    /// Postal code.
    pub postal_code: Option<String>,
    /// Country code / name.
    pub country_code: Option<String>,
    /// Phone number.
    pub phone: Option<String>,
    /// Fax number.
    pub fax: Option<String>,
    /// Contact email (optional, offline letterhead only).
    pub email_optional: Option<String>,
    /// Website URL (optional, letterhead only).
    pub website: Option<String>,
    /// Business / Company Registration No. (e.g. SSM).
    pub business_reg_no: Option<String>,
    /// Tax / SST Registration No.
    pub tax_reg_no: Option<String>,
    /// Relative or managed logo file name inside `Attachments/PropertyLogos/`.
    pub logo_path: Option<String>,
    /// Primary operating currency code.
    pub currency_code: String,
    /// IANA timezone.
    pub timezone: String,
    /// Default check-in time (`HH:MM`).
    pub default_check_in_time: String,
    /// Default check-out time (`HH:MM`).
    pub default_check_out_time: String,
    /// Invoice number prefix (`INV`).
    pub invoice_prefix: String,
    /// Receipt number prefix (`RCP`).
    pub receipt_prefix: String,
    /// Reservation number prefix (`RES`).
    pub reservation_prefix: String,
    /// Custom invoice / receipt footer terms.
    pub invoice_terms: Option<String>,
    /// Active flag.
    pub is_active: bool,
}

/// Editable property profile payload for creating or updating a property.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropertyInput {
    /// Unique short code.
    pub code: String,
    /// Display name.
    pub name: String,
    /// Property type (`hotel`, `homestay`, `guesthouse`, `resort`, `motel`, `hostel`, `other`).
    pub property_type: String,
    /// Street address.
    pub address: Option<String>,
    /// City.
    pub city: Option<String>,
    /// State.
    pub state: Option<String>,
    /// Postal code.
    pub postal_code: Option<String>,
    /// Country code/name.
    pub country_code: Option<String>,
    /// Telephone number.
    pub phone: Option<String>,
    /// Fax number.
    pub fax: Option<String>,
    /// Contact email address.
    pub email_optional: Option<String>,
    /// Website URL.
    pub website: Option<String>,
    /// Business / SSM registration number.
    pub business_reg_no: Option<String>,
    /// Tax / SST registration number.
    pub tax_reg_no: Option<String>,
    /// Managed logo filename (stored under `Attachments/PropertyLogos/`).
    pub logo_path: Option<String>,
    /// Currency code (`MYR`, `USD`, etc.).
    pub currency_code: String,
    /// Timezone (`Asia/Kuala_Lumpur`).
    pub timezone: String,
    /// Default check-in time (`15:00`).
    pub default_check_in_time: String,
    /// Default check-out time (`12:00`).
    pub default_check_out_time: String,
    /// Invoice prefix (`INV`).
    pub invoice_prefix: String,
    /// Receipt prefix (`RCP`).
    pub receipt_prefix: String,
    /// Reservation prefix (`RES`).
    pub reservation_prefix: String,
    /// Custom invoice / receipt footer terms.
    pub invoice_terms: Option<String>,
}

/// Tax rule entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxRuleDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Code (e.g. `SST`).
    pub code: String,
    /// Display name.
    pub name: String,
    /// `percent_bp`, `fixed_per_night_minor`, or `fixed_per_stay_minor`.
    pub calc_type: String,
    /// Basis points or minor units.
    pub rate_value: i64,
    /// Active flag.
    pub is_active: bool,
}

/// Building floor summary (used by Room Plan / Floor View).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FloorDto {
    /// Floor ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Building ID.
    pub building_id: String,
    /// Numeric floor number (`0` = Ground, `1` = Level 1, ...).
    pub floor_number: i64,
    /// Display label (e.g. `"Level 1"`, `"Ground Floor"`).
    pub label: String,
}

/// Room type summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomTypeDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Code.
    pub code: String,
    /// Name.
    pub name: String,
    /// Optional description (e.g. bed type, amenities note).
    pub description: Option<String>,
    /// Max adults.
    pub max_adults: i64,
    /// Max children.
    pub max_children: i64,
    /// Base rate in minor units.
    pub base_rate_minor: i64,
    /// Count of active physical rooms assigned to this room type.
    pub rooms_count: i64,
}

/// Room summary (operational status separate from future bookings).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoomDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Property name.
    pub property_name: String,
    /// Optional floor ID.
    pub floor_id: Option<String>,
    /// Optional floor label (e.g. `"Level 1"`).
    pub floor_label: Option<String>,
    /// Room type ID.
    pub room_type_id: String,
    /// Room type name.
    pub room_type_name: String,
    /// Room number/label.
    pub room_number: String,
    /// Display name.
    pub display_name: Option<String>,
    /// Effective base rate minor units.
    pub effective_rate_minor: i64,
    /// Optional bed type (`Queen Bed`, `King Bed`, `Twin (2 Single)`, ...).
    pub bed_type: Option<String>,
    /// Number of beds.
    pub bed_count: i64,
    /// Optional room size in square meters (`m²`).
    pub room_size_sqm: Option<i64>,
    /// Smoking policy (`non_smoking`, `smoking`, `outdoor_only`).
    pub smoking_policy: String,
    /// Optional view (`Sea View`, `City View`, `Pool View`, ...).
    pub view_type: Option<String>,
    /// Optional comma-separated amenities list.
    pub amenities: Option<String>,
    /// Optional room notes / description.
    pub description: Option<String>,
    /// Optional max-guests override.
    pub capacity_override: Option<i64>,
    /// Operational status.
    pub operational_status: String,
    /// Housekeeping state.
    pub housekeeping_state: String,
    /// Active flag.
    pub is_active: bool,
}

/// Full editable room details payload for the Edit Room modal.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoomDetailsInput {
    /// Room type ID.
    pub room_type_id: String,
    /// Room number (required).
    pub room_number: String,
    /// Optional display name.
    pub display_name: Option<String>,
    /// Optional floor ID.
    pub floor_id: Option<String>,
    /// Optional nightly rate override in minor units.
    pub base_rate_override_minor: Option<i64>,
    /// Optional max-guests override.
    pub capacity_override: Option<i64>,
    /// Bed type (`King Bed`, `Queen Bed`, ...).
    pub bed_type: Option<String>,
    /// Number of beds (`>= 1`).
    pub bed_count: i64,
    /// Optional room size in `m²`.
    pub room_size_sqm: Option<i64>,
    /// Smoking policy (`non_smoking`, `smoking`, `outdoor_only`).
    pub smoking_policy: String,
    /// View type (`Sea View`, `City View`, ...).
    pub view_type: Option<String>,
    /// Comma-separated amenities.
    pub amenities: Option<String>,
    /// Room notes / description.
    pub description: Option<String>,
}

/// Guest summary (IC/passport is always masked unless explicitly revealed).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuestDto {
    /// ID.
    pub id: String,
    /// Unique guest code.
    pub guest_code: String,
    /// Title / salutation (`Mr`, `Mrs`, `Ms`, `Dr`, `Dato'`, ...).
    pub salutation: Option<String>,
    /// Full name.
    pub full_name: String,
    /// Gender (`male`, `female`, `other`).
    pub gender: Option<String>,
    /// Date of birth (`YYYY-MM-DD`).
    pub date_of_birth: Option<String>,
    /// Primary phone / WhatsApp.
    pub phone: Option<String>,
    /// Alternate / secondary phone.
    pub alt_phone: Option<String>,
    /// Email.
    pub email: Option<String>,
    /// Company / organization name.
    pub company_name: Option<String>,
    /// Street address.
    pub address: Option<String>,
    /// City.
    pub city: Option<String>,
    /// State / province.
    pub state: Option<String>,
    /// Postal code.
    pub postal_code: Option<String>,
    /// Country code / name.
    pub country_code: Option<String>,
    /// Nationality code.
    pub nationality_code: Option<String>,
    /// Category (`regular`, `returning`, `vip`, `corporate`, `group`).
    pub category: String,
    /// Document type if recorded.
    pub id_doc_type: Option<String>,
    /// Masked document number (e.g. `****1234`).
    pub id_doc_masked: Option<String>,
    /// Emergency contact full name.
    pub emergency_contact_name: Option<String>,
    /// Emergency contact phone.
    pub emergency_contact_phone: Option<String>,
    /// Guest vehicle registration plate number.
    pub vehicle_plate_no: Option<String>,
    /// Guest room preference notes (e.g. Non-smoking, High floor).
    pub room_preference: Option<String>,
    /// Notes.
    pub notes: Option<String>,
    /// Total reservations count.
    pub reservations_count: i64,
}

/// Editable guest registration card payload used by Add & Edit Guest.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GuestInput {
    /// Title / salutation.
    pub salutation: Option<String>,
    /// Full name (required).
    pub full_name: String,
    /// Gender (`male`, `female`, `other`).
    pub gender: Option<String>,
    /// Date of birth (`YYYY-MM-DD`).
    pub date_of_birth: Option<String>,
    /// Primary phone / WhatsApp.
    pub phone: Option<String>,
    /// Alternate phone.
    pub alt_phone: Option<String>,
    /// Email (optional).
    pub email: Option<String>,
    /// Company / organization name.
    pub company_name: Option<String>,
    /// Street address.
    pub address: Option<String>,
    /// City.
    pub city: Option<String>,
    /// State / province.
    pub state: Option<String>,
    /// Postal code.
    pub postal_code: Option<String>,
    /// Country code / name.
    pub country_code: Option<String>,
    /// Nationality code.
    pub nationality_code: Option<String>,
    /// Category (`regular`, `returning`, `vip`, `corporate`, `group`).
    pub category: String,
    /// ID document type (`ic`, `passport`, `driving_license`, `other`).
    pub id_doc_type: Option<String>,
    /// Raw ID / passport number (encrypted immediately; leave empty on edit to keep existing).
    pub id_doc_number: Option<String>,
    /// Emergency contact name.
    pub emergency_contact_name: Option<String>,
    /// Emergency contact phone.
    pub emergency_contact_phone: Option<String>,
    /// Vehicle plate number.
    pub vehicle_plate_no: Option<String>,
    /// Room preference summary.
    pub room_preference: Option<String>,
    /// General notes / remarks.
    pub notes: Option<String>,
}

/// Full payload for creating a new reservation from the Reception booking modal.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReservationInput {
    /// Property ID.
    pub property_id: String,
    /// Primary guest ID.
    pub guest_id: String,
    /// Room ID.
    pub room_id: String,
    /// Check-in date (`YYYY-MM-DD`).
    pub check_in_date: String,
    /// Check-out date (`YYYY-MM-DD`).
    pub check_out_date: String,
    /// Adults count (`>= 1`).
    pub adults_count: i64,
    /// Children count (`>= 0`).
    pub children_count: i64,
    /// Booking source (`walk_in`, `phone`, `direct`, `corporate`, `group`, `other`).
    pub source: String,
    /// Initial booking status (`confirmed`, `pending`, `waitlist`).
    pub initial_status: String,
    /// Optional group or company name.
    pub group_name: Option<String>,
    /// Optional nightly rate override in minor units (`None` uses room base rate).
    pub nightly_rate_override_minor: Option<i64>,
    /// Optional nightly discount in minor units.
    pub nightly_discount_minor: i64,
    /// Optional special requests (e.g. Early Check-in, Non-smoking).
    pub special_requests: Option<String>,
    /// Optional internal staff notes.
    pub notes: Option<String>,
}

/// Reservation segment summary (used for list views and Room Timeline Calendar).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReservationDto {
    /// Reservation ID.
    pub id: String,
    /// Reservation room segment ID.
    pub segment_id: String,
    /// Property ID.
    pub property_id: String,
    /// Property name.
    pub property_name: String,
    /// Reservation number.
    pub reservation_no: String,
    /// Primary guest ID.
    pub primary_guest_id: String,
    /// Primary guest name.
    pub guest_name: String,
    /// Room ID.
    pub room_id: String,
    /// Room number.
    pub room_number: String,
    /// Room type name.
    pub room_type_name: String,
    /// Reservation status.
    pub status: String,
    /// Segment status.
    pub segment_status: String,
    /// Check-in date (`YYYY-MM-DD`, inclusive).
    pub check_in_date: String,
    /// Check-out date (`YYYY-MM-DD`, exclusive).
    pub check_out_date: String,
    /// Currency code.
    pub currency_code: String,
    /// Frozen total room charge minor units from `reservation_rate_snapshots`.
    pub total_room_charge_minor: i64,
    /// Notes.
    pub notes: Option<String>,
}

/// Invoice summary with derived net paid and outstanding balance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Reservation ID (optional).
    pub reservation_id: Option<String>,
    /// Guest name.
    pub guest_name: String,
    /// Invoice number.
    pub invoice_no: String,
    /// Issue date.
    pub issue_date: String,
    /// Currency code.
    pub currency_code: String,
    /// Subtotal minor units.
    pub subtotal_minor: i64,
    /// Discount minor units.
    pub discount_minor: i64,
    /// Tax minor units.
    pub tax_minor: i64,
    /// Total minor units.
    pub total_minor: i64,
    /// Gross posted payments minor units.
    pub gross_paid_minor: i64,
    /// Posted refunds minor units.
    pub refunded_minor: i64,
    /// Outstanding balance minor units.
    pub outstanding_minor: i64,
    /// Document status (`draft`, `issued`, `voided`).
    pub status: String,
    /// Derived payment status (`unpaid`, `partial`, `fully_paid`, `refunded`).
    pub payment_status: String,
}

/// Payment record summary (preserving foreign-currency details).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaymentDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Invoice ID (if linked).
    pub invoice_id: Option<String>,
    /// Receipt number.
    pub receipt_no: String,
    /// Payment date (`YYYY-MM-DD`).
    pub payment_date: String,
    /// Method (`cash`, `card`, `bank_transfer`, `e_wallet`, `other`).
    pub payment_method: String,
    /// Deposit flag.
    pub is_deposit: bool,
    /// Manual reference number.
    pub reference_no: Option<String>,
    /// Original currency code.
    pub original_currency_code: String,
    /// Original amount in minor units.
    pub original_amount_minor: i64,
    /// FX rate scaled `10^8`.
    pub fx_rate_scaled: i64,
    /// Base property currency code.
    pub base_currency_code: String,
    /// Converted base amount in minor units.
    pub base_amount_minor: i64,
    /// Status (`posted`, `voided`).
    pub status: String,
}

/// Housekeeping task summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HousekeepingTaskDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Room ID.
    pub room_id: String,
    /// Room number.
    pub room_number: String,
    /// Task date.
    pub task_date: String,
    /// Task type.
    pub task_type: String,
    /// Status (`pending`, `in_progress`, `inspection`, `ready`, `cancelled`).
    pub status: String,
    /// Notes.
    pub notes: Option<String>,
}

/// Maintenance request summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaintenanceRequestDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Room ID (optional).
    pub room_id: Option<String>,
    /// Room number (optional).
    pub room_number: Option<String>,
    /// Title.
    pub title: String,
    /// Priority.
    pub priority: String,
    /// Status.
    pub status: String,
    /// Actual cost minor units.
    pub actual_cost_minor: Option<i64>,
    /// Currency code.
    pub currency_code: String,
}

/// Inventory item summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryItemDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Name.
    pub name: String,
    /// Category.
    pub category: String,
    /// Unit label.
    pub unit: String,
    /// Current quantity.
    pub current_qty: i64,
    /// Minimum stock alert threshold.
    pub min_stock_alert: i64,
    /// Unit cost minor units.
    pub unit_cost_minor: i64,
    /// Currency code.
    pub currency_code: String,
}

/// Expense summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExpenseDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Category name.
    pub category_name: String,
    /// Expense number.
    pub expense_no: String,
    /// Date (`YYYY-MM-DD`).
    pub expense_date: String,
    /// Description.
    pub description: String,
    /// Payment method.
    pub payment_method: String,
    /// Currency code.
    pub currency_code: String,
    /// Amount minor units.
    pub amount_minor: i64,
    /// Status.
    pub status: String,
}

/// End-of-Day closing summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EodClosingDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Locked business date.
    pub business_date: String,
    /// Closed timestamp UTC.
    pub closed_at: String,
    /// Currency code.
    pub currency_code: String,
    /// Snapshot JSON summary.
    pub summary_json: String,
}

/// Dashboard summary differentiating billed revenue, actual payments received, and outstanding balance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummaryDto {
    /// Business date (`YYYY-MM-DD`).
    pub business_date: String,
    /// Currency code of amounts (property currency or `"MIXED"` if multi-currency combined).
    pub currency_code: String,
    /// Total active rooms.
    pub total_rooms: i64,
    /// Rooms by operational status.
    pub available_rooms: i64,
    /// Reserved rooms.
    pub reserved_rooms: i64,
    /// Occupied rooms.
    pub occupied_rooms: i64,
    /// Cleaning rooms.
    pub cleaning_rooms: i64,
    /// Maintenance rooms.
    pub maintenance_rooms: i64,
    /// Out-of-service rooms.
    pub out_of_service_rooms: i64,
    /// Occupancy rate in basis points (`OOS` excluded by default).
    pub occupancy_bp: i64,
    /// Scheduled check-ins today.
    pub check_ins_today: i64,
    /// Scheduled check-outs today.
    pub check_outs_today: i64,
    /// Upcoming confirmed reservations after today.
    pub upcoming_reservations: i64,
    /// Billed invoice total for today (minor units).
    pub revenue_today_minor: i64,
    /// Billed invoice total for current month (minor units).
    pub revenue_month_minor: i64,
    /// Net payments actually received this month (minor units).
    pub payments_received_month_minor: i64,
    /// Outstanding balance across active issued invoices (minor units).
    pub outstanding_balance_minor: i64,
    /// Expenses recorded this month (minor units).
    pub expenses_month_minor: i64,
    /// Backup overdue warning flag (Option B reminder).
    pub backup_overdue: bool,
    /// Last verified backup timestamp UTC, if any.
    pub last_backup_at: Option<String>,
}

/// Backup history entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupHistoryDto {
    /// ID.
    pub id: String,
    /// Type (`manual`, `automatic`, `pre_migration`, `pre_restore`).
    pub backup_type: String,
    /// File name.
    pub file_name: String,
    /// Destination path.
    pub destination_path: String,
    /// File size in bytes.
    pub size_bytes: i64,
    /// Status.
    pub status: String,
    /// Creation timestamp UTC.
    pub created_at: String,
}

/// Global search match item (permission-filtered).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResultDto {
    /// Entity type (`guest`, `room`, `reservation`, `invoice`, `payment`).
    pub entity_type: String,
    /// Entity ID.
    pub entity_id: String,
    /// Display title.
    pub title: String,
    /// Short subtitle.
    pub subtitle: String,
}

/// System health diagnostic summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemHealthDto {
    /// Application version.
    pub app_version: String,
    /// Applied SQLite schema version.
    pub schema_version: u32,
    /// Integrity check result (`"ok"` or error).
    pub db_integrity: String,
    /// User data root directory.
    pub data_root: String,
    /// Database file size in bytes.
    pub db_size_bytes: u64,
    /// Environment warnings (including Windows 10 EOL).
    pub warnings: Vec<EnvironmentWarning>,
    /// Last verified backup timestamp UTC.
    pub last_backup_at: Option<String>,
    /// Whether backup is overdue under Option B schedule.
    pub backup_overdue: bool,
    /// Active log files and sizes.
    pub log_files: Vec<(String, u64)>,
}

/// Minimal printable document response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintPreviewDto {
    /// Document title.
    pub title: String,
    /// XSS-escaped HTML ready for preview/print.
    pub html: String,
}

/// Summary KPI tile returned with structured report data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportKpiDto {
    /// Display label.
    pub label: String,
    /// Formatted value string.
    pub value: String,
    /// Visual tone (`"blue"`, `"green"`, `"yellow"`, `"red"`, `"purple"`).
    pub tone: String,
}

/// Full structured report response including KPIs, table rows, and styled printable HTML.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportDataDto {
    /// Report identifier (`daily_operations`, `revenue_invoices`, `payments_collection`, ...).
    pub report_type: String,
    /// Report title.
    pub title: String,
    /// Short human-friendly subtitle.
    pub subtitle: String,
    /// Property name or `"All Properties"`.
    pub property_label: String,
    /// Inclusive start date (`YYYY-MM-DD`).
    pub start_date: String,
    /// Inclusive end date (`YYYY-MM-DD`).
    pub end_date: String,
    /// Currency code displayed.
    pub currency_code: String,
    /// KPI summary cards.
    pub kpis: Vec<ReportKpiDto>,
    /// Table column headers.
    pub headers: Vec<String>,
    /// Table body rows.
    pub rows: Vec<Vec<String>>,
    /// Zero-based indices of columns to right-align.
    pub right_align_cols: Vec<usize>,
    /// Explanatory note displayed below the report table.
    pub note: String,
    /// Styled, XSS-safe printable HTML document.
    pub html: String,
}

/// Saved document file discovered in STAYCORE's `Documents/` directories.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedDocumentDto {
    /// File name only (e.g. `INV-2026-00001_A4.pdf`).
    pub file_name: String,
    /// File format label (`"PDF"`, `"Excel"`, `"CSV"`, `"HTML"`).
    pub doc_type: String,
    /// Document category (`"invoices"`, `"receipts"`, `"reports"`).
    pub category: String,
    /// Full local filesystem path.
    pub file_path: String,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Last modified time formatted as `YYYY-MM-DD HH:MM`.
    pub modified_at: String,
}

/// Line item belonging to an invoice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceItemDto {
    /// Line item ID.
    pub id: String,
    /// Invoice ID.
    pub invoice_id: String,
    /// Type (`room_charge`, `extra_charge`, `discount`, `tax`, `service_charge`, `adjustment`).
    pub item_type: String,
    /// Description.
    pub description: String,
    /// Quantity.
    pub quantity: i64,
    /// Unit amount minor units (negative for discounts).
    pub unit_amount_minor: i64,
    /// Line total minor units.
    pub line_total_minor: i64,
}

/// Refund record summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefundDto {
    /// ID.
    pub id: String,
    /// Property ID.
    pub property_id: String,
    /// Payment ID.
    pub payment_id: String,
    /// Invoice ID (optional).
    pub invoice_id: Option<String>,
    /// Refund number.
    pub refund_no: String,
    /// Date (`YYYY-MM-DD`).
    pub refund_date: String,
    /// Refund method.
    pub refund_method: String,
    /// Base currency code.
    pub base_currency_code: String,
    /// Base amount minor units.
    pub base_amount_minor: i64,
    /// Reason.
    pub reason: String,
    /// Status.
    pub status: String,
}

/// Append-only audit event item for Dashboard Recent Activities.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEventDto {
    /// ID.
    pub id: String,
    /// Action key (e.g. `frontdesk.check_in`).
    pub action: String,
    /// Entity type.
    pub entity_type: String,
    /// Human-readable summary (free of sensitive PII/secrets).
    pub summary: String,
    /// Timestamp UTC RFC 3339.
    pub created_at: String,
}
