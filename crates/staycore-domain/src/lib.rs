//! Pure domain model and business rules for STAYCORE.
//!
//! No SQLite, filesystem, network, or Tauri dependencies are allowed in this crate.
//! All monetary calculations strictly use integer minor units (`i64` / `i128` intermediates).

use serde::{Deserialize, Serialize};

/// Fixed scale factor for foreign exchange rates (`1.00000000 = 100_000_000`).
pub const FX_RATE_SCALE: i64 = 100_000_000;

/// Fixed scale factor for basis points (`100.00% = 10_000`).
pub const BASIS_POINTS_SCALE: i64 = 10_000;

/// Domain validation errors.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DomainError {
    /// Invalid ISO date string (`YYYY-MM-DD`).
    #[error("Invalid date format (expected YYYY-MM-DD): {0}")]
    InvalidDate(String),
    /// Check-out date is not strictly after check-in date.
    #[error("Check-out date must be after check-in date")]
    InvalidDateRange,
    /// Currency code mismatch or unsupported exponent.
    #[error("Currency mismatch or invalid minor-unit exponent")]
    CurrencyMismatch,
    /// Integer overflow during financial arithmetic.
    #[error("Arithmetic overflow in monetary calculation")]
    Overflow,
    /// Invalid FX rate (must be positive).
    #[error("FX rate must be greater than zero")]
    InvalidFxRate,
    /// Generic validation error.
    #[error("{0}")]
    Validation(String),
}

/// Operational status of a physical room (distinct from reservation status).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomStatus {
    /// Ready and available for occupancy.
    Available,
    /// Reserved for imminent check-in.
    Reserved,
    /// Currently occupied by an active stay.
    Occupied,
    /// Requires or is undergoing housekeeping.
    Cleaning,
    /// Undergoing maintenance work.
    Maintenance,
    /// Temporarily removed from sellable inventory.
    OutOfService,
}

impl RoomStatus {
    /// Database string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Reserved => "reserved",
            Self::Occupied => "occupied",
            Self::Cleaning => "cleaning",
            Self::Maintenance => "maintenance",
            Self::OutOfService => "out_of_service",
        }
    }

    /// Parses a status string from DB/IPC.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "available" => Some(Self::Available),
            "reserved" => Some(Self::Reserved),
            "occupied" => Some(Self::Occupied),
            "cleaning" => Some(Self::Cleaning),
            "maintenance" => Some(Self::Maintenance),
            "out_of_service" => Some(Self::OutOfService),
            _ => None,
        }
    }
}

/// Housekeeping workflow state for a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HousekeepingState {
    /// Clean and ready.
    Clean,
    /// Dirty after check-out or stayover.
    Dirty,
    /// Cleaning task active.
    CleaningInProgress,
    /// Awaiting supervisor inspection.
    Inspection,
    /// Passed inspection and ready for guest.
    Ready,
}

/// Lifecycle status of a reservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservationStatus {
    /// Waiting for room availability.
    Waitlist,
    /// Created, awaiting confirmation.
    Pending,
    /// Confirmed booking.
    Confirmed,
    /// Guest has checked in.
    CheckedIn,
    /// Stay completed and checked out.
    Completed,
    /// Cancelled before completion.
    Cancelled,
    /// Guest did not arrive.
    NoShow,
}

impl ReservationStatus {
    /// Database string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Waitlist => "waitlist",
            Self::Pending => "pending",
            Self::Confirmed => "confirmed",
            Self::CheckedIn => "checked_in",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::NoShow => "no_show",
        }
    }
}

/// Derived payment status for an invoice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
    /// No net payment recorded.
    Unpaid,
    /// Net paid is greater than zero and less than invoice total.
    PartialPayment,
    /// Invoice total is settled.
    FullyPaid,
    /// Settled payments have been refunded.
    Refunded,
}

