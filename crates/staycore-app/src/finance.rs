//! Financial, housekeeping, maintenance, inventory, EOD closing, reporting,
//! global search, and encrypted `.scbak` backup/restore (Option B) services.

use crate::dto::{
    AuditEventDto, BackupHistoryDto, EodClosingDto, ExpenseDto, HousekeepingTaskDto,
    InventoryItemDto, InvoiceDto, InvoiceItemDto, MaintenanceRequestDto, PaymentDto,
    PrintPreviewDto, RefundDto, ReportDataDto, ReportKpiDto, SavedDocumentDto, SearchResultDto,
};
use crate::{AppError, StayCoreApp, APP_VERSION};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use staycore_backup::{
    create_encrypted_backup, decrypt_and_extract_to_staging, prune_automatic_backups, BackupResult,
};
use staycore_db::{
    ensure_business_date_open, new_id, next_document_number, now_utc_rfc3339, record_audit,
    TARGET_SCHEMA_VERSION,
};
use staycore_domain::{calc_percent_bp, convert_currency_minor, validate_iso_date, PaymentStatus};
use staycore_logging::LogCategory;
use staycore_report::{
    format_minor_units, render_invoice_html, render_printable_html, render_receipt_html,
    render_report_html, write_csv_report, write_xlsx_report, InvoicePrintData, InvoicePrintItem,
    InvoicePrintPayment, PaperSize, PropertyLetterhead, ReceiptPrintData, ReportKpi,
};
use staycore_security::reject_possible_card_pan;
use std::fs;
use std::path::Path;

impl StayCoreApp {
    /// Creates an invoice from a reservation's frozen rate snapshots (plus optional extra charge/discount)
    /// and applies active property `tax_rules` using integer minor units only.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or EOD lock failure.
    pub fn create_invoice_from_reservation(
        &self,
        token: &str,
        reservation_id: &str,
        extra_charge_minor: i64,
        extra_description: Option<&str>,
        discount_minor: i64,
    ) -> Result<InvoiceDto, AppError> {
        if extra_charge_minor < 0 || discount_minor < 0 {
            return Err(AppError::Validation(
                "Charge and discount must be non-negative".to_owned(),
            ));
        }
        let (prop_id, guest_id, currency): (String, String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, primary_guest_id, currency_code FROM reservations WHERE id = ?1;",
                params![reservation_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "billing:manage", Some(&prop_id))?;
        let issue_date = Self::today_local();
        let year = &issue_date[0..4];
        let inv_id = new_id();
        let now = now_utc_rfc3339();

        self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, &prop_id, &issue_date)?;
            let inv_prefix: String = tx.query_row(
                "SELECT invoice_prefix FROM properties WHERE id = ?1;",
                params![prop_id],
                |r| r.get(0),
            )?;
            let room_subtotal: i64 = tx.query_row(
                "SELECT COALESCE(SUM(s.nightly_rate_minor - s.discount_minor), 0)
                 FROM reservation_rate_snapshots s
                 JOIN reservation_rooms rr ON rr.id = s.reservation_room_id
                 WHERE rr.reservation_id = ?1;",
                params![reservation_id],
                |r| r.get(0),
            )?;
            let nights: i64 = tx.query_row(
                "SELECT COUNT(*)
                 FROM reservation_rate_snapshots s
                 JOIN reservation_rooms rr ON rr.id = s.reservation_room_id
                 WHERE rr.reservation_id = ?1;",
                params![reservation_id],
                |r| r.get(0),
            )?;
            let subtotal = room_subtotal
                .checked_add(extra_charge_minor)
                .ok_or_else(|| staycore_db::DbError::Conflict("Amount overflow".to_owned()))?;
            let taxable = subtotal.saturating_sub(discount_minor);

            // Apply active property tax rules (integer basis points, Round Half Up)
            let mut tax_stmt = tx.prepare(
                "SELECT id, name, calc_type, rate_value FROM tax_rules
                 WHERE property_id = ?1 AND is_active = 1 AND effective_from <= ?2
                   AND (effective_to IS NULL OR effective_to >= ?2)
                 ORDER BY apply_order;",
            )?;
            let rules = tax_stmt
                .query_map(params![prop_id, issue_date], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(tax_stmt);

            let mut tax_lines = Vec::new();
            let mut tax_total = 0i64;
            for (rule_id, rule_name, calc_type, rate_value) in rules {
                let amt = match calc_type.as_str() {
                    "percent_bp" => calc_percent_bp(taxable, rate_value).unwrap_or(0),
                    "fixed_per_night_minor" => rate_value.saturating_mul(nights.max(1)),
                    "fixed_per_stay_minor" => rate_value,
                    _ => 0,
                };
                if amt > 0 {
                    tax_total = tax_total.saturating_add(amt);
                    tax_lines.push((rule_id, rule_name, amt));
                }
            }
            let total_minor = taxable.saturating_add(tax_total);
            let invoice_no = next_document_number(tx, &prop_id, "invoice", &inv_prefix, year)?;
            tx.execute(
                "INSERT INTO invoices (id, property_id, reservation_id, guest_id, invoice_no, issue_date, currency_code, subtotal_minor, discount_minor, tax_minor, total_minor, status, payment_status, created_by, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 'issued', 'unpaid', ?12, ?13, ?13);",
                params![inv_id, prop_id, reservation_id, guest_id, invoice_no, issue_date, currency, subtotal, discount_minor, tax_total, total_minor, actor.user_id, now],
            )?;
            tx.execute(
                "INSERT INTO invoice_items (id, invoice_id, item_type, description, quantity, unit_amount_minor, line_total_minor, created_at)
                 VALUES (?1, ?2, 'room_charge', 'Room Stay (rate snapshot)', 1, ?3, ?3, ?4);",
                params![new_id(), inv_id, room_subtotal, now],
            )?;
            if extra_charge_minor > 0 {
                let desc = extra_description.unwrap_or("Additional Charges");
                tx.execute(
                    "INSERT INTO invoice_items (id, invoice_id, item_type, description, quantity, unit_amount_minor, line_total_minor, created_at)
                     VALUES (?1, ?2, 'extra_charge', ?3, 1, ?4, ?4, ?5);",
                    params![new_id(), inv_id, desc, extra_charge_minor, now],
                )?;
            }
            if discount_minor > 0 {
                tx.execute(
                    "INSERT INTO invoice_items (id, invoice_id, item_type, description, quantity, unit_amount_minor, line_total_minor, created_at)
                     VALUES (?1, ?2, 'discount', 'Discount', 1, ?3, ?3, ?4);",
                    params![new_id(), inv_id, -discount_minor, now],
                )?;
            }
            for (rule_id, rule_name, amt) in tax_lines {
                tx.execute(
                    "INSERT INTO invoice_items (id, invoice_id, item_type, description, quantity, unit_amount_minor, line_total_minor, tax_rule_id, created_at)
                     VALUES (?1, ?2, 'tax', ?3, 1, ?4, ?4, ?5, ?6);",
                    params![new_id(), inv_id, rule_name, amt, rule_id, now],
                )?;
            }
            let cur_sym = if currency == "MYR" { "RM" } else { currency.as_str() };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "invoice.create",
                "invoice",
                Some(&inv_id),
                &format!("Issued invoice {invoice_no} ({cur_sym} {})", format_minor_units(total_minor, 2)),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Payment,
            &format!("Invoice created invoice_id={inv_id} property_id={prop_id}"),
        );
        self.list_invoices(token, Some(&prop_id))?
            .into_iter()
            .find(|i| i.id == inv_id)
            .ok_or_else(|| AppError::NotFound("Created invoice".to_owned()))
    }