impl PaymentStatus {
    /// Database string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unpaid => "unpaid",
            Self::PartialPayment => "partial",
            Self::FullyPaid => "fully_paid",
            Self::Refunded => "refunded",
        }
    }

    /// Derives invoice payment status from exact integer totals.
    #[must_use]
    pub const fn derive(total_minor: i64, gross_paid_minor: i64, refunded_minor: i64) -> Self {
        let net_paid = gross_paid_minor.saturating_sub(refunded_minor);
        if refunded_minor > 0 && net_paid <= 0 {
            Self::Refunded
        } else if total_minor > 0 && net_paid >= total_minor {
            Self::FullyPaid
        } else if net_paid > 0 {
            Self::PartialPayment
        } else {
            Self::Unpaid
        }
    }
}

/// Monetary amount stored strictly as integer minor units (e.g. MYR 125.50 = `12550`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoneyMinor {
    /// Amount in currency minor units.
    pub amount_minor: i64,
    /// ISO 4217 currency minor-unit exponent (e.g. `2` for MYR, `0` for JPY).
    pub exponent: u8,
}

impl MoneyMinor {
    /// Creates a new integer minor-unit monetary value.
    #[must_use]
    pub const fn new(amount_minor: i64, exponent: u8) -> Self {
        Self {
            amount_minor,
            exponent,
        }
    }

    /// Checked addition ensuring matching minor-unit exponent.
    #[must_use]
    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        if self.exponent != rhs.exponent {
            return None;
        }
        self.amount_minor
            .checked_add(rhs.amount_minor)
            .map(|amount_minor| Self {
                amount_minor,
                exponent: self.exponent,
            })
    }

    /// Checked subtraction ensuring matching minor-unit exponent.
    #[must_use]
    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        if self.exponent != rhs.exponent {
            return None;
        }
        self.amount_minor
            .checked_sub(rhs.amount_minor)
            .map(|amount_minor| Self {
                amount_minor,
                exponent: self.exponent,
            })
    }
}

/// Divides `numerator / denominator` with **Round Half Up** semantics using `i128` intermediates.
///
/// # Errors
/// Returns [`DomainError::Overflow`] if the result does not fit in `i64` or denominator is zero.
pub fn div_round_half_up_i128(numerator: i128, denominator: i128) -> Result<i64, DomainError> {
    if denominator == 0 {
        return Err(DomainError::Overflow);
    }
    let sign = if (numerator < 0) ^ (denominator < 0) {
        -1_i128
    } else {
        1_i128
    };
    let num = numerator.unsigned_abs();
    let den = denominator.unsigned_abs();
    let q = num / den;
    let r = num % den;
    let rounded = if r.saturating_mul(2) >= den {
        q.checked_add(1).ok_or(DomainError::Overflow)?
    } else {
        q
    };
    let signed = i128::try_from(rounded)
        .map_err(|_| DomainError::Overflow)?
        .checked_mul(sign)
        .ok_or(DomainError::Overflow)?;
    i64::try_from(signed).map_err(|_| DomainError::Overflow)
}

/// Computes a percentage in basis points (`600` = `6.00%`) using **Round Half Up**.
///
/// # Errors
/// Returns [`DomainError::Overflow`] if intermediate multiplication overflows `i64`.
pub fn calc_percent_bp(amount_minor: i64, rate_bp: i64) -> Result<i64, DomainError> {
    let numerator = i128::from(amount_minor) * i128::from(rate_bp);
    div_round_half_up_i128(numerator, i128::from(BASIS_POINTS_SCALE))
}