    /// Lists invoices with real-time derived net paid and outstanding balance.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_invoices(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<InvoiceDto>, AppError> {
        let sess = self.require_permission(token, "billing:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT i.id, i.property_id, i.reservation_id, g.full_name, i.invoice_no,
                        i.issue_date, i.currency_code, i.subtotal_minor, i.discount_minor,
                        i.tax_minor, i.total_minor,
                        COALESCE((SELECT SUM(p.base_amount_minor) FROM payments p WHERE p.invoice_id = i.id AND p.status = 'posted'), 0),
                        COALESCE((SELECT SUM(rf.base_amount_minor) FROM refunds rf WHERE rf.invoice_id = i.id AND rf.status = 'posted'), 0),
                        i.status, i.payment_status
                 FROM invoices i
                 JOIN guests g ON g.id = i.guest_id
                 WHERE (?1 IS NULL OR i.property_id = ?1)
                 ORDER BY i.issue_date DESC, i.invoice_no DESC;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    let total: i64 = r.get(10)?;
                    let paid: i64 = r.get(11)?;
                    let refunded: i64 = r.get(12)?;
                    let outstanding = (total - (paid - refunded)).max(0);
                    Ok(InvoiceDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        reservation_id: r.get(2)?,
                        guest_name: r.get(3)?,
                        invoice_no: r.get(4)?,
                        issue_date: r.get(5)?,
                        currency_code: r.get(6)?,
                        subtotal_minor: r.get(7)?,
                        discount_minor: r.get(8)?,
                        tax_minor: r.get(9)?,
                        total_minor: total,
                        gross_paid_minor: paid,
                        refunded_minor: refunded,
                        outstanding_minor: outstanding,
                        status: r.get(13)?,
                        payment_status: r.get(14)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|i| sess.all_properties_access || sess.property_ids.contains(&i.property_id))
            .collect())
    }

    /// Records a manual payment (supports foreign currency with exact `fx_rate_scaled = 10^8`).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, card PAN pattern, EOD lock, or validation failure.
    #[allow(clippy::too_many_arguments)]
    pub fn record_payment(
        &self,
        token: &str,
        invoice_id: &str,
        payment_method: &str,
        original_currency_code: &str,
        original_amount_minor: i64,
        fx_rate_scaled: i64,
        is_deposit: bool,
        reference_no: Option<&str>,
    ) -> Result<PaymentDto, AppError> {
        if original_amount_minor <= 0 {
            return Err(AppError::Validation(
                "Payment amount must be greater than zero".to_owned(),
            ));
        }
        if let Some(ref_no) = reference_no {
            reject_possible_card_pan(ref_no)?;
        }
        let (prop_id, res_id, base_currency, inv_total, inv_status): (
            String,
            Option<String>,
            String,
            i64,
            String,
        ) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, reservation_id, currency_code, total_minor, status FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "billing:manage", Some(&prop_id))?;
        if inv_status == "voided" {
            return Err(AppError::Conflict(
                "Cannot record payment on a voided invoice".to_owned(),
            ));
        }
        let orig_cur = original_currency_code.trim().to_ascii_uppercase();
        let effective_fx = if orig_cur == base_currency {
            staycore_domain::FX_RATE_SCALE
        } else {
            fx_rate_scaled
        };
        let (orig_exp, base_exp): (u8, u8) = self.db.with_conn(|c| {
            let oe: i64 = c.query_row(
                "SELECT minor_unit_exponent FROM currencies WHERE code = ?1;",
                params![orig_cur],
                |r| r.get(0),
            )?;
            let be: i64 = c.query_row(
                "SELECT minor_unit_exponent FROM currencies WHERE code = ?1;",
                params![base_currency],
                |r| r.get(0),
            )?;
            Ok((u8::try_from(oe).unwrap_or(2), u8::try_from(be).unwrap_or(2)))
        })?;
        let base_amount_minor =
            convert_currency_minor(original_amount_minor, orig_exp, base_exp, effective_fx)?;

        let pay_id = new_id();
        let pay_date = Self::today_local();
        let year = &pay_date[0..4];
        let now = now_utc_rfc3339();
        let receipt_no = self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, &prop_id, &pay_date)?;
            let rcp_prefix: String = tx.query_row(
                "SELECT receipt_prefix FROM properties WHERE id = ?1;",
                params![prop_id],
                |r| r.get(0),
            )?;
            let rcp = next_document_number(tx, &prop_id, "receipt", &rcp_prefix, year)?;
            tx.execute(
                "INSERT INTO payments (id, property_id, invoice_id, reservation_id, receipt_no, payment_date, paid_at, payment_method, is_deposit, reference_no, original_currency_code, original_amount_minor, fx_rate_scaled, base_currency_code, base_amount_minor, status, recorded_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 'posted', ?16, ?7);",
                params![
                    pay_id,
                    prop_id,
                    invoice_id,
                    res_id,
                    rcp,
                    pay_date,
                    now,
                    payment_method,
                    i64::from(is_deposit),
                    reference_no.map(str::trim).filter(|s| !s.is_empty()),
                    orig_cur,
                    original_amount_minor,
                    effective_fx,
                    base_currency,
                    base_amount_minor,
                    actor.user_id
                ],
            )?;
            recompute_invoice_payment_status(tx, invoice_id, inv_total, &now)?;
            let base_sym = if base_currency == "MYR" { "RM" } else { base_currency.as_str() };
            let audit_msg = if orig_cur == base_currency {
                format!("Recorded payment {rcp} ({base_sym} {})", format_minor_units(base_amount_minor, 2))
            } else {
                format!(
                    "Recorded payment {rcp} ({orig_cur} {} → {base_sym} {})",
                    format_minor_units(original_amount_minor, 2),
                    format_minor_units(base_amount_minor, 2)
                )
            };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "payment.record",
                "payment",
                Some(&pay_id),
                &audit_msg,
                None,
            )?;
            Ok(rcp)
        })?;
        self.logger.info(
            LogCategory::Payment,
            &format!("Payment recorded payment_id={pay_id} invoice_id={invoice_id}"),
        );
        Ok(PaymentDto {
            id: pay_id,
            property_id: prop_id,
            invoice_id: Some(invoice_id.to_owned()),
            receipt_no,
            payment_date: pay_date,
            payment_method: payment_method.to_owned(),
            is_deposit,
            reference_no: reference_no.map(ToOwned::to_owned),
            original_currency_code: orig_cur,
            original_amount_minor,
            fx_rate_scaled: effective_fx,
            base_currency_code: base_currency,
            base_amount_minor,
            status: "posted".to_owned(),
        })
    }

    /// Lists recorded payments.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_payments(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<PaymentDto>, AppError> {
        let sess = self.require_permission(token, "billing:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, property_id, invoice_id, receipt_no, payment_date, payment_method,
                        is_deposit, reference_no, original_currency_code, original_amount_minor,
                        fx_rate_scaled, base_currency_code, base_amount_minor, status
                 FROM payments WHERE (?1 IS NULL OR property_id = ?1)
                 ORDER BY paid_at DESC LIMIT 200;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(PaymentDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        invoice_id: r.get(2)?,
                        receipt_no: r.get(3)?,
                        payment_date: r.get(4)?,
                        payment_method: r.get(5)?,
                        is_deposit: r.get::<_, i64>(6)? == 1,
                        reference_no: r.get(7)?,
                        original_currency_code: r.get(8)?,
                        original_amount_minor: r.get(9)?,
                        fx_rate_scaled: r.get(10)?,
                        base_currency_code: r.get(11)?,
                        base_amount_minor: r.get(12)?,
                        status: r.get(13)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|p| sess.all_properties_access || sess.property_ids.contains(&p.property_id))
            .collect())
    }

    /// Records a refund against a posted payment (never hard-deletes).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, EOD lock, or overpayment failure.
    pub fn record_refund(
        &self,
        token: &str,
        payment_id: &str,
        base_amount_minor: i64,
        reason: &str,
    ) -> Result<String, AppError> {
        self.record_refund_with_method(token, payment_id, base_amount_minor, None, reason)
    }

    /// Records a refund against a posted payment allowing an explicit refund method
    /// (e.g. refunding a Bank Transfer payment in Cash).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, EOD lock, or overpayment failure.
    pub fn record_refund_with_method(
        &self,
        token: &str,
        payment_id: &str,
        base_amount_minor: i64,
        refund_method_override: Option<&str>,
        reason: &str,
    ) -> Result<String, AppError> {
        if base_amount_minor <= 0 || reason.trim().is_empty() {
            return Err(AppError::Validation(
                "Refund amount and reason are required".to_owned(),
            ));
        }
        let (prop_id, inv_id, base_cur, paid_amt, orig_method): (String, Option<String>, String, i64, String) =
            self.db.with_conn(|c| {
                c.query_row(
                    "SELECT property_id, invoice_id, base_currency_code, base_amount_minor, payment_method FROM payments WHERE id = ?1 AND status = 'posted';",
                    params![payment_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .map_err(Into::into)
            })?;
        let method = match refund_method_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(m) if matches!(m, "cash" | "card" | "bank_transfer" | "e_wallet" | "other") => {
                m.to_owned()
            }
            _ => orig_method,
        };
        let actor = self.require_permission(token, "refund:approve", Some(&prop_id))?;
        let refund_date = Self::today_local();
        let year = &refund_date[0..4];
        let refund_id = new_id();
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, &prop_id, &refund_date)?;
            let already_refunded: i64 = tx.query_row(
                "SELECT COALESCE(SUM(base_amount_minor), 0) FROM refunds WHERE payment_id = ?1 AND status = 'posted';",
                params![payment_id],
                |r| r.get(0),
            )?;
            if already_refunded + base_amount_minor > paid_amt {
                return Err(staycore_db::DbError::Conflict(
                    "Refund exceeds remaining refundable payment amount".to_owned(),
                ));
            }
            let rno = next_document_number(tx, &prop_id, "refund", "RFD", year)?;
            tx.execute(
                "INSERT INTO refunds (id, property_id, payment_id, invoice_id, refund_no, refund_date, refund_method, base_currency_code, base_amount_minor, original_currency_code, original_amount_minor, fx_rate_scaled, reason, status, approved_by, recorded_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?8, ?9, ?10, ?11, 'posted', ?12, ?12, ?13);",
                params![refund_id, prop_id, payment_id, inv_id, rno, refund_date, method, base_cur, base_amount_minor, staycore_domain::FX_RATE_SCALE, reason.trim(), actor.user_id, now],
            )?;
            if let Some(iid) = inv_id.as_deref() {
                let total: i64 = tx.query_row("SELECT total_minor FROM invoices WHERE id = ?1;", params![iid], |r| r.get(0))?;
                recompute_invoice_payment_status(tx, iid, total, &now)?;
            }
            let rfd_sym = if base_cur == "MYR" { "RM" } else { base_cur.as_str() };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "refund.record",
                "refund",
                Some(&refund_id),
                &format!("Issued refund {rno} ({rfd_sym} {})", format_minor_units(base_amount_minor, 2)),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Payment,
            &format!("Refund recorded refund_id={refund_id} payment_id={payment_id}"),
        );
        Ok(refund_id)
    }

    /// Voids an issued invoice (auditable status change; blocked if business date closed by EOD).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or EOD lock failure.
    pub fn void_invoice(
        &self,
        token: &str,
        invoice_id: &str,
        reason: &str,
    ) -> Result<(), AppError> {
        if reason.trim().is_empty() {
            return Err(AppError::Validation("Void reason is required".to_owned()));
        }
        let (prop_id, issue_date): (String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, issue_date FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "billing:void", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, &prop_id, &issue_date)?;
            tx.execute(
                "UPDATE invoices SET status = 'voided', void_reason = ?1, voided_at = ?2, voided_by = ?3, updated_at = ?2 WHERE id = ?4;",
                params![reason.trim(), now, actor.user_id, invoice_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "invoice.void",
                "invoice",
                Some(invoice_id),
                "Invoice voided",
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Lists housekeeping tasks.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_housekeeping_tasks(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<HousekeepingTaskDto>, AppError> {
        let sess = self.require_permission(token, "housekeeping:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT t.id, t.property_id, t.room_id, r.room_number, t.task_date, t.task_type, t.status, t.notes
                 FROM housekeeping_tasks t JOIN rooms r ON r.id = t.room_id
                 WHERE (?1 IS NULL OR t.property_id = ?1)
                 ORDER BY t.task_date DESC, r.room_number;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(HousekeepingTaskDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        room_id: r.get(2)?,
                        room_number: r.get(3)?,
                        task_date: r.get(4)?,
                        task_type: r.get(5)?,
                        status: r.get(6)?,
                        notes: r.get(7)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|t| sess.all_properties_access || sess.property_ids.contains(&t.property_id))
            .collect())
    }

    /// Advances a housekeeping task status; marking `ready` sets room to `available` (`clean`).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or DB failure.
    pub fn update_housekeeping_status(
        &self,
        token: &str,
        task_id: &str,
        new_status: &str,
    ) -> Result<(), AppError> {
        let (prop_id, room_id): (String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, room_id FROM housekeeping_tasks WHERE id = ?1;",
                params![task_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "housekeeping:manage", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE housekeeping_tasks SET status = ?1, completed_at = CASE WHEN ?1 = 'ready' THEN ?2 ELSE completed_at END, inspected_by = CASE WHEN ?1 = 'ready' THEN ?3 ELSE inspected_by END, updated_at = ?2 WHERE id = ?4;",
                params![new_status, now, actor.user_id, task_id],
            )?;
            let room_state = match new_status {
                "in_progress" => Some(("cleaning", "cleaning_in_progress")),
                "inspection" => Some(("cleaning", "inspection")),
                "ready" => Some(("available", "ready")),
                _ => None,
            };
            if let Some((op, hk)) = room_state {
                tx.execute(
                    "UPDATE rooms SET operational_status = ?1, housekeeping_state = ?2, updated_at = ?3 WHERE id = ?4;",
                    params![op, hk, now, room_id],
                )?;
            }
            Ok(())
        })?;
        Ok(())
    }

    /// Creates a maintenance request.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or DB failure.
    pub fn create_maintenance_request(
        &self,
        token: &str,
        property_id: &str,
        room_id: Option<&str>,
        title: &str,
        priority: &str,
        mark_room_oos: bool,
    ) -> Result<String, AppError> {
        let actor = self.require_permission(token, "maintenance:manage", Some(property_id))?;
        let id = new_id();
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            let cur: String = tx.query_row(
                "SELECT currency_code FROM properties WHERE id = ?1;",
                params![property_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO maintenance_requests (id, property_id, room_id, title, priority, status, currency_code, created_by, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'open', ?6, ?7, ?8, ?8);",
                params![id, property_id, room_id, title.trim(), priority, cur, actor.user_id, now],
            )?;
            if let Some(rid) = room_id {
                let st = if mark_room_oos { "out_of_service" } else { "maintenance" };
                tx.execute(
                    "UPDATE rooms SET operational_status = ?1, updated_at = ?2 WHERE id = ?3;",
                    params![st, now, rid],
                )?;
            }
            Ok(())
        })?;
        Ok(id)
    }

    /// Lists maintenance requests.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_maintenance_requests(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<MaintenanceRequestDto>, AppError> {
        let sess = self.require_permission(token, "maintenance:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT m.id, m.property_id, m.room_id, r.room_number, m.title, m.priority, m.status, m.actual_cost_minor, m.currency_code
                 FROM maintenance_requests m LEFT JOIN rooms r ON r.id = m.room_id
                 WHERE (?1 IS NULL OR m.property_id = ?1)
                 ORDER BY m.created_at DESC;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(MaintenanceRequestDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        room_id: r.get(2)?,
                        room_number: r.get(3)?,
                        title: r.get(4)?,
                        priority: r.get(5)?,
                        status: r.get(6)?,
                        actual_cost_minor: r.get(7)?,
                        currency_code: r.get(8)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|m| sess.all_properties_access || sess.property_ids.contains(&m.property_id))
            .collect())
    }

    /// Lists inventory items.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_inventory(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<InventoryItemDto>, AppError> {
        let sess = self.require_permission(token, "inventory:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, property_id, name, category, unit, current_qty, min_stock_alert, unit_cost_minor, currency_code
                 FROM inventory_items WHERE is_active = 1 AND (?1 IS NULL OR property_id = ?1) ORDER BY name;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(InventoryItemDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        name: r.get(2)?,
                        category: r.get(3)?,
                        unit: r.get(4)?,
                        current_qty: r.get(5)?,
                        min_stock_alert: r.get(6)?,
                        unit_cost_minor: r.get(7)?,
                        currency_code: r.get(8)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|i| sess.all_properties_access || sess.property_ids.contains(&i.property_id))
            .collect())
    }

    /// Records an expense.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or EOD lock failure.
    pub fn record_expense(
        &self,
        token: &str,
        property_id: &str,
        category_name: &str,
        description: &str,
        payment_method: &str,
        amount_minor: i64,
        expense_date: &str,
    ) -> Result<ExpenseDto, AppError> {
        let actor = self.require_permission(token, "finance:manage", Some(property_id))?;
        validate_iso_date(expense_date)?;
        if amount_minor <= 0 || description.trim().is_empty() {
            return Err(AppError::Validation(
                "Expense description and positive amount required".to_owned(),
            ));
        }
        let id = new_id();
        let now = now_utc_rfc3339();
        let year = &expense_date[0..4];
        let (expense_no, cur) = self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, property_id, expense_date)?;
            let cur: String = tx.query_row(
                "SELECT currency_code FROM properties WHERE id = ?1;",
                params![property_id],
                |r| r.get(0),
            )?;
            let cat_id: String = tx
                .query_row(
                    "SELECT id FROM expense_categories WHERE LOWER(name) = LOWER(?1) LIMIT 1;",
                    params![category_name.trim()],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or_else(|| String::new());
            let actual_cat_id = if cat_id.is_empty() {
                tx.query_row("SELECT id FROM expense_categories LIMIT 1;", [], |r| r.get(0))?
            } else {
                cat_id
            };
            let eno = next_document_number(tx, property_id, "expense", "EXP", year)?;
            tx.execute(
                "INSERT INTO expenses (id, property_id, category_id, expense_no, expense_date, description, payment_method, currency_code, amount_minor, status, recorded_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'posted', ?10, ?11);",
                params![id, property_id, actual_cat_id, eno, expense_date, description.trim(), payment_method, cur, amount_minor, actor.user_id, now],
            )?;
            let exp_sym = if cur == "MYR" { "RM" } else { cur.as_str() };
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "expense.record",
                "expense",
                Some(&id),
                &format!("Recorded expense {eno} ({exp_sym} {})", format_minor_units(amount_minor, 2)),
                None,
            )?;
            Ok((eno, cur))
        })?;
        Ok(ExpenseDto {
            id,
            property_id: property_id.to_owned(),
            category_name: category_name.to_owned(),
            expense_no,
            expense_date: expense_date.to_owned(),
            description: description.trim().to_owned(),
            payment_method: payment_method.to_owned(),
            currency_code: cur,
            amount_minor,
            status: "posted".to_owned(),
        })
    }

    /// Lists recorded expenses.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_expenses(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<ExpenseDto>, AppError> {
        let sess = self.require_permission(token, "finance:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT e.id, e.property_id, ec.name, e.expense_no, e.expense_date,
                        e.description, e.payment_method, e.currency_code, e.amount_minor, e.status
                 FROM expenses e JOIN expense_categories ec ON ec.id = e.category_id
                 WHERE (?1 IS NULL OR e.property_id = ?1)
                 ORDER BY e.expense_date DESC LIMIT 200;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(ExpenseDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        category_name: r.get(2)?,
                        expense_no: r.get(3)?,
                        expense_date: r.get(4)?,
                        description: r.get(5)?,
                        payment_method: r.get(6)?,
                        currency_code: r.get(7)?,
                        amount_minor: r.get(8)?,
                        status: r.get(9)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|e| sess.all_properties_access || sess.property_ids.contains(&e.property_id))
            .collect())
    }

    /// Executes End-of-Day Closing (EOD), locking `business_date` against silent retroactive edits.
    ///
    /// # Errors
    /// Returns [`AppError`] if already closed or unauthorized.
    pub fn run_eod_closing(
        &self,
        token: &str,
        property_id: &str,
        business_date: &str,
        actual_cash_minor: i64,
    ) -> Result<EodClosingDto, AppError> {
        let actor = self.require_permission(token, "eod:close", Some(property_id))?;
        validate_iso_date(business_date)?;
        let id = new_id();
        let now = now_utc_rfc3339();
        let (currency_code, summary_json) = self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, property_id, business_date)?;
            let cur: String = tx.query_row(
                "SELECT currency_code FROM properties WHERE id = ?1;",
                params![property_id],
                |r| r.get(0),
            )?;
            let payments_cash: i64 = tx.query_row(
                "SELECT COALESCE(SUM(base_amount_minor), 0) FROM payments WHERE property_id = ?1 AND payment_date = ?2 AND payment_method = 'cash' AND status = 'posted';",
                params![property_id, business_date],
                |r| r.get(0),
            )?;
            let refunds_cash: i64 = tx.query_row(
                "SELECT COALESCE(SUM(base_amount_minor), 0) FROM refunds WHERE property_id = ?1 AND refund_date = ?2 AND refund_method = 'cash' AND status = 'posted';",
                params![property_id, business_date],
                |r| r.get(0),
            )?;
            let expenses_cash: i64 = tx.query_row(
                "SELECT COALESCE(SUM(amount_minor), 0) FROM expenses WHERE property_id = ?1 AND expense_date = ?2 AND payment_method = 'cash' AND status = 'posted';",
                params![property_id, business_date],
                |r| r.get(0),
            )?;
            let billed_today: i64 = tx.query_row(
                "SELECT COALESCE(SUM(total_minor), 0) FROM invoices WHERE property_id = ?1 AND issue_date = ?2 AND status = 'issued';",
                params![property_id, business_date],
                |r| r.get(0),
            )?;
            let expected_cash = payments_cash - refunds_cash - expenses_cash;
            let variance = actual_cash_minor - expected_cash;
            let summary = serde_json::json!({
                "billed_minor": billed_today,
                "cash_received_minor": payments_cash,
                "cash_refunded_minor": refunds_cash,
                "cash_expenses_minor": expenses_cash,
                "expected_cash_minor": expected_cash,
                "actual_cash_minor": actual_cash_minor,
                "variance_minor": variance,
                "note": "Operational cash closing snapshot (not full double-entry accounting)."
            })
            .to_string();
            tx.execute(
                "INSERT INTO eod_closings (id, property_id, business_date, closed_by, closed_at, currency_code, summary_json, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'closed');",
                params![id, property_id, business_date, actor.user_id, now, cur, summary],
            )?;
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "eod.close",
                "eod_closing",
                Some(&id),
                &format!("Closed business date {business_date}"),
                Some(&summary),
            )?;
            Ok((cur, summary))
        })?;
        self.logger.info(
            LogCategory::Payment,
            &format!("EOD closing completed property_id={property_id} date={business_date}"),
        );
        Ok(EodClosingDto {
            id,
            property_id: property_id.to_owned(),
            business_date: business_date.to_owned(),
            closed_at: now,
            currency_code,
            summary_json,
        })
    }

    /// Global permission-scoped search across guests, rooms, reservations, and invoices.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn global_search(
        &self,
        token: &str,
        query: &str,
    ) -> Result<Vec<SearchResultDto>, AppError> {
        let sess = self.require_authenticated(token)?;
        let q = query.trim();
        if q.len() < 2 {
            return Ok(Vec::new());
        }
        let pattern = format!("%{}%", q.to_ascii_lowercase());
        let mut results = Vec::new();
        self.db.with_conn(|c| {
            if sess.permissions.contains("guest:read") {
                let mut stmt = c.prepare(
                    "SELECT id, full_name, guest_code FROM guests WHERE LOWER(full_name) LIKE ?1 OR LOWER(guest_code) LIKE ?1 LIMIT 10;",
                )?;
                for row in stmt.query_map(params![pattern], |r| {
                    Ok(SearchResultDto {
                        entity_type: "guest".to_owned(),
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        subtitle: r.get(2)?,
                    })
                })? {
                    results.push(row?);
                }
            }
            if sess.permissions.contains("reservation:read") {
                let mut stmt = c.prepare(
                    "SELECT id, reservation_no, status FROM reservations WHERE LOWER(reservation_no) LIKE ?1 LIMIT 10;",
                )?;
                for row in stmt.query_map(params![pattern], |r| {
                    Ok(SearchResultDto {
                        entity_type: "reservation".to_owned(),
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        subtitle: r.get(2)?,
                    })
                })? {
                    results.push(row?);
                }
            }
            if sess.permissions.contains("billing:read") {
                let mut stmt = c.prepare(
                    "SELECT id, invoice_no, payment_status FROM invoices WHERE LOWER(invoice_no) LIKE ?1 LIMIT 10;",
                )?;
                for row in stmt.query_map(params![pattern], |r| {
                    Ok(SearchResultDto {
                        entity_type: "invoice".to_owned(),
                        entity_id: r.get(0)?,
                        title: r.get(1)?,
                        subtitle: r.get(2)?,
                    })
                })? {
                    results.push(row?);
                }
            }
            Ok(())
        })?;
        Ok(results)
    }

    /// Lists line items for a given invoice.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_invoice_items(
        &self,
        token: &str,
        invoice_id: &str,
    ) -> Result<Vec<InvoiceItemDto>, AppError> {
        let prop_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        self.require_permission(token, "billing:read", Some(&prop_id))?;
        Ok(self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, invoice_id, item_type, description, quantity, unit_amount_minor, line_total_minor
                 FROM invoice_items WHERE invoice_id = ?1 ORDER BY created_at, id;",
            )?;
            let rows = stmt
                .query_map(params![invoice_id], |r| {
                    Ok(InvoiceItemDto {
                        id: r.get(0)?,
                        invoice_id: r.get(1)?,
                        item_type: r.get(2)?,
                        description: r.get(3)?,
                        quantity: r.get(4)?,
                        unit_amount_minor: r.get(5)?,
                        line_total_minor: r.get(6)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?)
    }

    /// Adds an extra charge item to an open invoice and recomputes totals inside a transaction.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, voided invoice, EOD lock, or validation failure.
    pub fn add_invoice_charge(
        &self,
        token: &str,
        invoice_id: &str,
        description: &str,
        quantity: i64,
        unit_amount_minor: i64,
    ) -> Result<(), AppError> {
        if description.trim().is_empty() || quantity <= 0 || unit_amount_minor <= 0 {
            return Err(AppError::Validation(
                "Charge description, quantity, and positive amount are required".to_owned(),
            ));
        }
        let (prop_id, issue_date, status): (String, String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, issue_date, status FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "billing:manage", Some(&prop_id))?;
        if status == "voided" {
            return Err(AppError::Conflict(
                "Cannot modify a voided invoice".to_owned(),
            ));
        }
        let line_total = unit_amount_minor
            .checked_mul(quantity)
            .ok_or_else(|| AppError::Validation("Amount overflow".to_owned()))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, &prop_id, &issue_date)?;
            tx.execute(
                "INSERT INTO invoice_items (id, invoice_id, item_type, description, quantity, unit_amount_minor, line_total_minor, created_at)
                 VALUES (?1, ?2, 'extra_charge', ?3, ?4, ?5, ?6, ?7);",
                params![new_id(), invoice_id, description.trim(), quantity, unit_amount_minor, line_total, now],
            )?;
            recompute_invoice_totals(tx, invoice_id, &now)?;
            let inv_cur: String = tx.query_row(
                "SELECT currency_code FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| r.get(0),
            )?;
            let inv_sym = if inv_cur == "MYR" { "RM" } else { inv_cur.as_str() };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "invoice.add_charge",
                "invoice",
                Some(invoice_id),
                &format!(
                    "Added extra charge '{}' ({inv_sym} {})",
                    description.trim(),
                    format_minor_units(line_total, 2)
                ),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Removes an editable charge/discount/adjustment line item from an open invoice
    /// and atomically recomputes invoice totals and payment status.
    ///
    /// Core room stay charges and automatic tax lines cannot be removed directly.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, voided invoice, EOD lock, or protected line item.
    pub fn remove_invoice_item(
        &self,
        token: &str,
        invoice_id: &str,
        item_id: &str,
    ) -> Result<(), AppError> {
        let (prop_id, issue_date, status): (String, String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, issue_date, status FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "billing:manage", Some(&prop_id))?;
        if status == "voided" {
            return Err(AppError::Conflict(
                "Cannot modify a voided invoice".to_owned(),
            ));
        }
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, &prop_id, &issue_date)?;
            let (item_type, description, line_total): (String, String, i64) = tx.query_row(
                "SELECT item_type, description, line_total_minor FROM invoice_items WHERE id = ?1 AND invoice_id = ?2;",
                params![item_id, invoice_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            if !matches!(item_type.as_str(), "extra_charge" | "discount" | "adjustment") {
                return Err(staycore_db::DbError::Conflict(
                    "Room stay charges and tax lines cannot be removed here.".to_owned(),
                ));
            }
            tx.execute(
                "DELETE FROM invoice_items WHERE id = ?1 AND invoice_id = ?2;",
                params![item_id, invoice_id],
            )?;
            recompute_invoice_totals(tx, invoice_id, &now)?;
            let inv_cur: String = tx.query_row(
                "SELECT currency_code FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| r.get(0),
            )?;
            let inv_sym = if inv_cur == "MYR" { "RM" } else { inv_cur.as_str() };
            let item_label = match item_type.as_str() {
                "extra_charge" => "extra charge",
                "discount" => "discount",
                "adjustment" => "adjustment",
                _ => "item",
            };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "invoice.remove_item",
                "invoice",
                Some(invoice_id),
                &format!(
                    "Removed {item_label} '{description}' ({inv_sym} {})",
                    format_minor_units(line_total.abs(), 2)
                ),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Applies an auditable discount line to an open invoice and recomputes totals.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, EOD lock, or validation failure.
    pub fn apply_invoice_discount(
        &self,
        token: &str,
        invoice_id: &str,
        description: &str,
        discount_minor: i64,
    ) -> Result<(), AppError> {
        if discount_minor <= 0 {
            return Err(AppError::Validation(
                "Discount must be greater than zero".to_owned(),
            ));
        }
        let (prop_id, issue_date, status): (String, String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, issue_date, status FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "billing:manage", Some(&prop_id))?;
        if status == "voided" {
            return Err(AppError::Conflict(
                "Cannot modify a voided invoice".to_owned(),
            ));
        }
        let label = if description.trim().is_empty() {
            "Discount"
        } else {
            description.trim()
        };
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            ensure_business_date_open(tx, &prop_id, &issue_date)?;
            tx.execute(
                "INSERT INTO invoice_items (id, invoice_id, item_type, description, quantity, unit_amount_minor, line_total_minor, created_at)
                 VALUES (?1, ?2, 'discount', ?3, 1, ?4, ?4, ?5);",
                params![new_id(), invoice_id, label, -discount_minor, now],
            )?;
            recompute_invoice_totals(tx, invoice_id, &now)?;
            let inv_cur: String = tx.query_row(
                "SELECT currency_code FROM invoices WHERE id = ?1;",
                params![invoice_id],
                |r| r.get(0),
            )?;
            let inv_sym = if inv_cur == "MYR" { "RM" } else { inv_cur.as_str() };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "invoice.discount",
                "invoice",
                Some(invoice_id),
                &format!(
                    "Applied discount ({inv_sym} {})",
                    format_minor_units(discount_minor, 2)
                ),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Lists refunds scoped by RBAC & optional property filter.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_refunds(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<RefundDto>, AppError> {
        let sess = self.require_permission(token, "billing:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, property_id, payment_id, invoice_id, refund_no, refund_date, refund_method,
                        base_currency_code, base_amount_minor, reason, status
                 FROM refunds WHERE (?1 IS NULL OR property_id = ?1)
                 ORDER BY created_at DESC LIMIT 200;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(RefundDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        payment_id: r.get(2)?,
                        invoice_id: r.get(3)?,
                        refund_no: r.get(4)?,
                        refund_date: r.get(5)?,
                        refund_method: r.get(6)?,
                        base_currency_code: r.get(7)?,
                        base_amount_minor: r.get(8)?,
                        reason: r.get(9)?,
                        status: r.get(10)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|r| sess.all_properties_access || sess.property_ids.contains(&r.property_id))
            .collect())
    }

    /// Lists recent audit events for Dashboard Recent Activities.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_recent_audit_events(
        &self,
        token: &str,
        property_id: Option<&str>,
        limit: i64,
    ) -> Result<Vec<AuditEventDto>, AppError> {
        self.require_authenticated(token)?;
        let cap = limit.clamp(1, 50);
        Ok(self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, action, entity_type, summary, created_at
                 FROM audit_events
                 WHERE (?1 IS NULL OR property_id = ?1 OR property_id IS NULL)
                 ORDER BY created_at DESC LIMIT ?2;",
            )?;
            let list = stmt
                .query_map(params![property_id, cap], |r| {
                    Ok(AuditEventDto {
                        id: r.get(0)?,
                        action: r.get(1)?,
                        entity_type: r.get(2)?,
                        summary: r.get(3)?,
                        created_at: r.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?)
    }

    /// Generates a real-data, XSS-safe printable Hotel Invoice (`A4`/`A5`/`Letter`)
    /// or compact Thermal Receipt (`Thermal80mm`/`Thermal58mm`).
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn generate_invoice_preview(
        &self,
        token: &str,
        invoice_id: &str,
        paper: PaperSize,
    ) -> Result<PrintPreviewDto, AppError> {
        let inv = self
            .list_invoices(token, None)?
            .into_iter()
            .find(|i| i.id == invoice_id)
            .ok_or_else(|| AppError::NotFound("Invoice".to_owned()))?;
        let items = self.list_invoice_items(token, invoice_id)?;
        let (prop_row, guest_code, guest_phone, exp_u8, res_info, pay_rows) =
            self.db.with_conn(|c| {
                let pr: (
                    String,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                ) = c.query_row(
                    "SELECT name, address, city, state, postal_code, country_code,
                            phone, fax, email_optional, website,
                            business_reg_no, tax_reg_no, logo_path,
                            default_check_in_time, default_check_out_time, invoice_terms
                     FROM properties WHERE id = ?1;",
                    params![inv.property_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                            r.get(9)?,
                            r.get(10)?,
                            r.get(11)?,
                            r.get(12)?,
                            r.get(13)?,
                            r.get(14)?,
                            r.get(15)?,
                        ))
                    },
                )?;
                let (gc, gp): (String, Option<String>) = c.query_row(
                    "SELECT g.guest_code, g.phone
                     FROM invoices i JOIN guests g ON g.id = i.guest_id
                     WHERE i.id = ?1;",
                    params![inv.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let exp: i64 = c
                    .query_row(
                        "SELECT minor_unit_exponent FROM currencies WHERE code = ?1;",
                        params![inv.currency_code],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or(2);
                let res_tuple: Option<(String, String, String, String, String, i64)> =
                    if let Some(ref rid) = inv.reservation_id {
                        c.query_row(
                            "SELECT r.reservation_no, rm.room_number, rt.name,
                                    rr.check_in_date, rr.check_out_date,
                                    (SELECT COUNT(*) FROM reservation_rate_snapshots s WHERE s.reservation_room_id = rr.id)
                             FROM reservations r
                             JOIN reservation_rooms rr ON rr.reservation_id = r.id
                             JOIN rooms rm ON rm.id = rr.room_id
                             JOIN room_types rt ON rt.id = rr.room_type_id
                             WHERE r.id = ?1
                             LIMIT 1;",
                            params![rid],
                            |r| {
                                Ok((
                                    r.get(0)?,
                                    r.get(1)?,
                                    r.get(2)?,
                                    r.get(3)?,
                                    r.get(4)?,
                                    r.get(5)?,
                                ))
                            },
                        )
                        .optional()?
                    } else {
                        None
                    };
                let mut pstmt = c.prepare(
                    "SELECT receipt_no, payment_date, payment_method, reference_no, base_amount_minor
                     FROM payments
                     WHERE invoice_id = ?1 AND status = 'posted'
                     ORDER BY paid_at ASC;",
                )?;
                let payments = pstmt
                    .query_map(params![inv.id], |r| {
                        Ok(InvoicePrintPayment {
                            receipt_no: r.get(0)?,
                            payment_date: r.get(1)?,
                            payment_method: r.get(2)?,
                            reference_no: r.get(3)?,
                            base_amount_minor: r.get(4)?,
                        })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok((
                    pr,
                    gc,
                    gp,
                    u8::try_from(exp).unwrap_or(2),
                    res_tuple,
                    payments,
                ))
            })?;

        let (
            prop_name,
            p_addr,
            p_city,
            p_state,
            p_postal,
            p_country,
            prop_phone,
            prop_fax,
            prop_email,
            prop_website,
            prop_reg_no,
            prop_tax_no,
            prop_logo_path,
            prop_ci_time,
            prop_co_time,
            prop_terms,
        ) = prop_row;

        let full_addr = {
            let mut parts: Vec<String> = Vec::new();
            if let Some(a) = p_addr.filter(|s| !s.trim().is_empty()) {
                parts.push(a.trim().to_owned());
            }
            let mut locality = Vec::new();
            if let Some(pc) = p_postal.filter(|s| !s.trim().is_empty()) {
                locality.push(pc.trim().to_owned());
            }
            if let Some(ct) = p_city.filter(|s| !s.trim().is_empty()) {
                locality.push(ct.trim().to_owned());
            }
            if !locality.is_empty() {
                parts.push(locality.join(" "));
            }
            if let Some(st) = p_state.filter(|s| !s.trim().is_empty()) {
                parts.push(st.trim().to_owned());
            }
            if let Some(co) = p_country.filter(|s| !s.trim().is_empty()) {
                parts.push(co.trim().to_owned());
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(", "))
            }
        };
        let prop_logo_data_url = self.load_property_logo_data_url(prop_logo_path.as_deref());

        let (res_no, room_label, ci_date, co_date, nights) = match res_info {
            Some((rno, rm_no, rt_name, ci, co, n_cnt)) => {
                let fallback_n = chrono::NaiveDate::parse_from_str(&ci, "%Y-%m-%d")
                    .ok()
                    .zip(chrono::NaiveDate::parse_from_str(&co, "%Y-%m-%d").ok())
                    .map_or(0, |(a, b)| (b - a).num_days().max(0));
                (
                    Some(rno),
                    Some(format!("{rm_no} ({rt_name})")),
                    Some(ci),
                    Some(co),
                    if n_cnt > 0 { n_cnt } else { fallback_n },
                )
            }
            None => (None, None, None, None, 0),
        };

        let print_items: Vec<InvoicePrintItem> = items
            .into_iter()
            .map(|it| InvoicePrintItem {
                item_type: it.item_type,
                description: it.description,
                quantity: it.quantity,
                unit_amount_minor: it.unit_amount_minor,
                line_total_minor: it.line_total_minor,
            })
            .collect();

        let data = InvoicePrintData {
            invoice_no: inv.invoice_no.clone(),
            issue_date: inv.issue_date,
            doc_status: inv.status,
            payment_status: inv.payment_status,
            currency_code: inv.currency_code,
            minor_unit_exponent: exp_u8,
            property_name: prop_name,
            property_logo_data_url: prop_logo_data_url,
            property_address: full_addr,
            property_phone: prop_phone,
            property_fax: prop_fax,
            property_email: prop_email,
            property_website: prop_website,
            property_reg_no: prop_reg_no,
            property_tax_no: prop_tax_no,
            property_invoice_terms: prop_terms,
            default_check_in_time: prop_ci_time,
            default_check_out_time: prop_co_time,
            guest_name: inv.guest_name,
            guest_code,
            guest_phone,
            reservation_no: res_no,
            room_label,
            check_in_date: ci_date,
            check_out_date: co_date,
            nights,
            subtotal_minor: inv.subtotal_minor,
            discount_minor: inv.discount_minor,
            tax_minor: inv.tax_minor,
            total_minor: inv.total_minor,
            net_paid_minor: inv.gross_paid_minor - inv.refunded_minor,
            balance_minor: inv.outstanding_minor,
            items: print_items,
            payments: pay_rows,
            generated_at: now_utc_rfc3339(),
        };
        let html = render_invoice_html(paper, &data);
        Ok(PrintPreviewDto {
            title: inv.invoice_no,
            html,
        })
    }

    /// Saves a printable HTML invoice into `Documents/Invoices/` for printing or Save-as-PDF.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth, DB, or filesystem write failure.
    pub fn save_invoice_html(
        &self,
        token: &str,
        invoice_id: &str,
        paper: PaperSize,
    ) -> Result<String, AppError> {
        let preview = self.generate_invoice_preview(token, invoice_id, paper)?;
        let safe_no: String = preview
            .title
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let file_name = if safe_no.is_empty() {
            "INVOICE.html".to_owned()
        } else {
            format!("{safe_no}.html")
        };
        fs::create_dir_all(&self.paths.documents_invoices_dir)?;
        let dest = self.paths.documents_invoices_dir.join(file_name);
        fs::write(&dest, preview.html.as_bytes())?;
        Ok(dest.to_string_lossy().into_owned())
    }

    /// Exports an invoice as a real `.pdf` file (defaulting to crisp A4 portrait layout)
    /// using the locally installed Microsoft Edge or Google Chrome headless engine — 100% offline.
    ///
    /// # Errors
    /// Returns [`AppError`] if no local Chromium browser is available or PDF generation fails.
    pub fn save_invoice_pdf(
        &self,
        token: &str,
        invoice_id: &str,
        paper: PaperSize,
    ) -> Result<String, AppError> {
        let preview = self.generate_invoice_preview(token, invoice_id, paper)?;
        let safe_no: String = preview
            .title
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let base_name = if safe_no.is_empty() {
            "INVOICE"
        } else {
            &safe_no
        };
        let suffix = match paper {
            PaperSize::A4 => "A4",
            PaperSize::A5 => "A5",
            PaperSize::Letter => "Letter",
            PaperSize::Thermal80mm => "80mm",
            PaperSize::Thermal58mm => "58mm",
        };
        fs::create_dir_all(&self.paths.documents_invoices_dir)?;
        let pdf_dest = self
            .paths
            .documents_invoices_dir
            .join(format!("{base_name}_{suffix}.pdf"));
        let tmp_id = new_id();
        let tmp_html = std::env::temp_dir().join(format!("staycore_inv_{tmp_id}.html"));
        let tmp_profile = std::env::temp_dir().join(format!("staycore_pdf_prof_{tmp_id}"));
        fs::write(&tmp_html, preview.html.as_bytes())?;
        let res = render_html_to_pdf_offline(&tmp_html, &pdf_dest, &tmp_profile);
        let _ = fs::remove_file(&tmp_html);
        let _ = fs::remove_dir_all(&tmp_profile);
        res?;
        Ok(pdf_dest.to_string_lossy().into_owned())
    }

    /// Generates an XSS-safe Daily Operational & Financial Print Preview (`PaperSize`).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or DB failure.
    pub fn generate_daily_report_preview(
        &self,
        token: &str,
        property_id: Option<&str>,
        paper: PaperSize,
    ) -> Result<PrintPreviewDto, AppError> {
        self.require_permission(token, "report:view", property_id)?;
        let dash = self.dashboard_summary(token, property_id)?;
        let rows = vec![
            vec![
                "Total Active Rooms".to_owned(),
                dash.total_rooms.to_string(),
            ],
            vec!["Occupied Rooms".to_owned(), dash.occupied_rooms.to_string()],
            vec![
                "Occupancy Rate (OOS excluded)".to_owned(),
                format!("{}%", format_minor_units(dash.occupancy_bp, 2)),
            ],
            vec![
                "Check-ins Scheduled Today".to_owned(),
                dash.check_ins_today.to_string(),
            ],
            vec![
                "Check-outs Scheduled Today".to_owned(),
                dash.check_outs_today.to_string(),
            ],
            vec![
                "Billed Revenue Today".to_owned(),
                format!(
                    "{} {}",
                    dash.currency_code,
                    format_minor_units(dash.revenue_today_minor, 2)
                ),
            ],
            vec![
                "Billed Revenue This Month".to_owned(),
                format!(
                    "{} {}",
                    dash.currency_code,
                    format_minor_units(dash.revenue_month_minor, 2)
                ),
            ],
            vec![
                "Net Payments Received (Month)".to_owned(),
                format!(
                    "{} {}",
                    dash.currency_code,
                    format_minor_units(dash.payments_received_month_minor, 2)
                ),
            ],
            vec![
                "Outstanding Balance (All Issued)".to_owned(),
                format!(
                    "{} {}",
                    dash.currency_code,
                    format_minor_units(dash.outstanding_balance_minor, 2)
                ),
            ],
            vec![
                "Recorded Expenses (Month)".to_owned(),
                format!(
                    "{} {}",
                    dash.currency_code,
                    format_minor_units(dash.expenses_month_minor, 2)
                ),
            ],
        ];
        let prop_label: String = match property_id {
            Some(pid) => self
                .db
                .with_conn(|c| {
                    c.query_row(
                        "SELECT name FROM properties WHERE id = ?1;",
                        params![pid],
                        |r| r.get::<_, String>(0),
                    )
                    .optional()
                    .map_err(Into::into)
                })?
                .unwrap_or_else(|| "Selected Property".to_owned()),
            None => "All Properties".to_owned(),
        };
        let html = render_printable_html(
            paper,
            "StayCore Daily Operational Report",
            &prop_label,
            &dash.business_date,
            &dash.currency_code,
            &now_utc_rfc3339(),
            "Occupancy excludes Out-of-Service rooms. Revenue vs Expenses is an operational summary, not full double-entry net profit.",
            &["Metric", "Value"],
            &rows,
            "Generated offline by StayCore Print & Report Center",
        );
        Ok(PrintPreviewDto {
            title: format!("Daily Report {}", dash.business_date),
            html,
        })
    }

    /// Exports the Daily Operational Report as formula-safe CSV or formatted Excel (`.xlsx`).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or export error.
    pub fn export_daily_report(
        &self,
        token: &str,
        property_id: Option<&str>,
        format: &str,
    ) -> Result<String, AppError> {
        self.require_permission(token, "report:view", property_id)?;
        let dash = self.dashboard_summary(token, property_id)?;
        let rows = vec![
            vec!["Total Rooms".to_owned(), dash.total_rooms.to_string()],
            vec!["Occupied".to_owned(), dash.occupied_rooms.to_string()],
            vec![
                "Occupancy % (excl OOS)".to_owned(),
                format_minor_units(dash.occupancy_bp, 2),
            ],
            vec![
                "Revenue Today".to_owned(),
                format_minor_units(dash.revenue_today_minor, 2),
            ],
            vec![
                "Payments Received Month".to_owned(),
                format_minor_units(dash.payments_received_month_minor, 2),
            ],
            vec![
                "Outstanding Balance".to_owned(),
                format_minor_units(dash.outstanding_balance_minor, 2),
            ],
            vec![
                "Expenses Month".to_owned(),
                format_minor_units(dash.expenses_month_minor, 2),
            ],
        ];
        let ts = Utc::now().format("%Y%m%d_%H%M%S");
        let dest = if format == "xlsx" {
            let p = self
                .paths
                .documents_reports_dir
                .join(format!("StayCore_DAILY_{ts}.xlsx"));
            write_xlsx_report(&p, "Daily Report", &["Metric", "Value"], &rows)?;
            p
        } else {
            let p = self
                .paths
                .documents_reports_dir
                .join(format!("StayCore_DAILY_{ts}.csv"));
            write_csv_report(&p, &["Metric", "Value"], &rows)?;
            p
        };
        Ok(dest.to_string_lossy().into_owned())
    }

    /// Loads property letterhead metadata (including inline base64 logo) for reports & receipts.
    fn load_property_letterhead(
        &self,
        property_id: Option<&str>,
    ) -> Result<(PropertyLetterhead, String), AppError> {
        let resolved_id: Option<String> = match property_id {
            Some(pid) => Some(pid.to_owned()),
            None => self.db.with_conn(|c| {
                let ids: Vec<String> = {
                    let mut stmt = c.prepare("SELECT id FROM properties ORDER BY name LIMIT 2;")?;
                    let v = stmt
                        .query_map([], |r| r.get::<_, String>(0))?
                        .collect::<Result<Vec<_>, _>>()?;
                    v
                };
                if ids.len() == 1 {
                    Ok(ids.into_iter().next())
                } else {
                    Ok(None)
                }
            })?,
        };
        let Some(pid) = resolved_id else {
            return Ok((
                PropertyLetterhead {
                    name: "All Properties".to_owned(),
                    terms: Some("Combined operational report across all properties.".to_owned()),
                    ..PropertyLetterhead::default()
                },
                "MYR".to_owned(),
            ));
        };
        let row = self.db.with_conn(|c| {
            c.query_row(
                "SELECT name, address, city, state, postal_code, country_code,
                        phone, fax, email_optional, website, business_reg_no,
                        tax_reg_no, logo_path, invoice_terms, currency_code
                 FROM properties WHERE id = ?1;",
                params![pid],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, Option<String>>(7)?,
                        r.get::<_, Option<String>>(8)?,
                        r.get::<_, Option<String>>(9)?,
                        r.get::<_, Option<String>>(10)?,
                        r.get::<_, Option<String>>(11)?,
                        r.get::<_, Option<String>>(12)?,
                        r.get::<_, Option<String>>(13)?,
                        r.get::<_, String>(14)?,
                    ))
                },
            )
            .optional()
            .map_err(Into::into)
        })?;
        let Some((
            name,
            p_addr,
            p_city,
            p_state,
            p_postal,
            p_country,
            phone,
            fax,
            email,
            website,
            reg_no,
            tax_no,
            logo_path,
            terms,
            cur,
        )) = row
        else {
            return Ok((
                PropertyLetterhead {
                    name: "Selected Property".to_owned(),
                    ..PropertyLetterhead::default()
                },
                "MYR".to_owned(),
            ));
        };
        let mut parts: Vec<String> = Vec::new();
        if let Some(a) = p_addr.filter(|s| !s.trim().is_empty()) {
            parts.push(a.trim().to_owned());
        }
        let mut loc = Vec::new();
        if let Some(pc) = p_postal.filter(|s| !s.trim().is_empty()) {
            loc.push(pc.trim().to_owned());
        }
        if let Some(ct) = p_city.filter(|s| !s.trim().is_empty()) {
            loc.push(ct.trim().to_owned());
        }
        if !loc.is_empty() {
            parts.push(loc.join(" "));
        }
        if let Some(st) = p_state.filter(|s| !s.trim().is_empty()) {
            parts.push(st.trim().to_owned());
        }
        if let Some(co) = p_country.filter(|s| !s.trim().is_empty()) {
            parts.push(co.trim().to_owned());
        }
        let address = if parts.is_empty() {
            None
        } else {
            Some(parts.join(", "))
        };
        let logo_data_url = self.load_property_logo_data_url(logo_path.as_deref());
        Ok((
            PropertyLetterhead {
                name,
                logo_data_url,
                address,
                phone,
                fax,
                email,
                website,
                reg_no,
                tax_no,
                terms,
            },
            cur,
        ))
    }

    /// Generates rich structured data + styled printable HTML for any of the 7 STAYCORE reports.
    ///
    /// Supported `report_type` values:
    /// - `daily_operations`
    /// - `revenue_invoices`
    /// - `payments_collection`
    /// - `reservations_list`
    /// - `expenses_summary`
    /// - `outstanding_balances`
    /// - `tax_summary`
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, invalid date, or DB failure.
    #[allow(clippy::too_many_lines)]
    pub fn generate_report_data(
        &self,
        token: &str,
        report_type: &str,
        property_id: Option<&str>,
        start_date: &str,
        end_date: &str,
        paper: PaperSize,
    ) -> Result<ReportDataDto, AppError> {
        let sess = self.require_permission(token, "report:view", property_id)?;
        let today = Self::today_local();
        let default_start = format!("{}-01", &today[0..7]);
        let start = if start_date.trim().is_empty() {
            default_start.as_str()
        } else {
            start_date.trim()
        };
        let end = if end_date.trim().is_empty() {
            today.as_str()
        } else {
            end_date.trim()
        };
        validate_iso_date(start)?;
        validate_iso_date(end)?;
        if start > end {
            return Err(AppError::Validation(
                "Start date must be on or before end date.".to_owned(),
            ));
        }

        let (letterhead, prop_currency) = self.load_property_letterhead(property_id)?;
        let prop_allowed = |pid: &str| {
            sess.all_properties_access || sess.property_ids.iter().any(|allowed| allowed == pid)
        };
        let fmt_cur = |amt: i64, cur: &str| {
            let sym = if cur == "MYR" { "RM" } else { cur };
            format!("{sym} {}", format_minor_units(amt, 2))
        };

        let (title, subtitle, cur_code, kpis, headers, rows, right_align, note, period_lbl) =
            match report_type {
                "revenue_invoices" => {
                    let list = self.list_invoices(token, property_id)?;
                    let filtered: Vec<_> = list
                        .into_iter()
                        .filter(|i| {
                            i.status != "voided"
                                && i.issue_date.as_str() >= start
                                && i.issue_date.as_str() <= end
                                && prop_allowed(&i.property_id)
                        })
                        .collect();
                    let total_billed: i64 = filtered.iter().map(|i| i.total_minor).sum();
                    let total_tax: i64 = filtered.iter().map(|i| i.tax_minor).sum();
                    let total_paid: i64 = filtered
                        .iter()
                        .map(|i| i.gross_paid_minor - i.refunded_minor)
                        .sum();
                    let total_bal: i64 = filtered.iter().map(|i| i.outstanding_minor).sum();
                    let cur = filtered
                        .first()
                        .map_or_else(|| prop_currency.clone(), |i| i.currency_code.clone());
                    let kpis = vec![
                        ReportKpiDto {
                            label: "Invoices Issued".to_owned(),
                            value: filtered.len().to_string(),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Total Billed".to_owned(),
                            value: fmt_cur(total_billed, &cur),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Net Collected".to_owned(),
                            value: fmt_cur(total_paid, &cur),
                            tone: "green".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Outstanding".to_owned(),
                            value: fmt_cur(total_bal, &cur),
                            tone: if total_bal > 0 { "red" } else { "green" }.to_owned(),
                        },
                        ReportKpiDto {
                            label: "Tax Included".to_owned(),
                            value: fmt_cur(total_tax, &cur),
                            tone: "purple".to_owned(),
                        },
                    ];
                    let headers = vec![
                        "Invoice No.",
                        "Date",
                        "Guest",
                        "Subtotal",
                        "Discount",
                        "Tax",
                        "Total",
                        "Paid",
                        "Balance",
                        "Status",
                    ]
                    .into_iter()
                    .map(String::from)
                    .collect();
                    let rows = filtered
                        .into_iter()
                        .map(|i| {
                            let status = match i.payment_status.as_str() {
                                "fully_paid" => "Paid",
                                "partial" | "partial_payment" => "Partial",
                                "refunded" => "Refunded",
                                _ => "Unpaid",
                            };
                            vec![
                                i.invoice_no,
                                i.issue_date,
                                i.guest_name,
                                format_minor_units(i.subtotal_minor, 2),
                                format_minor_units(i.discount_minor, 2),
                                format_minor_units(i.tax_minor, 2),
                                format_minor_units(i.total_minor, 2),
                                format_minor_units(i.gross_paid_minor - i.refunded_minor, 2),
                                format_minor_units(i.outstanding_minor, 2),
                                status.to_owned(),
                            ]
                        })
                        .collect();
                    (
                        "Revenue & Invoices Report".to_owned(),
                        "Issued invoices with tax, paid amounts, and balances".to_owned(),
                        cur,
                        kpis,
                        headers,
                        rows,
                        vec![3, 4, 5, 6, 7, 8],
                        "Voided invoices are excluded from revenue totals. Amounts are shown in each property's operating currency.".to_owned(),
                        format!("{start} to {end}"),
                    )
                }
                "payments_collection" => {
                    let rows_db = self.db.with_conn(|c| {
                        let mut stmt = c.prepare(
                            "SELECT p.property_id, p.receipt_no, p.payment_date,
                                    COALESCE(i.invoice_no, '-'),
                                    COALESCE(g.full_name, '-'),
                                    p.payment_method,
                                    COALESCE(p.reference_no, '-'),
                                    p.base_currency_code,
                                    p.base_amount_minor,
                                    p.is_deposit
                             FROM payments p
                             LEFT JOIN invoices i ON i.id = p.invoice_id
                             LEFT JOIN reservations r ON r.id = COALESCE(i.reservation_id, p.reservation_id)
                             LEFT JOIN guests g ON g.id = COALESCE(i.guest_id, r.primary_guest_id)
                             WHERE p.status = 'posted'
                               AND (?1 IS NULL OR p.property_id = ?1)
                               AND p.payment_date >= ?2 AND p.payment_date <= ?3
                             ORDER BY p.payment_date DESC, p.receipt_no DESC;",
                        )?;
                        let list = stmt
                            .query_map(params![property_id, start, end], |r| {
                                Ok((
                                    r.get::<_, String>(0)?,
                                    r.get::<_, String>(1)?,
                                    r.get::<_, String>(2)?,
                                    r.get::<_, String>(3)?,
                                    r.get::<_, String>(4)?,
                                    r.get::<_, String>(5)?,
                                    r.get::<_, String>(6)?,
                                    r.get::<_, String>(7)?,
                                    r.get::<_, i64>(8)?,
                                    r.get::<_, i64>(9)? == 1,
                                ))
                            })?
                            .collect::<Result<Vec<_>, _>>()?;
                        Ok(list)
                    })?;
                    let filtered: Vec<_> = rows_db
                        .into_iter()
                        .filter(|r| prop_allowed(&r.0))
                        .collect();
                    let cur = filtered
                        .first()
                        .map_or_else(|| prop_currency.clone(), |r| r.7.clone());
                    let mut total = 0i64;
                    let mut cash = 0i64;
                    let mut card = 0i64;
                    let mut bank = 0i64;
                    let mut ewallet = 0i64;
                    for r in &filtered {
                        total = total.saturating_add(r.8);
                        match r.5.as_str() {
                            "cash" => cash = cash.saturating_add(r.8),
                            "card" => card = card.saturating_add(r.8),
                            "bank_transfer" => bank = bank.saturating_add(r.8),
                            "e_wallet" => ewallet = ewallet.saturating_add(r.8),
                            _ => {}
                        }
                    }
                    let kpis = vec![
                        ReportKpiDto {
                            label: "Total Collected".to_owned(),
                            value: fmt_cur(total, &cur),
                            tone: "green".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Cash".to_owned(),
                            value: fmt_cur(cash, &cur),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Card".to_owned(),
                            value: fmt_cur(card, &cur),
                            tone: "purple".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Bank Transfer".to_owned(),
                            value: fmt_cur(bank, &cur),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "E-Wallet / QR".to_owned(),
                            value: fmt_cur(ewallet, &cur),
                            tone: "yellow".to_owned(),
                        },
                    ];
                    let headers = vec![
                        "Receipt No.",
                        "Date",
                        "Invoice",
                        "Guest",
                        "Method",
                        "Reference",
                        "Type",
                        "Amount",
                    ]
                    .into_iter()
                    .map(String::from)
                    .collect();
                    let rows = filtered
                        .into_iter()
                        .map(|r| {
                            let meth = match r.5.as_str() {
                                "cash" => "Cash",
                                "card" => "Card",
                                "bank_transfer" => "Bank Transfer",
                                "e_wallet" => "E-Wallet / QR",
                                _ => "Other",
                            };
                            vec![
                                r.1,
                                r.2,
                                r.3,
                                r.4,
                                meth.to_owned(),
                                r.6,
                                if r.9 { "Deposit" } else { "Payment" }.to_owned(),
                                format_minor_units(r.8, 2),
                            ]
                        })
                        .collect();
                    (
                        "Payments Collection Report".to_owned(),
                        "Posted guest payments and breakdown by payment method".to_owned(),
                        cur,
                        kpis,
                        headers,
                        rows,
                        vec![7],
                        "Only posted payments are included; voided payments are excluded.".to_owned(),
                        format!("{start} to {end}"),
                    )
                }
                "reservations_list" => {
                    let list = self.list_reservations(token, property_id)?;
                    let filtered: Vec<_> = list
                        .into_iter()
                        .filter(|r| {
                            r.check_in_date.as_str() <= end
                                && r.check_out_date.as_str() >= start
                                && prop_allowed(&r.property_id)
                        })
                        .collect();
                    let cur = filtered
                        .first()
                        .map_or_else(|| prop_currency.clone(), |r| r.currency_code.clone());
                    let active_count = filtered
                        .iter()
                        .filter(|r| r.status != "cancelled")
                        .count();
                    let checked_in = filtered
                        .iter()
                        .filter(|r| r.status == "checked_in")
                        .count();
                    let cancelled = filtered
                        .iter()
                        .filter(|r| r.status == "cancelled")
                        .count();
                    let mut total_nights = 0i64;
                    let mut total_val = 0i64;
                    let mut table_rows = Vec::new();
                    for r in filtered {
                        let nights = chrono::NaiveDate::parse_from_str(&r.check_in_date, "%Y-%m-%d")
                            .ok()
                            .zip(chrono::NaiveDate::parse_from_str(&r.check_out_date, "%Y-%m-%d").ok())
                            .map_or(0, |(a, b)| (b - a).num_days().max(0));
                        if r.status != "cancelled" {
                            total_nights += nights;
                            total_val = total_val.saturating_add(r.total_room_charge_minor);
                        }
                        let st = match r.status.as_str() {
                            "confirmed" => "Confirmed",
                            "checked_in" => "Checked-in",
                            "completed" => "Checked-out",
                            "pending" => "Pending",
                            "cancelled" => "Cancelled",
                            "no_show" => "No-show",
                            _ => "Confirmed",
                        };
                        table_rows.push(vec![
                            r.reservation_no,
                            r.guest_name,
                            format!("{} ({})", r.room_number, r.room_type_name),
                            r.check_in_date,
                            r.check_out_date,
                            nights.to_string(),
                            format_minor_units(r.total_room_charge_minor, 2),
                            st.to_owned(),
                        ]);
                    }
                    let kpis = vec![
                        ReportKpiDto {
                            label: "Active Bookings".to_owned(),
                            value: active_count.to_string(),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Total Nights".to_owned(),
                            value: total_nights.to_string(),
                            tone: "purple".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Checked-in".to_owned(),
                            value: checked_in.to_string(),
                            tone: "green".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Cancelled".to_owned(),
                            value: cancelled.to_string(),
                            tone: "red".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Booking Value".to_owned(),
                            value: fmt_cur(total_val, &cur),
                            tone: "blue".to_owned(),
                        },
                    ];
                    let headers = vec![
                        "Booking No.",
                        "Guest",
                        "Room",
                        "Check-in",
                        "Check-out",
                        "Nights",
                        "Room Charge",
                        "Status",
                    ]
                    .into_iter()
                    .map(String::from)
                    .collect();
                    (
                        "Reservations & Stays Report".to_owned(),
                        "All reservations overlapping the selected date range".to_owned(),
                        cur,
                        kpis,
                        headers,
                        table_rows,
                        vec![5, 6],
                        "Cancelled bookings are excluded from Total Nights and Booking Value.".to_owned(),
                        format!("{start} to {end}"),
                    )
                }
                "expenses_summary" => {
                    let list = self.list_expenses(token, property_id)?;
                    let filtered: Vec<_> = list
                        .into_iter()
                        .filter(|e| {
                            e.expense_date.as_str() >= start
                                && e.expense_date.as_str() <= end
                                && e.status != "voided"
                                && prop_allowed(&e.property_id)
                        })
                        .collect();
                    let cur = filtered
                        .first()
                        .map_or_else(|| prop_currency.clone(), |e| e.currency_code.clone());
                    let total_exp: i64 = filtered.iter().map(|e| e.amount_minor).sum();
                    let mut by_cat = std::collections::BTreeMap::<String, i64>::new();
                    for e in &filtered {
                        *by_cat.entry(e.category_name.clone()).or_insert(0) += e.amount_minor;
                    }
                    let top_cat = by_cat
                        .into_iter()
                        .max_by_key(|(_, amt)| *amt)
                        .map_or_else(|| "-".to_owned(), |(c, a)| format!("{c} ({})", fmt_cur(a, &cur)));
                    let kpis = vec![
                        ReportKpiDto {
                            label: "Entries".to_owned(),
                            value: filtered.len().to_string(),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Total Expenses".to_owned(),
                            value: fmt_cur(total_exp, &cur),
                            tone: "red".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Top Category".to_owned(),
                            value: top_cat,
                            tone: "yellow".to_owned(),
                        },
                    ];
                    let headers = vec!["Expense No.", "Date", "Category", "Description", "Method", "Amount"]
                        .into_iter()
                        .map(String::from)
                        .collect();
                    let rows = filtered
                        .into_iter()
                        .map(|e| {
                            let meth = match e.payment_method.as_str() {
                                "cash" => "Cash",
                                "card" => "Card",
                                "bank_transfer" => "Bank Transfer",
                                "e_wallet" => "E-Wallet / QR",
                                _ => "Other",
                            };
                            vec![
                                e.expense_no,
                                e.expense_date,
                                e.category_name,
                                e.description,
                                meth.to_owned(),
                                format_minor_units(e.amount_minor, 2),
                            ]
                        })
                        .collect();
                    (
                        "Expenses Summary Report".to_owned(),
                        "Recorded operating expenses by date and category".to_owned(),
                        cur,
                        kpis,
                        headers,
                        rows,
                        vec![5],
                        "Operational expenses only; voided entries are excluded.".to_owned(),
                        format!("{start} to {end}"),
                    )
                }
                "outstanding_balances" => {
                    let list = self.list_invoices(token, property_id)?;
                    let today_nd = chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d").ok();
                    let filtered: Vec<_> = list
                        .into_iter()
                        .filter(|i| {
                            i.status == "issued"
                                && i.outstanding_minor > 0
                                && prop_allowed(&i.property_id)
                        })
                        .collect();
                    let cur = filtered
                        .first()
                        .map_or_else(|| prop_currency.clone(), |i| i.currency_code.clone());
                    let total_due: i64 = filtered.iter().map(|i| i.outstanding_minor).sum();
                    let partial_cnt = filtered
                        .iter()
                        .filter(|i| i.payment_status == "partial" || i.payment_status == "partial_payment")
                        .count();
                    let unpaid_cnt = filtered.len().saturating_sub(partial_cnt);
                    let kpis = vec![
                        ReportKpiDto {
                            label: "Open Invoices".to_owned(),
                            value: filtered.len().to_string(),
                            tone: "red".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Total Balance Due".to_owned(),
                            value: fmt_cur(total_due, &cur),
                            tone: "red".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Unpaid".to_owned(),
                            value: unpaid_cnt.to_string(),
                            tone: "red".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Partial".to_owned(),
                            value: partial_cnt.to_string(),
                            tone: "yellow".to_owned(),
                        },
                    ];
                    let headers = vec![
                        "Invoice No.",
                        "Issue Date",
                        "Guest",
                        "Total",
                        "Paid",
                        "Balance Due",
                        "Days Open",
                        "Status",
                    ]
                    .into_iter()
                    .map(String::from)
                    .collect();
                    let rows = filtered
                        .into_iter()
                        .map(|i| {
                            let days = today_nd
                                .zip(chrono::NaiveDate::parse_from_str(&i.issue_date, "%Y-%m-%d").ok())
                                .map_or(0, |(t, d)| (t - d).num_days().max(0));
                            let st = if i.gross_paid_minor > i.refunded_minor {
                                "Partial"
                            } else {
                                "Unpaid"
                            };
                            vec![
                                i.invoice_no,
                                i.issue_date,
                                i.guest_name,
                                format_minor_units(i.total_minor, 2),
                                format_minor_units(i.gross_paid_minor - i.refunded_minor, 2),
                                format_minor_units(i.outstanding_minor, 2),
                                days.to_string(),
                                st.to_owned(),
                            ]
                        })
                        .collect();
                    (
                        "Outstanding Balances Report".to_owned(),
                        "All active issued invoices with unpaid or partial balances".to_owned(),
                        cur,
                        kpis,
                        headers,
                        rows,
                        vec![3, 4, 5, 6],
                        "Shows all currently open receivables regardless of date filter.".to_owned(),
                        format!("As of {today}"),
                    )
                }
                "tax_summary" => {
                    let tax_rows = self.db.with_conn(|c| {
                        let mut stmt = c.prepare(
                            "SELECT i.property_id, i.currency_code, ii.description, ii.item_type,
                                    COUNT(*), SUM(ii.line_total_minor)
                             FROM invoice_items ii
                             JOIN invoices i ON i.id = ii.invoice_id
                             WHERE i.status != 'voided'
                               AND ii.item_type IN ('tax', 'service_charge')
                               AND (?1 IS NULL OR i.property_id = ?1)
                               AND i.issue_date >= ?2 AND i.issue_date <= ?3
                             GROUP BY i.property_id, i.currency_code, ii.description, ii.item_type
                             ORDER BY ii.description ASC;",
                        )?;
                        let list = stmt
                            .query_map(params![property_id, start, end], |r| {
                                Ok((
                                    r.get::<_, String>(0)?,
                                    r.get::<_, String>(1)?,
                                    r.get::<_, String>(2)?,
                                    r.get::<_, String>(3)?,
                                    r.get::<_, i64>(4)?,
                                    r.get::<_, i64>(5)?,
                                ))
                            })?
                            .collect::<Result<Vec<_>, _>>()?;
                        Ok(list)
                    })?;
                    let filtered: Vec<_> = tax_rows
                        .into_iter()
                        .filter(|r| prop_allowed(&r.0))
                        .collect();
                    let cur = filtered
                        .first()
                        .map_or_else(|| prop_currency.clone(), |r| r.1.clone());
                    let total_tax: i64 = filtered.iter().map(|r| r.5).sum();
                    let total_lines: i64 = filtered.iter().map(|r| r.4).sum();
                    let kpis = vec![
                        ReportKpiDto {
                            label: "Tax Lines".to_owned(),
                            value: total_lines.to_string(),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Total Tax / Service".to_owned(),
                            value: fmt_cur(total_tax, &cur),
                            tone: "purple".to_owned(),
                        },
                    ];
                    let headers = vec!["Tax / Charge Name", "Type", "Currency", "Invoices", "Total Amount"]
                        .into_iter()
                        .map(String::from)
                        .collect();
                    let rows = filtered
                        .into_iter()
                        .map(|r| {
                            let kind = if r.3 == "service_charge" {
                                "Service Charge"
                            } else {
                                "Tax / SST"
                            };
                            vec![
                                r.2,
                                kind.to_owned(),
                                r.1,
                                r.4.to_string(),
                                format_minor_units(r.5, 2),
                            ]
                        })
                        .collect();
                    (
                        "Tax & SST Summary Report".to_owned(),
                        "Aggregated tax and service charge totals from issued invoices".to_owned(),
                        cur,
                        kpis,
                        headers,
                        rows,
                        vec![3, 4],
                        "Voided invoices are excluded. Consult a qualified tax advisor for official statutory filing.".to_owned(),
                        format!("{start} to {end}"),
                    )
                }
                _ => {
                    // Default: "daily_operations"
                    let dash = self.dashboard_summary(token, property_id)?;
                    let cur = dash.currency_code.clone();
                    let kpis = vec![
                        ReportKpiDto {
                            label: "Occupancy".to_owned(),
                            value: format!("{}%", format_minor_units(dash.occupancy_bp, 2)),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Revenue Today".to_owned(),
                            value: fmt_cur(dash.revenue_today_minor, &cur),
                            tone: "blue".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Collected (Month)".to_owned(),
                            value: fmt_cur(dash.payments_received_month_minor, &cur),
                            tone: "green".to_owned(),
                        },
                        ReportKpiDto {
                            label: "Balance Due".to_owned(),
                            value: fmt_cur(dash.outstanding_balance_minor, &cur),
                            tone: if dash.outstanding_balance_minor > 0 { "red" } else { "green" }.to_owned(),
                        },
                        ReportKpiDto {
                            label: "Expenses (Month)".to_owned(),
                            value: fmt_cur(dash.expenses_month_minor, &cur),
                            tone: "yellow".to_owned(),
                        },
                    ];
                    let headers = vec!["Metric".to_owned(), "Value".to_owned()];
                    let rows = vec![
                        vec!["Total Active Rooms".to_owned(), dash.total_rooms.to_string()],
                        vec!["Available Rooms".to_owned(), dash.available_rooms.to_string()],
                        vec!["Reserved Rooms".to_owned(), dash.reserved_rooms.to_string()],
                        vec!["Occupied Rooms".to_owned(), dash.occupied_rooms.to_string()],
                        vec!["Cleaning Rooms".to_owned(), dash.cleaning_rooms.to_string()],
                        vec!["Maintenance Rooms".to_owned(), dash.maintenance_rooms.to_string()],
                        vec!["Out of Service Rooms".to_owned(), dash.out_of_service_rooms.to_string()],
                        vec![
                            "Occupancy Rate (excl. Out of Service)".to_owned(),
                            format!("{}%", format_minor_units(dash.occupancy_bp, 2)),
                        ],
                        vec!["Check-ins Scheduled Today".to_owned(), dash.check_ins_today.to_string()],
                        vec!["Check-outs Scheduled Today".to_owned(), dash.check_outs_today.to_string()],
                        vec!["Upcoming Confirmed Reservations".to_owned(), dash.upcoming_reservations.to_string()],
                        vec!["Billed Revenue Today".to_owned(), fmt_cur(dash.revenue_today_minor, &cur)],
                        vec!["Billed Revenue This Month".to_owned(), fmt_cur(dash.revenue_month_minor, &cur)],
                        vec!["Net Payments Received (Month)".to_owned(), fmt_cur(dash.payments_received_month_minor, &cur)],
                        vec!["Outstanding Balance (All Issued)".to_owned(), fmt_cur(dash.outstanding_balance_minor, &cur)],
                        vec!["Recorded Expenses (Month)".to_owned(), fmt_cur(dash.expenses_month_minor, &cur)],
                    ];
                    (
                        "Daily Operational Report".to_owned(),
                        "Live room status, arrivals, departures, and monthly financial snapshot".to_owned(),
                        cur,
                        kpis,
                        headers,
                        rows,
                        vec![1],
                        "Occupancy excludes Out-of-Service rooms. Revenue vs Expenses is an operational summary, not full double-entry net profit.".to_owned(),
                        dash.business_date,
                    )
                }
            };

        let header_refs: Vec<&str> = headers.iter().map(String::as_str).collect();
        let report_kpis: Vec<ReportKpi> = kpis
            .iter()
            .map(|k| ReportKpi {
                label: k.label.clone(),
                value: k.value.clone(),
                tone: k.tone.clone(),
            })
            .collect();
        let html = render_report_html(
            paper,
            &title,
            &subtitle,
            &letterhead,
            &period_lbl,
            &cur_code,
            &now_utc_rfc3339(),
            &report_kpis,
            &header_refs,
            &rows,
            &right_align,
            &note,
        );
        Ok(ReportDataDto {
            report_type: report_type.to_owned(),
            title,
            subtitle,
            property_label: letterhead.name,
            start_date: start.to_owned(),
            end_date: end.to_owned(),
            currency_code: cur_code,
            kpis,
            headers,
            rows,
            right_align_cols: right_align,
            note,
            html,
        })
    }

    /// Exports any STAYCORE report to `csv`, `xlsx`, or real `pdf` inside `Documents/Reports/`.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or file/PDF export failure.
    #[allow(clippy::too_many_arguments)]
    pub fn export_report(
        &self,
        token: &str,
        report_type: &str,
        property_id: Option<&str>,
        start_date: &str,
        end_date: &str,
        format: &str,
        paper: PaperSize,
    ) -> Result<String, AppError> {
        let data =
            self.generate_report_data(token, report_type, property_id, start_date, end_date, paper)?;
        let header_refs: Vec<&str> = data.headers.iter().map(String::as_str).collect();
        let safe_type: String = report_type
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        let tag = if safe_type.is_empty() {
            "REPORT"
        } else {
            &safe_type
        }
        .to_ascii_uppercase();
        let ts = Utc::now().format("%Y%m%d_%H%M%S");
        fs::create_dir_all(&self.paths.documents_reports_dir)?;

        let dest = match format {
            "xlsx" => {
                let p = self
                    .paths
                    .documents_reports_dir
                    .join(format!("StayCore_{tag}_{ts}.xlsx"));
                let sheet_name: String = data.title.chars().take(28).collect();
                write_xlsx_report(&p, &sheet_name, &header_refs, &data.rows)?;
                p
            }
            "pdf" => {
                let suffix = match paper {
                    PaperSize::A4 => "A4",
                    PaperSize::A5 => "A5",
                    PaperSize::Letter => "Letter",
                    PaperSize::Thermal80mm => "80mm",
                    PaperSize::Thermal58mm => "58mm",
                };
                let pdf_dest = self
                    .paths
                    .documents_reports_dir
                    .join(format!("StayCore_{tag}_{ts}_{suffix}.pdf"));
                let tmp_id = new_id();
                let tmp_html = std::env::temp_dir().join(format!("staycore_rpt_{tmp_id}.html"));
                let tmp_profile = std::env::temp_dir().join(format!("staycore_rpt_prof_{tmp_id}"));
                fs::write(&tmp_html, data.html.as_bytes())?;
                let res = render_html_to_pdf_offline(&tmp_html, &pdf_dest, &tmp_profile);
                let _ = fs::remove_file(&tmp_html);
                let _ = fs::remove_dir_all(&tmp_profile);
                res?;
                pdf_dest
            }
            _ => {
                let p = self
                    .paths
                    .documents_reports_dir
                    .join(format!("StayCore_{tag}_{ts}.csv"));
                write_csv_report(&p, &header_refs, &data.rows)?;
                p
            }
        };
        Ok(dest.to_string_lossy().into_owned())
    }

    /// Generates a real-data Official Payment Receipt HTML preview (`A4`/`A5`/`Letter`/`Thermal`).
    ///
    /// # Errors
    /// Returns [`AppError`] on auth, permission, or DB failure.
    pub fn generate_receipt_preview(
        &self,
        token: &str,
        payment_id: &str,
        paper: PaperSize,
    ) -> Result<PrintPreviewDto, AppError> {
        let pay_row = self.db.with_conn(|c| {
            c.query_row(
                "SELECT p.property_id, p.invoice_id, p.receipt_no, p.payment_date, p.status,
                        p.is_deposit, p.payment_method, p.reference_no,
                        p.original_currency_code, p.original_amount_minor, p.fx_rate_scaled,
                        p.base_currency_code, p.base_amount_minor,
                        COALESCE(g.full_name, 'Guest'), g.guest_code, g.phone,
                        i.invoice_no, i.total_minor,
                        (SELECT COALESCE(SUM(p2.base_amount_minor), 0) FROM payments p2 WHERE p2.invoice_id = i.id AND p2.status = 'posted'),
                        (SELECT COALESCE(SUM(rf.base_amount_minor), 0) FROM refunds rf WHERE rf.invoice_id = i.id AND rf.status = 'posted'),
                        COALESCE(i.reservation_id, p.reservation_id)
                 FROM payments p
                 LEFT JOIN invoices i ON i.id = p.invoice_id
                 LEFT JOIN reservations r ON r.id = COALESCE(i.reservation_id, p.reservation_id)
                 LEFT JOIN guests g ON g.id = COALESCE(i.guest_id, r.primary_guest_id)
                 WHERE p.id = ?1;",
                params![payment_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)? == 1,
                        r.get::<_, String>(6)?,
                        r.get::<_, Option<String>>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, i64>(9)?,
                        r.get::<_, i64>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, i64>(12)?,
                        r.get::<_, String>(13)?,
                        r.get::<_, Option<String>>(14)?,
                        r.get::<_, Option<String>>(15)?,
                        r.get::<_, Option<String>>(16)?,
                        r.get::<_, Option<i64>>(17)?,
                        r.get::<_, Option<i64>>(18)?,
                        r.get::<_, Option<i64>>(19)?,
                        r.get::<_, Option<String>>(20)?,
                    ))
                },
            )
            .optional()
            .map_err(Into::into)
        })?.ok_or_else(|| AppError::NotFound("Payment receipt".to_owned()))?;

        let (
            prop_id,
            _inv_id,
            receipt_no,
            payment_date,
            status,
            is_deposit,
            payment_method,
            reference_no,
            orig_cur,
            orig_amt,
            fx_scaled,
            base_cur,
            base_amt,
            guest_name,
            guest_code,
            guest_phone,
            invoice_no,
            inv_total,
            inv_gross_paid,
            inv_refunded,
            res_id,
        ) = pay_row;
        self.require_permission(token, "billing:read", Some(&prop_id))?;

        let (orig_exp, base_exp, res_info) = self.db.with_conn(|c| {
            let oe: i64 = c
                .query_row(
                    "SELECT minor_unit_exponent FROM currencies WHERE code = ?1;",
                    params![orig_cur],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(2);
            let be: i64 = c
                .query_row(
                    "SELECT minor_unit_exponent FROM currencies WHERE code = ?1;",
                    params![base_cur],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(2);
            let ri: Option<(String, String, String)> = if let Some(ref rid) = res_id {
                c.query_row(
                    "SELECT r.reservation_no, rm.room_number, rt.name
                     FROM reservations r
                     JOIN reservation_rooms rr ON rr.reservation_id = r.id
                     JOIN rooms rm ON rm.id = rr.room_id
                     JOIN room_types rt ON rt.id = rr.room_type_id
                     WHERE r.id = ?1 LIMIT 1;",
                    params![rid],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?
            } else {
                None
            };
            Ok((
                u8::try_from(oe).unwrap_or(2),
                u8::try_from(be).unwrap_or(2),
                ri,
            ))
        })?;

        let (letterhead, _) = self.load_property_letterhead(Some(&prop_id))?;
        let inv_bal = inv_total.map(|tot| {
            tot.saturating_sub(inv_gross_paid.unwrap_or(0).saturating_sub(inv_refunded.unwrap_or(0)))
                .max(0)
        });
        let (res_no, room_lbl) = match res_info {
            Some((rn, rm, rt)) => (Some(rn), Some(format!("{rm} ({rt})"))),
            None => (None, None),
        };
        let data = ReceiptPrintData {
            receipt_no: receipt_no.clone(),
            payment_date,
            status,
            is_deposit,
            payment_method,
            reference_no,
            invoice_no,
            reservation_no: res_no,
            room_label: room_lbl,
            guest_name,
            guest_code,
            guest_phone,
            original_currency_code: orig_cur,
            original_amount_minor: orig_amt,
            original_exponent: orig_exp,
            fx_rate_scaled: fx_scaled,
            base_currency_code: base_cur,
            base_amount_minor: base_amt,
            base_exponent: base_exp,
            invoice_total_minor: inv_total,
            invoice_balance_minor: inv_bal,
            letterhead,
            generated_at: now_utc_rfc3339(),
        };
        let html = render_receipt_html(paper, &data);
        Ok(PrintPreviewDto {
            title: receipt_no,
            html,
        })
    }

    /// Exports an Official Payment Receipt as a real `.pdf` file inside `Documents/Receipts/`.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or PDF export failure.
    pub fn save_receipt_pdf(
        &self,
        token: &str,
        payment_id: &str,
        paper: PaperSize,
    ) -> Result<String, AppError> {
        let preview = self.generate_receipt_preview(token, payment_id, paper)?;
        let safe_no: String = preview
            .title
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let base_name = if safe_no.is_empty() {
            "RECEIPT"
        } else {
            &safe_no
        };
        let suffix = match paper {
            PaperSize::A4 => "A4",
            PaperSize::A5 => "A5",
            PaperSize::Letter => "Letter",
            PaperSize::Thermal80mm => "80mm",
            PaperSize::Thermal58mm => "58mm",
        };
        fs::create_dir_all(&self.paths.documents_receipts_dir)?;
        let pdf_dest = self
            .paths
            .documents_receipts_dir
            .join(format!("{base_name}_{suffix}.pdf"));
        let tmp_id = new_id();
        let tmp_html = std::env::temp_dir().join(format!("staycore_rcp_{tmp_id}.html"));
        let tmp_profile = std::env::temp_dir().join(format!("staycore_rcp_prof_{tmp_id}"));
        fs::write(&tmp_html, preview.html.as_bytes())?;
        let res = render_html_to_pdf_offline(&tmp_html, &pdf_dest, &tmp_profile);
        let _ = fs::remove_file(&tmp_html);
        let _ = fs::remove_dir_all(&tmp_profile);
        res?;
        Ok(pdf_dest.to_string_lossy().into_owned())
    }

    /// Lists real saved documents across `Documents/Invoices`, `Documents/Receipts`, and `Documents/Reports`.
    ///
    /// # Errors
    /// Returns [`AppError`] on authentication failure.
    pub fn list_saved_documents(&self, token: &str) -> Result<Vec<SavedDocumentDto>, AppError> {
        self.require_authenticated(token)?;
        let mut docs: Vec<(std::time::SystemTime, SavedDocumentDto)> = Vec::new();
        let folders = [
            ("invoices", &self.paths.documents_invoices_dir),
            ("receipts", &self.paths.documents_receipts_dir),
            ("reports", &self.paths.documents_reports_dir),
        ];
        for (cat, dir) in folders {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let doc_type = match ext.as_str() {
                    "pdf" => "PDF",
                    "xlsx" | "xls" => "Excel",
                    "csv" => "CSV",
                    "html" | "htm" => "HTML",
                    _ => continue,
                };
                let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                let dt: chrono::DateTime<chrono::Local> = mtime.into();
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("document")
                    .to_owned();
                docs.push((
                    mtime,
                    SavedDocumentDto {
                        file_name,
                        doc_type: doc_type.to_owned(),
                        category: cat.to_owned(),
                        file_path: path.to_string_lossy().into_owned(),
                        size_bytes: meta.len(),
                        modified_at: dt.format("%Y-%m-%d %H:%M").to_string(),
                    },
                ));
            }
        }
        docs.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(docs.into_iter().map(|(_, d)| d).collect())
    }

    /// Returns the local directory path for saved documents (`invoices`, `receipts`, `reports`, or root).
    #[must_use]
    pub fn documents_dir_path(&self, category: &str) -> String {
        let p = match category {
            "invoices" => &self.paths.documents_invoices_dir,
            "receipts" => &self.paths.documents_receipts_dir,
            "reports" => &self.paths.documents_reports_dir,
            _ => self
                .paths
                .documents_reports_dir
                .parent()
                .unwrap_or(&self.paths.root),
        };
        let _ = fs::create_dir_all(p);
        p.to_string_lossy().into_owned()
    }

    /// Creates & verifies an encrypted `.scbak` backup using transient password (**Option B**).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, weak password, snapshot, or crypto error.
    pub fn run_encrypted_backup(
        &self,
        token: &str,
        backup_type: &str,
        destination_override: Option<&str>,
        password: &str,
    ) -> Result<BackupResult, AppError> {
        let actor = self.require_permission(token, "backup:run", None)?;
        let (inst_id, prop_count): (String, u64) = self.db.with_conn(|c| {
            let id: String = c.query_row(
                "SELECT installation_id FROM schema_meta WHERE id = 1;",
                [],
                |r| r.get(0),
            )?;
            let cnt: i64 = c.query_row("SELECT COUNT(*) FROM properties;", [], |r| r.get(0))?;
            Ok((id, u64::try_from(cnt.max(0)).unwrap_or(0)))
        })?;
        let snap_path = self
            .paths
            .database_dir
            .join(format!("staging_backup_{}.db", new_id()));
        self.db.snapshot_to(&snap_path)?;

        let dest_dir = match destination_override.filter(|s| !s.trim().is_empty()) {
            Some(d) => Path::new(d.trim()).to_path_buf(),
            None if backup_type == "automatic" => self.paths.backups_auto_dir.clone(),
            None => staycore_config::AppPaths::default_manual_backup_dir(),
        };
        let _ = fs::create_dir_all(&dest_dir);
        let res = create_encrypted_backup(
            &snap_path,
            &[],
            &dest_dir,
            if backup_type == "automatic" {
                "automatic"
            } else {
                "manual"
            },
            APP_VERSION,
            TARGET_SCHEMA_VERSION,
            &inst_id,
            prop_count,
            password,
        );
        let _ = fs::remove_file(&snap_path);
        let bak = match res {
            Ok(b) => b,
            Err(e) => {
                self.logger.error(
                    LogCategory::Backup,
                    &format!("Encrypted backup failed reason={e}"),
                );
                return Err(e.into());
            }
        };
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO backup_history (id, backup_type, file_name, destination_path, size_bytes, sha256_file, schema_version, app_version, status, created_by, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'verified', ?9, ?10);",
                params![
                    new_id(),
                    if backup_type == "automatic" { "automatic" } else { "manual" },
                    bak.file_name,
                    bak.file_path,
                    i64::try_from(bak.size_bytes).unwrap_or(i64::MAX),
                    bak.sha256_file,
                    TARGET_SCHEMA_VERSION,
                    APP_VERSION,
                    actor.user_id,
                    bak.created_at_utc
                ],
            )?;
            record_audit(
                tx,
                None,
                Some(&actor.user_id),
                "backup.verified",
                "backup",
                None,
                &format!("Verified encrypted backup {}", bak.file_name),
                None,
            )?;
            Ok(())
        })?;
        if backup_type == "automatic" {
            let _ = prune_automatic_backups(&self.paths.backups_auto_dir, 7);
        }
        self.logger.info(
            LogCategory::Backup,
            &format!("Backup verified file={}", bak.file_name),
        );
        Ok(bak)
    }

    /// Lists recorded backup history entries.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_backup_history(&self, token: &str) -> Result<Vec<BackupHistoryDto>, AppError> {
        self.require_permission(token, "backup:run", None)?;
        Ok(self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, backup_type, file_name, destination_path, size_bytes, status, created_at
                 FROM backup_history ORDER BY created_at DESC LIMIT 100;",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(BackupHistoryDto {
                        id: r.get(0)?,
                        backup_type: r.get(1)?,
                        file_name: r.get(2)?,
                        destination_path: r.get(3)?,
                        size_bytes: r.get(4)?,
                        status: r.get(5)?,
                        created_at: r.get(6)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?)
    }

    /// Verifies and previews metadata inside a `.scbak` file WITHOUT modifying the active database.
    ///
    /// # Errors
    /// Returns [`AppError`] if the password is wrong or archive is corrupted.
    pub fn verify_backup_file(
        &self,
        token: &str,
        file_path: &str,
        password: &str,
    ) -> Result<staycore_backup::BackupManifest, AppError> {
        self.require_permission(token, "backup:restore", None)?;
        let stage = self
            .paths
            .pre_restore_dir
            .join(format!("verify_{}", new_id()));
        let res = decrypt_and_extract_to_staging(Path::new(file_path.trim()), password, &stage);
        let _ = fs::remove_dir_all(&stage);
        match res {
            Ok(payload) => {
                self.logger
                    .info(LogCategory::Backup, "Backup verification succeeded");
                Ok(payload.manifest)
            }
            Err(e) => {
                self.logger.warn(
                    LogCategory::Security,
                    "Backup verification failed (wrong password or corrupt archive)",
                );
                Err(e.into())
            }
        }
    }
}

fn find_headless_chromium_browser() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut candidates = Vec::new();
        for env_key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(env_key) {
                let bp = std::path::PathBuf::from(base);
                candidates.push(
                    bp.join("Microsoft")
                        .join("Edge")
                        .join("Application")
                        .join("msedge.exe"),
                );
                candidates.push(
                    bp.join("Google")
                        .join("Chrome")
                        .join("Application")
                        .join("chrome.exe"),
                );
            }
        }
        candidates.into_iter().find(|p| p.is_file())
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

fn path_to_file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let encoded = raw.replace(' ', "%20");
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

fn render_html_to_pdf_offline(
    html_path: &Path,
    pdf_dest: &Path,
    profile_dir: &Path,
) -> Result<(), AppError> {
    let browser = find_headless_chromium_browser().ok_or_else(|| {
        AppError::Internal(
            "Microsoft Edge or Google Chrome is required to export a real PDF offline.".to_owned(),
        )
    })?;
    let _ = fs::remove_file(pdf_dest);
    let _ = fs::create_dir_all(profile_dir);
    let file_url = path_to_file_url(html_path);

    let mut cmd = std::process::Command::new(&browser);
    cmd.arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--no-pdf-header-footer")
        .arg("--print-to-pdf-no-header")
        .arg(format!("--user-data-dir={}", profile_dir.to_string_lossy()))
        .arg(format!("--print-to-pdf={}", pdf_dest.to_string_lossy()))
        .arg(file_url);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let output = cmd
        .output()
        .map_err(|e| AppError::Internal(format!("Failed to launch PDF renderer: {e}")))?;
    if !pdf_dest.is_file() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::Internal(format!(
            "PDF file was not created (exit={:?}): {}",
            output.status.code(),
            stderr.trim()
        )));
    }
    let bytes = fs::read(pdf_dest)?;
    if bytes.len() < 100 || !bytes.starts_with(b"%PDF-") {
        let _ = fs::remove_file(pdf_dest);
        return Err(AppError::Internal(
            "Generated output is not a valid PDF file.".to_owned(),
        ));
    }
    Ok(())
}