/// Converts a foreign-currency amount into the property's base operating currency.
///
/// Handles differences in currency minor-unit exponents (e.g., JPY `0` → MYR `2`).
/// `fx_rate_scaled` is expressed as `1 unit of foreign currency = fx_rate_scaled / 10^8 units of base currency`.
///
/// # Errors
/// Returns [`DomainError::InvalidFxRate`] if `fx_rate_scaled <= 0` or [`DomainError::Overflow`] on overflow.
pub fn convert_currency_minor(
    original_amount_minor: i64,
    original_exponent: u8,
    base_exponent: u8,
    fx_rate_scaled: i64,
) -> Result<i64, DomainError> {
    if fx_rate_scaled <= 0 {
        return Err(DomainError::InvalidFxRate);
    }
    if original_exponent > 4 || base_exponent > 4 {
        return Err(DomainError::CurrencyMismatch);
    }
    let exp_diff = i32::from(base_exponent) - i32::from(original_exponent);
    let mut num = i128::from(original_amount_minor) * i128::from(fx_rate_scaled);
    let mut den = i128::from(FX_RATE_SCALE);
    if exp_diff > 0 {
        let factor = 10_i128.pow(u32::try_from(exp_diff).map_err(|_| DomainError::Overflow)?);
        num = num.checked_mul(factor).ok_or(DomainError::Overflow)?;
    } else if exp_diff < 0 {
        let factor = 10_i128.pow(u32::try_from(-exp_diff).map_err(|_| DomainError::Overflow)?);
        den = den.checked_mul(factor).ok_or(DomainError::Overflow)?;
    }
    div_round_half_up_i128(num, den)
}

/// Calculates occupancy rate in basis points (`10_000` = `100.00%`).
///
/// When `exclude_oos` is `true` (default hospitality standard per `O-07`), Out-of-Service
/// room-nights are subtracted from the denominator. Returns `0` if denominator is `<= 0`.
#[must_use]
pub fn calc_occupancy_bp(
    occupied_room_nights: i64,
    total_room_nights: i64,
    oos_room_nights: i64,
    exclude_oos: bool,
) -> i64 {
    let denom = if exclude_oos {
        total_room_nights.saturating_sub(oos_room_nights)
    } else {
        total_room_nights
    };
    if denom <= 0 || occupied_room_nights <= 0 {
        return 0;
    }
    let num = i128::from(occupied_room_nights) * i128::from(BASIS_POINTS_SCALE);
    div_round_half_up_i128(num, i128::from(denom)).unwrap_or(0)
}

/// Checks whether two half-open date ranges `[start, end)` overlap.
///
/// Check-in dates are inclusive and check-out dates are exclusive, so
/// back-to-back bookings (`1..3` and `3..5`) do **not** overlap.
#[must_use]
pub fn date_ranges_overlap(a_start: &str, a_end: &str, b_start: &str, b_end: &str) -> bool {
    a_start < b_end && a_end > b_start
}

/// Validates an ISO calendar date string (`YYYY-MM-DD`) without external dependencies.
///
/// # Errors
/// Returns [`DomainError::InvalidDate`] if the syntax or day/month bounds are invalid.
pub fn validate_iso_date(date: &str) -> Result<(), DomainError> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(DomainError::InvalidDate(date.to_owned()));
    }
    let year: i32 = date[0..4]
        .parse()
        .map_err(|_| DomainError::InvalidDate(date.to_owned()))?;
    let month: u32 = date[5..7]
        .parse()
        .map_err(|_| DomainError::InvalidDate(date.to_owned()))?;
    let day: u32 = date[8..10]
        .parse()
        .map_err(|_| DomainError::InvalidDate(date.to_owned()))?;
    if !(1900..=2999).contains(&year) || !(1..=12).contains(&month) {
        return Err(DomainError::InvalidDate(date.to_owned()));
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0);
    let max_day = match month {
        2 if is_leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day < 1 || day > max_day {
        return Err(DomainError::InvalidDate(date.to_owned()));
    }
    Ok(())
}

/// Validates a stay date range (`check_in` < `check_out`).
///
/// # Errors
/// Returns [`DomainError::InvalidDate`] or [`DomainError::InvalidDateRange`].
pub fn validate_stay_range(check_in: &str, check_out: &str) -> Result<(), DomainError> {
    validate_iso_date(check_in)?;
    validate_iso_date(check_out)?;
    if check_out <= check_in {
        return Err(DomainError::InvalidDateRange);
    }
    Ok(())
}