fn recompute_invoice_totals(
    tx: &rusqlite::Transaction<'_>,
    invoice_id: &str,
    now: &str,
) -> Result<(), staycore_db::DbError> {
    let subtotal: i64 = tx.query_row(
        "SELECT COALESCE(SUM(line_total_minor), 0) FROM invoice_items WHERE invoice_id = ?1 AND item_type IN ('room_charge', 'extra_charge', 'adjustment');",
        params![invoice_id],
        |r| r.get(0),
    )?;
    let discount_neg: i64 = tx.query_row(
        "SELECT COALESCE(SUM(line_total_minor), 0) FROM invoice_items WHERE invoice_id = ?1 AND item_type = 'discount';",
        params![invoice_id],
        |r| r.get(0),
    )?;
    let tax: i64 = tx.query_row(
        "SELECT COALESCE(SUM(line_total_minor), 0) FROM invoice_items WHERE invoice_id = ?1 AND item_type IN ('tax', 'service_charge');",
        params![invoice_id],
        |r| r.get(0),
    )?;
    let discount_minor = discount_neg.abs();
    let total_minor = subtotal
        .saturating_sub(discount_minor)
        .saturating_add(tax)
        .max(0);
    tx.execute(
        "UPDATE invoices SET subtotal_minor = ?1, discount_minor = ?2, tax_minor = ?3, total_minor = ?4, updated_at = ?5 WHERE id = ?6;",
        params![subtotal, discount_minor, tax, total_minor, now, invoice_id],
    )?;
    recompute_invoice_payment_status(tx, invoice_id, total_minor, now)
}

fn recompute_invoice_payment_status(
    tx: &rusqlite::Transaction<'_>,
    invoice_id: &str,
    invoice_total: i64,
    now: &str,
) -> Result<(), staycore_db::DbError> {
    let gross_paid: i64 = tx.query_row(
        "SELECT COALESCE(SUM(base_amount_minor), 0) FROM payments WHERE invoice_id = ?1 AND status = 'posted';",
        params![invoice_id],
        |r| r.get(0),
    )?;
    let refunded: i64 = tx.query_row(
        "SELECT COALESCE(SUM(base_amount_minor), 0) FROM refunds WHERE invoice_id = ?1 AND status = 'posted';",
        params![invoice_id],
        |r| r.get(0),
    )?;
    let status = PaymentStatus::derive(invoice_total, gross_paid, refunded);
    tx.execute(
        "UPDATE invoices SET payment_status = ?1, updated_at = ?2 WHERE id = ?3;",
        params![status.as_str(), now, invoice_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use staycore_config::AppPaths;

    #[test]
    fn end_to_end_hospitality_workflow_and_security_guards() {
        let root = std::env::temp_dir().join(format!("staycore_e2e_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let app = StayCoreApp::boot_with_paths(AppPaths::from_root(root.clone())).expect("boot");

        // 1. Setup first admin (no email) & verify setup is locked afterwards
        let setup = app
            .complete_initial_setup(
                "admin",
                "Owner Admin",
                "StrongAdminPass!1",
                "StrongAdminPass!1",
            )
            .expect("setup");
        assert_eq!(setup.recovery_codes.len(), 6);
        assert!(app
            .complete_initial_setup("admin2", "Hack", "StrongAdminPass!2", "StrongAdminPass!2")
            .is_err());
        let admin_tok = setup.session_token;

        // 2. Create limited housekeeping staff & verify backend RBAC rejects admin actions
        app.create_user(
            &admin_tok,
            "cleaner1",
            "Housekeeper",
            "CleanerPass!1234",
            "housekeeping",
            true,
            &[],
        )
        .expect("create user");
        let hk_login = app
            .login("cleaner1", "CleanerPass!1234", false)
            .expect("hk login");
        assert!(app
            .create_property(
                &hk_login.session_token,
                "P2",
                "Bad",
                "hotel",
                None,
                None,
                "MYR",
                ""
            )
            .is_err());
        assert!(app
            .query_logs(&hk_login.session_token, None, None, None, 10)
            .is_err());

        // 3. Multi-property + Room + Tax Rule + Guest (masked IC)
        let prop1 = app
            .create_property(
                &admin_tok,
                "KL1",
                "StayCore KL",
                "hotel",
                Some("KL"),
                None,
                "MYR",
                "Asia/Kuala_Lumpur",
            )
            .expect("prop1");
        let _prop2 = app
            .create_property(
                &admin_tok,
                "SG1",
                "StayCore SG",
                "hotel",
                Some("SG"),
                None,
                "SGD",
                "Asia/Singapore",
            )
            .expect("prop2");
        app.create_tax_rule(&admin_tok, &prop1.id, "SST", "SST 8%", "percent_bp", 800)
            .expect("tax");
        let rt = app
            .create_room_type(&admin_tok, &prop1.id, "DLX", "Deluxe", 2, 1, 20_000)
            .expect("rt");
        let room = app
            .create_room(&admin_tok, &prop1.id, &rt.id, "101", None, None)
            .expect("room");
        let guest = app
            .create_guest(
                &admin_tok,
                "Ahmad bin Ali",
                Some("0123456789"),
                None,
                Some("MY"),
                "vip",
                Some("ic"),
                Some("900101-14-1234"),
                None,
            )
            .expect("guest");
        assert_eq!(guest.id_doc_masked.as_deref(), Some("****1234"));

        // 4. Create reservation, block overlap, allow back-to-back
        let res = app
            .create_reservation(
                &admin_tok,
                &prop1.id,
                &guest.id,
                &room.id,
                "2026-12-24",
                "2026-12-26",
                2,
                0,
                "walk_in",
                None,
            )
            .expect("res1");
        assert_eq!(res.total_room_charge_minor, 40_000); // 2 nights * RM 200.00
        assert!(app
            .create_reservation(
                &admin_tok,
                &prop1.id,
                &guest.id,
                &room.id,
                "2026-12-25",
                "2026-12-27",
                2,
                0,
                "walk_in",
                None
            )
            .is_err());
        app.create_reservation(
            &admin_tok,
            &prop1.id,
            &guest.id,
            &room.id,
            "2026-12-26",
            "2026-12-28",
            1,
            0,
            "direct",
            None,
        )
        .expect("back-to-back ok");

        // 5. Check-in -> Check-out -> Housekeeping task auto-created
        app.check_in(&admin_tok, &res.segment_id, Some("KEY-101"))
            .expect("check_in");
        app.check_out(&admin_tok, &res.segment_id)
            .expect("check_out");
        let hk_tasks = app
            .list_housekeeping_tasks(&admin_tok, Some(&prop1.id))
            .unwrap();
        assert_eq!(hk_tasks.len(), 1);
        app.update_housekeeping_status(&admin_tok, &hk_tasks[0].id, "ready")
            .unwrap();

        // 6. Invoice (RM 400 + 8% SST = RM 432.00 = 43200 sen) + USD FX payment!
        let inv = app
            .create_invoice_from_reservation(&admin_tok, &res.id, 0, None, 0)
            .expect("invoice");
        assert_eq!(inv.total_minor, 43_200);
        assert!(app
            .record_payment(
                &admin_tok,
                &inv.id,
                "card",
                "MYR",
                10_000,
                100_000_000,
                false,
                Some("4532 0151 1283 0366")
            )
            .is_err()); // Luhn PAN rejected!
        app.record_payment(
            &admin_tok,
            &inv.id,
            "cash",
            "USD",
            5000,
            445_000_000,
            false,
            None,
        )
        .expect("usd payment"); // USD 50 @ 4.45 = RM 222.50 (22250 sen)
        let inv_after = app.list_invoices(&admin_tok, Some(&prop1.id)).unwrap()[0].clone();
        assert_eq!(inv_after.gross_paid_minor, 22_250);
        assert_eq!(inv_after.outstanding_minor, 20_950);
        assert_eq!(inv_after.payment_status, "partial");

        // 7. EOD closing locks business date against retroactive edits
        let today = StayCoreApp::today_local();
        app.run_eod_closing(&admin_tok, &prop1.id, &today, 22_250)
            .expect("eod");
        assert!(app.void_invoice(&admin_tok, &inv.id, "test").is_err());

        // 8. Report preview escapes HTML & logs never leak secrets/IC
        let preview = app
            .generate_daily_report_preview(&admin_tok, Some(&prop1.id), PaperSize::A4)
            .unwrap();
        assert!(preview.html.contains("209.50"));
        let logs = app.query_logs(&admin_tok, None, None, None, 500).unwrap();
        for entry in &logs {
            assert!(!entry.line.contains("StrongAdminPass!1"));
            assert!(!entry.line.contains("900101-14-1234"));
        }

        // 9. Health check
        let health = app.system_health(&admin_tok).unwrap();
        assert_eq!(health.db_integrity, "ok");

        // 10. Real A4 PDF export (offline headless Chromium)
        if find_headless_chromium_browser().is_some() {
            let pdf_path = app
                .save_invoice_pdf(&admin_tok, &inv.id, PaperSize::A4)
                .expect("save_invoice_pdf");
            assert!(pdf_path.ends_with("_A4.pdf"));
            let pdf_bytes = fs::read(&pdf_path).expect("read pdf");
            assert!(pdf_bytes.starts_with(b"%PDF-"));
            let pdf_text = String::from_utf8_lossy(&pdf_bytes);
            assert!(
                pdf_text.contains("/MediaBox"),
                "PDF should contain a MediaBox definition"
            );
        }

        // 11. Multi-report Center, Official Payment Receipt & Saved Documents listing
        let month_start = format!("{}-01", &today[0..7]);
        let rev = app
            .generate_report_data(
                &admin_tok,
                "revenue_invoices",
                Some(&prop1.id),
                &month_start,
                &today,
                PaperSize::A4,
            )
            .expect("revenue report");
        assert_eq!(rev.rows.len(), 1);
        assert!(rev.html.contains("432.00"));

        let pay_rpt = app
            .generate_report_data(
                &admin_tok,
                "payments_collection",
                Some(&prop1.id),
                &month_start,
                &today,
                PaperSize::A4,
            )
            .expect("payments report");
        assert_eq!(pay_rpt.rows.len(), 1);
        assert!(pay_rpt.html.contains("222.50"));

        let out_rpt = app
            .generate_report_data(
                &admin_tok,
                "outstanding_balances",
                Some(&prop1.id),
                &month_start,
                &today,
                PaperSize::A4,
            )
            .expect("outstanding report");
        assert_eq!(out_rpt.rows.len(), 1);
        assert!(out_rpt.html.contains("209.50"));

        let csv_path = app
            .export_report(
                &admin_tok,
                "revenue_invoices",
                Some(&prop1.id),
                &month_start,
                &today,
                "csv",
                PaperSize::A4,
            )
            .expect("export csv");
        assert!(csv_path.ends_with(".csv"));
        let xlsx_path = app
            .export_report(
                &admin_tok,
                "tax_summary",
                Some(&prop1.id),
                &month_start,
                &today,
                "xlsx",
                PaperSize::A4,
            )
            .expect("export xlsx");
        assert!(xlsx_path.ends_with(".xlsx"));

        let payments = app.list_payments(&admin_tok, Some(&prop1.id)).unwrap();
        let rcp_prev = app
            .generate_receipt_preview(&admin_tok, &payments[0].id, PaperSize::A4)
            .expect("receipt preview");
        assert!(rcp_prev.html.contains("OFFICIAL RECEIPT"));
        assert!(rcp_prev.html.contains("222.50"));

        if find_headless_chromium_browser().is_some() {
            let rcp_pdf = app
                .save_receipt_pdf(&admin_tok, &payments[0].id, PaperSize::A4)
                .expect("save_receipt_pdf");
            assert!(rcp_pdf.ends_with("_A4.pdf"));
            assert!(fs::read(&rcp_pdf).unwrap().starts_with(b"%PDF-"));
        }

        let saved_docs = app.list_saved_documents(&admin_tok).expect("list docs");
        assert!(saved_docs.len() >= 2);

        let _ = fs::remove_dir_all(root);
    }
}