/// Returns the complete catalog of RBAC permission codes used by backend guards.
#[must_use]
pub const fn all_permissions() -> &'static [(&'static str, &'static str, &'static str)] {
    &[
        (
            "property:read",
            "property",
            "View properties and configurations",
        ),
        (
            "property:manage",
            "property",
            "Create/edit properties, taxes, and room structure",
        ),
        (
            "room:read",
            "room",
            "View rooms, types, and operational status",
        ),
        (
            "room:status_update",
            "room",
            "Update room operational status",
        ),
        ("guest:read", "guest", "View masked guest profiles"),
        ("guest:manage", "guest", "Create and edit guest profiles"),
        (
            "guest:read_sensitive",
            "guest",
            "Reveal unmasked IC/passport numbers",
        ),
        (
            "guest:doc_view",
            "guest",
            "View opt-in encrypted guest ID documents",
        ),
        (
            "guest:doc_manage",
            "guest",
            "Upload/delete opt-in encrypted guest ID documents",
        ),
        (
            "reservation:read",
            "reservation",
            "View reservations and room timeline",
        ),
        (
            "reservation:manage",
            "reservation",
            "Create, edit, reschedule, cancel reservations",
        ),
        (
            "frontdesk:operate",
            "frontdesk",
            "Perform check-in, check-out, room moves",
        ),
        (
            "billing:read",
            "billing",
            "View invoices, payments, and balances",
        ),
        (
            "billing:manage",
            "billing",
            "Create invoices and record manual payments",
        ),
        (
            "billing:void",
            "billing",
            "Void posted invoices or payments",
        ),
        ("refund:approve", "billing", "Record and approve refunds"),
        (
            "housekeeping:read",
            "housekeeping",
            "View housekeeping tasks",
        ),
        (
            "housekeeping:manage",
            "housekeeping",
            "Create, assign, and complete cleaning tasks",
        ),
        (
            "maintenance:read",
            "maintenance",
            "View maintenance requests",
        ),
        (
            "maintenance:manage",
            "maintenance",
            "Create and resolve maintenance requests",
        ),
        (
            "inventory:read",
            "inventory",
            "View inventory items and stock alerts",
        ),
        (
            "inventory:manage",
            "inventory",
            "Record stock movements and suppliers",
        ),
        (
            "finance:read",
            "finance",
            "View expenses and cashier shifts",
        ),
        (
            "finance:manage",
            "finance",
            "Record expenses and manage cashier shifts",
        ),
        ("eod:close", "finance", "Execute End-of-Day Closing"),
        (
            "report:view",
            "report",
            "View and export operational/financial reports",
        ),
        (
            "backup:run",
            "backup",
            "Create and verify encrypted .scbak backups",
        ),
        (
            "backup:restore",
            "backup",
            "Restore encrypted .scbak backups",
        ),
        (
            "system:view_logs",
            "system",
            "View text logs in Log Explorer",
        ),
        ("system:settings", "system", "Modify application settings"),
        (
            "user:manage",
            "user",
            "Create/deactivate users and assign roles",
        ),
    ]
}

/// Default built-in roles seeded on initial DB migration.
#[must_use]
pub const fn default_roles() -> &'static [(&'static str, &'static str)] {
    &[
        ("administrator", "Administrator"),
        ("manager", "Manager"),
        ("receptionist", "Receptionist"),
        ("accountant", "Accountant"),
        ("housekeeping", "Housekeeping"),
        ("maintenance", "Maintenance"),
    ]
}

/// Returns default permission codes granted to each built-in role.
#[must_use]
pub fn default_permissions_for_role(role_code: &str) -> Vec<&'static str> {
    match role_code {
        "administrator" => all_permissions().iter().map(|(c, _, _)| *c).collect(),
        "manager" => vec![
            "property:read",
            "property:manage",
            "room:read",
            "room:status_update",
            "guest:read",
            "guest:manage",
            "guest:read_sensitive",
            "guest:doc_view",
            "reservation:read",
            "reservation:manage",
            "frontdesk:operate",
            "billing:read",
            "billing:manage",
            "billing:void",
            "refund:approve",
            "housekeeping:read",
            "housekeeping:manage",
            "maintenance:read",
            "maintenance:manage",
            "inventory:read",
            "inventory:manage",
            "finance:read",
            "finance:manage",
            "eod:close",
            "report:view",
            "backup:run",
        ],
        "receptionist" => vec![
            "property:read",
            "room:read",
            "room:status_update",
            "guest:read",
            "guest:manage",
            "reservation:read",
            "reservation:manage",
            "frontdesk:operate",
            "billing:read",
            "billing:manage",
            "housekeeping:read",
            "maintenance:read",
            "finance:read",
        ],
        "accountant" => vec![
            "property:read",
            "room:read",
            "guest:read",
            "reservation:read",
            "billing:read",
            "billing:manage",
            "billing:void",
            "refund:approve",
            "inventory:read",
            "finance:read",
            "finance:manage",
            "eod:close",
            "report:view",
        ],
        "housekeeping" => vec![
            "property:read",
            "room:read",
            "room:status_update",
            "housekeeping:read",
            "housekeeping:manage",
            "maintenance:read",
        ],
        "maintenance" => vec![
            "property:read",
            "room:read",
            "room:status_update",
            "maintenance:read",
            "maintenance:manage",
            "inventory:read",
        ],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_addition_rejects_mismatched_exponent() {
        let myr = MoneyMinor::new(1000, 2);
        let jpy = MoneyMinor::new(1000, 0);
        assert_eq!(myr.checked_add(jpy), None);
        assert_eq!(
            myr.checked_add(MoneyMinor::new(250, 2)),
            Some(MoneyMinor::new(1250, 2))
        );
    }

    #[test]
    fn tax_and_fx_use_half_up_integer_math() {
        // 6% of RM 100.00 (10000 sen) = 600 sen
        assert_eq!(calc_percent_bp(10_000, 600).unwrap(), 600);
        // 6% of RM 1.25 (125 sen) = 7.5 sen -> Round Half Up = 8 sen
        assert_eq!(calc_percent_bp(125, 600).unwrap(), 8);
        // USD 10.00 (1000 cents) @ 4.45000000 MYR/USD = RM 44.50 (4450 sen)
        assert_eq!(
            convert_currency_minor(1000, 2, 2, 445_000_000).unwrap(),
            4450
        );
        // JPY 1000 (exp 0) @ 0.03000000 MYR/JPY = RM 30.00 (3000 sen, exp 2)
        assert_eq!(convert_currency_minor(1000, 0, 2, 3_000_000).unwrap(), 3000);
    }

    #[test]
    fn back_to_back_stays_do_not_overlap() {
        assert!(!date_ranges_overlap(
            "2026-12-01",
            "2026-12-03",
            "2026-12-03",
            "2026-12-05"
        ));
        assert!(date_ranges_overlap(
            "2026-12-01",
            "2026-12-04",
            "2026-12-03",
            "2026-12-05"
        ));
        assert!(date_ranges_overlap(
            "2026-12-02",
            "2026-12-03",
            "2026-12-01",
            "2026-12-05"
        ));
    }

    #[test]
    fn validates_iso_dates_and_leap_years() {
        assert!(validate_iso_date("2024-02-29").is_ok());
        assert!(validate_iso_date("2026-02-29").is_err());
        assert!(validate_stay_range("2026-12-10", "2026-12-10").is_err());
        assert!(validate_stay_range("2026-12-10", "2026-12-12").is_ok());
    }

    #[test]
    fn occupancy_handles_oos_exclusion() {
        // 8 occupied of 10 total, 2 OOS -> 100.00% excl OOS, 80.00% incl OOS
        assert_eq!(calc_occupancy_bp(8, 10, 2, true), 10_000);
        assert_eq!(calc_occupancy_bp(8, 10, 2, false), 8_000);
    }

    #[test]
    fn payment_status_derives_correctly() {
        assert_eq!(PaymentStatus::derive(1000, 0, 0), PaymentStatus::Unpaid);
        assert_eq!(
            PaymentStatus::derive(1000, 400, 0),
            PaymentStatus::PartialPayment
        );
        assert_eq!(
            PaymentStatus::derive(1000, 1000, 0),
            PaymentStatus::FullyPaid
        );
        assert_eq!(
            PaymentStatus::derive(1000, 1000, 1000),
            PaymentStatus::Refunded
        );
    }
}
