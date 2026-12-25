//! Operational services: Multi-property, rooms, tax rules, guests, reservations (anti-overlap
//! + rate snapshots), front desk (check-in/out, room move, extend stay), and dashboard metrics.

use crate::dto::{
    CurrencyDto, DashboardSummaryDto, FloorDto, GuestDto, GuestInput, PropertyDto, PropertyInput,
    ReservationDto, ReservationInput, RoomDetailsInput, RoomDto, RoomTypeDto, TaxRuleDto,
};
use crate::{AppError, StayCoreApp};
use chrono::NaiveDate;
use rusqlite::{params, OptionalExtension};
use staycore_backup::is_backup_overdue;
use staycore_db::{new_id, next_document_number, now_utc_rfc3339, record_audit};
use staycore_domain::{calc_occupancy_bp, validate_iso_date, validate_stay_range, RoomStatus};
use staycore_logging::LogCategory;
use staycore_security::{
    aes256_gcm_encrypt, fill_random_bytes, hmac_sha256_hex, mask_document_number,
};
use std::fs;
use std::path::Path;

impl StayCoreApp {
    /// Lists supported currencies.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_currencies(&self, token: &str) -> Result<Vec<CurrencyDto>, AppError> {
        self.require_authenticated(token)?;
        Ok(self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT code, name, symbol, minor_unit_exponent FROM currencies WHERE is_active = 1 ORDER BY code;",
            )?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(CurrencyDto {
                        code: r.get(0)?,
                        name: r.get(1)?,
                        symbol: r.get(2)?,
                        minor_unit_exponent: u8::try_from(r.get::<_, i64>(3)?).unwrap_or(2),
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?)
    }

    /// Lists properties visible to the authenticated user (including full letterhead details).
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_properties(&self, token: &str) -> Result<Vec<PropertyDto>, AppError> {
        let sess = self.require_permission(token, "property:read", None)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, code, name, property_type, address, city, state, postal_code,
                        country_code, phone, fax, email_optional, website, business_reg_no,
                        tax_reg_no, logo_path, currency_code, timezone,
                        default_check_in_time, default_check_out_time,
                        invoice_prefix, receipt_prefix, reservation_prefix, invoice_terms,
                        is_active
                 FROM properties ORDER BY name;",
            )?;
            let list = stmt
                .query_map([], |r| {
                    Ok(PropertyDto {
                        id: r.get(0)?,
                        code: r.get(1)?,
                        name: r.get(2)?,
                        property_type: r.get(3)?,
                        address: r.get(4)?,
                        city: r.get(5)?,
                        state: r.get(6)?,
                        postal_code: r.get(7)?,
                        country_code: r.get(8)?,
                        phone: r.get(9)?,
                        fax: r.get(10)?,
                        email_optional: r.get(11)?,
                        website: r.get(12)?,
                        business_reg_no: r.get(13)?,
                        tax_reg_no: r.get(14)?,
                        logo_path: r.get(15)?,
                        currency_code: r.get(16)?,
                        timezone: r.get(17)?,
                        default_check_in_time: r.get(18)?,
                        default_check_out_time: r.get(19)?,
                        invoice_prefix: r.get(20)?,
                        receipt_prefix: r.get(21)?,
                        reservation_prefix: r.get(22)?,
                        invoice_terms: r.get(23)?,
                        is_active: r.get::<_, i64>(24)? == 1,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|p| sess.all_properties_access || sess.property_ids.contains(&p.id))
            .collect())
    }

    /// Creates a new property (short helper delegating to [`Self::create_property_full`]).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or uniqueness failure.
    #[allow(clippy::too_many_arguments)]
    pub fn create_property(
        &self,
        token: &str,
        code: &str,
        name: &str,
        property_type: &str,
        address: Option<&str>,
        phone: Option<&str>,
        currency_code: &str,
        timezone: &str,
    ) -> Result<PropertyDto, AppError> {
        self.create_property_full(
            token,
            &PropertyInput {
                code: code.to_owned(),
                name: name.to_owned(),
                property_type: property_type.to_owned(),
                address: address.map(ToOwned::to_owned),
                phone: phone.map(ToOwned::to_owned),
                currency_code: currency_code.to_owned(),
                timezone: timezone.to_owned(),
                default_check_in_time: "15:00".to_owned(),
                default_check_out_time: "12:00".to_owned(),
                invoice_prefix: "INV".to_owned(),
                receipt_prefix: "RCP".to_owned(),
                reservation_prefix: "RES".to_owned(),
                ..PropertyInput::default()
            },
        )
    }

    /// Creates a new property with full letterhead, contact, fax, email, tax, logo & invoice terms.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or uniqueness failure.
    pub fn create_property_full(
        &self,
        token: &str,
        input: &PropertyInput,
    ) -> Result<PropertyDto, AppError> {
        let actor = self.require_permission(token, "property:manage", None)?;
        let code_u = input.code.trim().to_ascii_uppercase();
        let clean_name = input.name.trim();
        if code_u.is_empty() || clean_name.is_empty() {
            return Err(AppError::Validation(
                "Property code and name are required".to_owned(),
            ));
        }
        let id = new_id();
        let now = now_utc_rfc3339();
        let ptype = clean_property_type(&input.property_type);
        let tz = default_if_empty(&input.timezone, "Asia/Kuala_Lumpur");
        let cur = default_if_empty(&input.currency_code, "MYR").to_ascii_uppercase();
        let ci_time = default_if_empty(&input.default_check_in_time, "15:00");
        let co_time = default_if_empty(&input.default_check_out_time, "12:00");
        let inv_pref = default_if_empty(&input.invoice_prefix, "INV").to_ascii_uppercase();
        let rcp_pref = default_if_empty(&input.receipt_prefix, "RCP").to_ascii_uppercase();
        let res_pref = default_if_empty(&input.reservation_prefix, "RES").to_ascii_uppercase();
        let addr = clean_opt(input.address.as_deref());
        let city = clean_opt(input.city.as_deref());
        let state = clean_opt(input.state.as_deref());
        let postal = clean_opt(input.postal_code.as_deref());
        let country = clean_opt(input.country_code.as_deref());
        let phone = clean_opt(input.phone.as_deref());
        let fax = clean_opt(input.fax.as_deref());
        let email = clean_opt(input.email_optional.as_deref());
        let website = clean_opt(input.website.as_deref());
        let reg_no = clean_opt(input.business_reg_no.as_deref());
        let tax_no = clean_opt(input.tax_reg_no.as_deref());
        let logo = clean_opt(input.logo_path.as_deref());
        let terms = clean_opt(input.invoice_terms.as_deref());

        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO properties (
                    id, code, name, property_type, address, city, state, postal_code, country_code,
                    phone, fax, email_optional, website, business_reg_no, tax_reg_no, logo_path,
                    currency_code, timezone, default_check_in_time, default_check_out_time,
                    invoice_prefix, receipt_prefix, reservation_prefix, invoice_terms,
                    created_at, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                    ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19, ?20,
                    ?21, ?22, ?23, ?24,
                    ?25, ?25
                 );",
                params![
                    id, code_u, clean_name, ptype, addr, city, state, postal, country, phone, fax,
                    email, website, reg_no, tax_no, logo, cur, tz, ci_time, co_time, inv_pref,
                    rcp_pref, res_pref, terms, now
                ],
            )?;
            record_audit(
                tx,
                Some(&id),
                Some(&actor.user_id),
                "property.create",
                "property",
                Some(&id),
                &format!("Created property {code_u} ({cur})"),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Application,
            &format!("Property created property_id={id} code={code_u}"),
        );
        self.list_properties(token)?
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| AppError::NotFound("Created property".to_owned()))
    }

    /// Updates an existing property profile (logo, phone, fax, email, website, tax/SSM no., terms, etc.).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or conflict failure.
    pub fn update_property(
        &self,
        token: &str,
        property_id: &str,
        input: &PropertyInput,
    ) -> Result<PropertyDto, AppError> {
        let actor = self.require_permission(token, "property:manage", Some(property_id))?;
        let code_u = input.code.trim().to_ascii_uppercase();
        let clean_name = input.name.trim();
        if code_u.is_empty() || clean_name.is_empty() {
            return Err(AppError::Validation(
                "Property code and name are required".to_owned(),
            ));
        }
        let now = now_utc_rfc3339();
        let ptype = clean_property_type(&input.property_type);
        let tz = default_if_empty(&input.timezone, "Asia/Kuala_Lumpur");
        let cur = default_if_empty(&input.currency_code, "MYR").to_ascii_uppercase();
        let ci_time = default_if_empty(&input.default_check_in_time, "15:00");
        let co_time = default_if_empty(&input.default_check_out_time, "12:00");
        let inv_pref = default_if_empty(&input.invoice_prefix, "INV").to_ascii_uppercase();
        let rcp_pref = default_if_empty(&input.receipt_prefix, "RCP").to_ascii_uppercase();
        let res_pref = default_if_empty(&input.reservation_prefix, "RES").to_ascii_uppercase();
        let addr = clean_opt(input.address.as_deref());
        let city = clean_opt(input.city.as_deref());
        let state = clean_opt(input.state.as_deref());
        let postal = clean_opt(input.postal_code.as_deref());
        let country = clean_opt(input.country_code.as_deref());
        let phone = clean_opt(input.phone.as_deref());
        let fax = clean_opt(input.fax.as_deref());
        let email = clean_opt(input.email_optional.as_deref());
        let website = clean_opt(input.website.as_deref());
        let reg_no = clean_opt(input.business_reg_no.as_deref());
        let tax_no = clean_opt(input.tax_reg_no.as_deref());
        let logo = clean_opt(input.logo_path.as_deref());
        let terms = clean_opt(input.invoice_terms.as_deref());

        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE properties SET
                    code = ?1, name = ?2, property_type = ?3,
                    address = ?4, city = ?5, state = ?6, postal_code = ?7, country_code = ?8,
                    phone = ?9, fax = ?10, email_optional = ?11, website = ?12,
                    business_reg_no = ?13, tax_reg_no = ?14, logo_path = ?15,
                    currency_code = ?16, timezone = ?17,
                    default_check_in_time = ?18, default_check_out_time = ?19,
                    invoice_prefix = ?20, receipt_prefix = ?21, reservation_prefix = ?22,
                    invoice_terms = ?23, updated_at = ?24
                 WHERE id = ?25;",
                params![
                    code_u,
                    clean_name,
                    ptype,
                    addr,
                    city,
                    state,
                    postal,
                    country,
                    phone,
                    fax,
                    email,
                    website,
                    reg_no,
                    tax_no,
                    logo,
                    cur,
                    tz,
                    ci_time,
                    co_time,
                    inv_pref,
                    rcp_pref,
                    res_pref,
                    terms,
                    now,
                    property_id
                ],
            )?;
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "property.update",
                "property",
                Some(property_id),
                &format!("Updated property profile {code_u}"),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Application,
            &format!("Property updated property_id={property_id} code={code_u}"),
        );
        self.list_properties(token)?
            .into_iter()
            .find(|p| p.id == property_id)
            .ok_or_else(|| AppError::NotFound("Updated property".to_owned()))
    }

    /// Validates and copies a property logo image into `Attachments/PropertyLogos/`.
    /// Returns the safe managed filename (e.g. `logo_019....png`).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, unsupported format, >2 MB file, or I/O error.
    pub fn save_property_logo(&self, token: &str, source_path: &str) -> Result<String, AppError> {
        self.require_permission(token, "property:manage", None)?;
        let src = Path::new(source_path.trim());
        if !src.is_file() {
            return Err(AppError::Validation(
                "Selected logo file does not exist.".to_owned(),
            ));
        }
        let ext = src
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg") {
            return Err(AppError::Validation(
                "Logo must be a PNG, JPG, WEBP, or SVG image.".to_owned(),
            ));
        }
        let bytes = fs::read(src)?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(AppError::Validation(
                "Logo file size must not exceed 2 MB.".to_owned(),
            ));
        }
        fs::create_dir_all(&self.paths.property_logos_dir)?;
        let file_name = format!("logo_{}.{ext}", new_id());
        let dest = self.paths.property_logos_dir.join(&file_name);
        fs::write(&dest, &bytes)?;
        Ok(file_name)
    }

    /// Loads a managed property logo file as a safe inline base64 `data:image/...` URI.
    /// Rejects path traversal attempts.
    #[must_use]
    pub fn load_property_logo_data_url(&self, logo_file: Option<&str>) -> Option<String> {
        let name = logo_file?.trim();
        if name.is_empty() || name.contains("..") || name.contains('/') || name.contains('\\') {
            return None;
        }
        let path = self.paths.property_logos_dir.join(name);
        let bytes = fs::read(&path).ok()?;
        if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
            return None;
        }
        let mime = match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("svg") => "image/svg+xml",
            _ => return None,
        };
        let encoded = encode_base64(&bytes);
        Some(format!("data:{mime};base64,{encoded}"))
    }

    /// Creates a tax or service charge rule for a property.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or validation failure.
    pub fn create_tax_rule(
        &self,
        token: &str,
        property_id: &str,
        code: &str,
        name: &str,
        calc_type: &str,
        rate_value: i64,
    ) -> Result<TaxRuleDto, AppError> {
        let actor = self.require_permission(token, "property:manage", Some(property_id))?;
        if rate_value < 0 {
            return Err(AppError::Validation(
                "Tax rate cannot be negative".to_owned(),
            ));
        }
        let id = new_id();
        let today = Self::today_local();
        let code_u = code.trim().to_ascii_uppercase();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO tax_rules (id, property_id, code, name, calc_type, rate_value, effective_from)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7);",
                params![id, property_id, code_u, name.trim(), calc_type, rate_value, today],
            )?;
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "tax_rule.create",
                "tax_rule",
                Some(&id),
                &format!("Created tax rule {code_u}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(TaxRuleDto {
            id,
            property_id: property_id.to_owned(),
            code: code_u,
            name: name.trim().to_owned(),
            calc_type: calc_type.to_owned(),
            rate_value,
            is_active: true,
        })
    }

    /// Updates an existing tax or service charge rule.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or DB failure.
    pub fn update_tax_rule(
        &self,
        token: &str,
        tax_rule_id: &str,
        code: &str,
        name: &str,
        calc_type: &str,
        rate_value: i64,
    ) -> Result<TaxRuleDto, AppError> {
        let property_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM tax_rules WHERE id = ?1;",
                params![tax_rule_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&property_id))?;
        let code_u = code.trim().to_ascii_uppercase();
        let clean_name = name.trim();
        if code_u.is_empty() || clean_name.is_empty() {
            return Err(AppError::Validation(
                "Tax code and name are required.".to_owned(),
            ));
        }
        if rate_value < 0 {
            return Err(AppError::Validation(
                "Tax rate cannot be negative.".to_owned(),
            ));
        }
        let ct = match calc_type.trim() {
            "fixed_per_night_minor" | "fixed_per_stay_minor" => calc_type.trim(),
            _ => "percent_bp",
        };
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE tax_rules SET code = ?2, name = ?3, calc_type = ?4, rate_value = ?5 WHERE id = ?1;",
                params![tax_rule_id, code_u, clean_name, ct, rate_value],
            )?;
            record_audit(
                tx,
                Some(&property_id),
                Some(&actor.user_id),
                "tax_rule.update",
                "tax_rule",
                Some(tax_rule_id),
                &format!("Updated tax rule {code_u} — {clean_name}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(TaxRuleDto {
            id: tax_rule_id.to_owned(),
            property_id,
            code: code_u,
            name: clean_name.to_owned(),
            calc_type: ct.to_owned(),
            rate_value,
            is_active: true,
        })
    }

    /// Removes a tax rule (deletes if unused by past invoices; otherwise deactivates it
    /// so historical invoice records stay intact).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or DB failure.
    pub fn delete_tax_rule(&self, token: &str, tax_rule_id: &str) -> Result<bool, AppError> {
        let (property_id, code, name): (String, String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, code, name FROM tax_rules WHERE id = ?1;",
                params![tax_rule_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&property_id))?;
        let deleted_permanently = self.db.with_immediate_tx(|tx| {
            let ref_count: i64 = tx.query_row(
                "SELECT COUNT(*) FROM invoice_items WHERE tax_rule_id = ?1;",
                params![tax_rule_id],
                |r| r.get(0),
            )?;
            let hard_delete = ref_count == 0;
            if hard_delete {
                tx.execute("DELETE FROM tax_rules WHERE id = ?1;", params![tax_rule_id])?;
            } else {
                tx.execute(
                    "UPDATE tax_rules SET is_active = 0 WHERE id = ?1;",
                    params![tax_rule_id],
                )?;
            }
            record_audit(
                tx,
                Some(&property_id),
                Some(&actor.user_id),
                "tax_rule.remove",
                "tax_rule",
                Some(tax_rule_id),
                &format!("Removed tax rule {code} — {name}"),
                None,
            )?;
            Ok(hard_delete)
        })?;
        Ok(deleted_permanently)
    }

    /// Lists active tax rules for a property.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_tax_rules(
        &self,
        token: &str,
        property_id: &str,
    ) -> Result<Vec<TaxRuleDto>, AppError> {
        self.require_permission(token, "property:read", Some(property_id))?;
        Ok(self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, property_id, code, name, calc_type, rate_value, is_active
                 FROM tax_rules WHERE property_id = ?1 AND is_active = 1 ORDER BY apply_order, code;",
            )?;
            let rows = stmt
                .query_map(params![property_id], |r| {
                    Ok(TaxRuleDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        code: r.get(2)?,
                        name: r.get(3)?,
                        calc_type: r.get(4)?,
                        rate_value: r.get(5)?,
                        is_active: r.get::<_, i64>(6)? == 1,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?)
    }

    /// Lists building floors optionally scoped to a single property.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_floors(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<FloorDto>, AppError> {
        let sess = self.require_permission(token, "room:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, property_id, building_id, floor_number, label
                 FROM floors
                 WHERE (?1 IS NULL OR property_id = ?1)
                 ORDER BY property_id, floor_number, label;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(FloorDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        building_id: r.get(2)?,
                        floor_number: r.get(3)?,
                        label: r.get(4)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|f| sess.all_properties_access || sess.property_ids.contains(&f.property_id))
            .collect())
    }

    /// Creates a floor inside a property (auto-creating a default `MAIN` building if none exists).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or duplicate floor number.
    pub fn create_floor(
        &self,
        token: &str,
        property_id: &str,
        floor_number: i64,
        label: &str,
    ) -> Result<FloorDto, AppError> {
        let actor = self.require_permission(token, "property:manage", Some(property_id))?;
        let clean_label = if label.trim().is_empty() {
            format!("Floor {floor_number}")
        } else {
            label.trim().to_owned()
        };
        let fid = new_id();
        let bld_id = self.db.with_immediate_tx(|tx| {
            let existing: Option<String> = tx
                .query_row(
                    "SELECT id FROM buildings WHERE property_id = ?1 AND is_active = 1 ORDER BY code LIMIT 1;",
                    params![property_id],
                    |r| r.get(0),
                )
                .optional()?;
            let bid = match existing {
                Some(id) => id,
                None => {
                    let new_bid = new_id();
                    tx.execute(
                        "INSERT INTO buildings (id, property_id, code, name, is_active) VALUES (?1, ?2, 'MAIN', 'Main Building', 1);",
                        params![new_bid, property_id],
                    )?;
                    new_bid
                }
            };
            tx.execute(
                "INSERT INTO floors (id, property_id, building_id, floor_number, label) VALUES (?1, ?2, ?3, ?4, ?5);",
                params![fid, property_id, bid, floor_number, clean_label],
            )?;
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "floor.create",
                "floor",
                Some(&fid),
                &format!("Created floor {clean_label} (#{floor_number})"),
                None,
            )?;
            Ok(bid)
        })?;
        Ok(FloorDto {
            id: fid,
            property_id: property_id.to_owned(),
            building_id: bld_id,
            floor_number,
            label: clean_label,
        })
    }

    /// Removes a floor and safely unassigns any rooms previously pointing to it.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or DB failure.
    pub fn delete_floor(&self, token: &str, floor_id: &str) -> Result<(), AppError> {
        let (prop_id, label): (String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, label FROM floors WHERE id = ?1;",
                params![floor_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&prop_id))?;
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE rooms SET floor_id = NULL WHERE floor_id = ?1;",
                params![floor_id],
            )?;
            tx.execute("DELETE FROM floors WHERE id = ?1;", params![floor_id])?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "floor.delete",
                "floor",
                Some(floor_id),
                &format!("Deleted floor {label}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Creates a room type inside a property (`base_rate_minor` in integer minor units).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or validation failure.
    pub fn create_room_type(
        &self,
        token: &str,
        property_id: &str,
        code: &str,
        name: &str,
        max_adults: i64,
        max_children: i64,
        base_rate_minor: i64,
    ) -> Result<RoomTypeDto, AppError> {
        self.create_room_type_full(
            token,
            property_id,
            code,
            name,
            None,
            max_adults,
            max_children,
            base_rate_minor,
        )
    }

    /// Creates a room type with optional description (bed type, room size, highlights).
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or duplicate code failure.
    #[allow(clippy::too_many_arguments)]
    pub fn create_room_type_full(
        &self,
        token: &str,
        property_id: &str,
        code: &str,
        name: &str,
        description: Option<&str>,
        max_adults: i64,
        max_children: i64,
        base_rate_minor: i64,
    ) -> Result<RoomTypeDto, AppError> {
        let actor = self.require_permission(token, "property:manage", Some(property_id))?;
        let code_u = code.trim().to_ascii_uppercase();
        let clean_name = name.trim();
        if code_u.is_empty() || clean_name.is_empty() {
            return Err(AppError::Validation(
                "Room type code and name are required".to_owned(),
            ));
        }
        if base_rate_minor < 0 || max_adults < 1 || max_children < 0 {
            return Err(AppError::Validation(
                "Invalid room type capacity or rate".to_owned(),
            ));
        }
        let desc = clean_opt(description);
        let id = new_id();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO room_types (id, property_id, code, name, description, max_adults, max_children, base_rate_minor)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8);",
                params![id, property_id, code_u, clean_name, desc, max_adults, max_children, base_rate_minor],
            )?;
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "room_type.create",
                "room_type",
                Some(&id),
                &format!("Created room type {code_u} — {clean_name}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(RoomTypeDto {
            id,
            property_id: property_id.to_owned(),
            code: code_u,
            name: clean_name.to_owned(),
            description: desc,
            max_adults,
            max_children,
            base_rate_minor,
            rooms_count: 0,
        })
    }

    /// Updates an existing room type.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, or duplicate code failure.
    #[allow(clippy::too_many_arguments)]
    pub fn update_room_type(
        &self,
        token: &str,
        room_type_id: &str,
        code: &str,
        name: &str,
        description: Option<&str>,
        max_adults: i64,
        max_children: i64,
        base_rate_minor: i64,
    ) -> Result<RoomTypeDto, AppError> {
        let prop_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM room_types WHERE id = ?1;",
                params![room_type_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&prop_id))?;
        let code_u = code.trim().to_ascii_uppercase();
        let clean_name = name.trim();
        if code_u.is_empty() || clean_name.is_empty() {
            return Err(AppError::Validation(
                "Room type code and name are required".to_owned(),
            ));
        }
        if base_rate_minor < 0 || max_adults < 1 || max_children < 0 {
            return Err(AppError::Validation(
                "Invalid room type capacity or rate".to_owned(),
            ));
        }
        let desc = clean_opt(description);
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE room_types
                 SET code = ?1, name = ?2, description = ?3, max_adults = ?4, max_children = ?5, base_rate_minor = ?6
                 WHERE id = ?7;",
                params![code_u, clean_name, desc, max_adults, max_children, base_rate_minor, room_type_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room_type.update",
                "room_type",
                Some(room_type_id),
                &format!("Updated room type {code_u} — {clean_name}"),
                None,
            )?;
            Ok(())
        })?;
        self.list_room_types(token, Some(&prop_id))?
            .into_iter()
            .find(|rt| rt.id == room_type_id)
            .ok_or_else(|| AppError::NotFound("Updated room type".to_owned()))
    }

    /// Soft-deactivates a room type if no active physical rooms are assigned to it.
    ///
    /// # Errors
    /// Returns [`AppError::Conflict`] if active rooms still reference the room type.
    pub fn deactivate_room_type(&self, token: &str, room_type_id: &str) -> Result<(), AppError> {
        let (prop_id, name): (String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, name FROM room_types WHERE id = ?1;",
                params![room_type_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&prop_id))?;
        self.db.with_immediate_tx(|tx| {
            let active_rooms: i64 = tx.query_row(
                "SELECT COUNT(*) FROM rooms WHERE room_type_id = ?1 AND is_active = 1;",
                params![room_type_id],
                |r| r.get(0),
            )?;
            if active_rooms > 0 {
                return Err(staycore_db::DbError::Conflict(format!(
                    "Cannot delete '{name}' while {active_rooms} active room(s) still use it."
                )));
            }
            tx.execute(
                "UPDATE room_types SET is_active = 0 WHERE id = ?1;",
                params![room_type_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room_type.deactivate",
                "room_type",
                Some(room_type_id),
                &format!("Deactivated room type {name}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Lists room types optionally scoped to a single property.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_room_types(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<RoomTypeDto>, AppError> {
        let sess = self.require_permission(token, "room:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT rt.id, rt.property_id, rt.code, rt.name, rt.description,
                        rt.max_adults, rt.max_children, rt.base_rate_minor,
                        (SELECT COUNT(*) FROM rooms rm WHERE rm.room_type_id = rt.id AND rm.is_active = 1)
                 FROM room_types rt
                 WHERE rt.is_active = 1 AND (?1 IS NULL OR rt.property_id = ?1)
                 ORDER BY rt.name;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(RoomTypeDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        code: r.get(2)?,
                        name: r.get(3)?,
                        description: r.get(4)?,
                        max_adults: r.get(5)?,
                        max_children: r.get(6)?,
                        base_rate_minor: r.get(7)?,
                        rooms_count: r.get(8)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(list)
        })?;
        Ok(rows
            .into_iter()
            .filter(|rt| sess.all_properties_access || sess.property_ids.contains(&rt.property_id))
            .collect())
    }

    /// Creates a physical room inside a property.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or validation failure.
    pub fn create_room(
        &self,
        token: &str,
        property_id: &str,
        room_type_id: &str,
        room_number: &str,
        display_name: Option<&str>,
        base_rate_override_minor: Option<i64>,
    ) -> Result<RoomDto, AppError> {
        let actor = self.require_permission(token, "property:manage", Some(property_id))?;
        if room_number.trim().is_empty() {
            return Err(AppError::Validation("Room number is required".to_owned()));
        }
        let id = new_id();
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO rooms (id, property_id, room_type_id, room_number, display_name, base_rate_override_minor, operational_status, housekeeping_state, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'available', 'clean', ?7, ?7);",
                params![id, property_id, room_type_id, room_number.trim(), display_name, base_rate_override_minor, now],
            )?;
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "room.create",
                "room",
                Some(&id),
                &format!("Created room {}", room_number.trim()),
                None,
            )?;
            Ok(())
        })?;
        self.list_rooms(token, Some(property_id))?
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| AppError::NotFound("Created room".to_owned()))
    }

    /// Lists rooms scoped by RBAC & optional property filter.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_rooms(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<RoomDto>, AppError> {
        let sess = self.require_permission(token, "room:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT r.id, r.property_id, p.name, r.floor_id, f.label, r.room_type_id, rt.name,
                        r.room_number, r.display_name, COALESCE(r.base_rate_override_minor, rt.base_rate_minor),
                        r.bed_type, COALESCE(r.bed_count, 1), r.room_size_sqm,
                        COALESCE(r.smoking_policy, 'non_smoking'), r.view_type, r.amenities,
                        r.description, r.capacity_override,
                        r.operational_status, r.housekeeping_state, r.is_active
                 FROM rooms r
                 JOIN properties p ON p.id = r.property_id
                 LEFT JOIN floors f ON f.id = r.floor_id
                 JOIN room_types rt ON rt.id = r.room_type_id
                 WHERE r.is_active = 1 AND (?1 IS NULL OR r.property_id = ?1)
                 ORDER BY p.name, COALESCE(f.floor_number, 9999), r.room_number;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(RoomDto {
                        id: r.get(0)?,
                        property_id: r.get(1)?,
                        property_name: r.get(2)?,
                        floor_id: r.get(3)?,
                        floor_label: r.get(4)?,
                        room_type_id: r.get(5)?,
                        room_type_name: r.get(6)?,
                        room_number: r.get(7)?,
                        display_name: r.get(8)?,
                        effective_rate_minor: r.get(9)?,
                        bed_type: r.get(10)?,
                        bed_count: r.get(11)?,
                        room_size_sqm: r.get(12)?,
                        smoking_policy: r.get(13)?,
                        view_type: r.get(14)?,
                        amenities: r.get(15)?,
                        description: r.get(16)?,
                        capacity_override: r.get(17)?,
                        operational_status: r.get(18)?,
                        housekeeping_state: r.get(19)?,
                        is_active: r.get::<_, i64>(20)? == 1,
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

    /// Assigns (or unassigns) a room to a building floor.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or DB failure.
    pub fn assign_room_floor(
        &self,
        token: &str,
        room_id: &str,
        floor_id: Option<&str>,
    ) -> Result<(), AppError> {
        let (prop_id, room_no): (String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, room_number FROM rooms WHERE id = ?1;",
                params![room_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&prop_id))?;
        let fid = clean_opt(floor_id);
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            let mut bld_id: Option<String> = None;
            if let Some(ref f) = fid {
                let (fp, fb): (String, String) = tx.query_row(
                    "SELECT property_id, building_id FROM floors WHERE id = ?1;",
                    params![f],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                if fp != prop_id {
                    return Err(staycore_db::DbError::Conflict(
                        "Floor does not belong to the room's property".to_owned(),
                    ));
                }
                bld_id = Some(fb);
            }
            tx.execute(
                "UPDATE rooms SET floor_id = ?1, building_id = ?2, updated_at = ?3 WHERE id = ?4;",
                params![fid, bld_id, now, room_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room.assign_floor",
                "room",
                Some(room_id),
                &format!("Updated floor assignment for Room {room_no}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Updates a room's housekeeping state directly from the Room Status board.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or invalid state.
    pub fn update_room_housekeeping_state(
        &self,
        token: &str,
        room_id: &str,
        new_state: &str,
    ) -> Result<(), AppError> {
        let valid = matches!(
            new_state,
            "clean" | "dirty" | "cleaning_in_progress" | "inspection" | "ready"
        );
        if !valid {
            return Err(AppError::Validation(format!(
                "Invalid housekeeping state: {new_state}"
            )));
        }
        let (prop_id, room_no): (String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, room_number FROM rooms WHERE id = ?1;",
                params![room_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "room:status_update", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE rooms SET housekeeping_state = ?1, updated_at = ?2 WHERE id = ?3;",
                params![new_state, now, room_id],
            )?;
            let pretty_state = match new_state {
                "clean" => "Clean",
                "dirty" => "Dirty",
                "in_progress" => "In Progress",
                "inspection" => "Inspection",
                "ready" => "Ready",
                other => other,
            };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room.housekeeping_update",
                "room",
                Some(room_id),
                &format!("Room {room_no} housekeeping set to {pretty_state}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Updates a room's details (number, type, display name, optional rate override).
    ///
    /// Existing reservations remain unaffected because their prices are frozen in
    /// `reservation_rate_snapshots`.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, cross-property mismatch, or duplicate number.
    #[allow(clippy::too_many_arguments)]
    pub fn update_room(
        &self,
        token: &str,
        room_id: &str,
        room_type_id: &str,
        room_number: &str,
        display_name: Option<&str>,
        base_rate_override_minor: Option<i64>,
    ) -> Result<RoomDto, AppError> {
        let num = room_number.trim();
        if num.is_empty() {
            return Err(AppError::Validation("Room number is required".to_owned()));
        }
        if base_rate_override_minor.is_some_and(|r| r < 0) {
            return Err(AppError::Validation(
                "Rate override cannot be negative".to_owned(),
            ));
        }
        let prop_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM rooms WHERE id = ?1;",
                params![room_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        let clean_display = display_name.map(str::trim).filter(|s| !s.is_empty());
        self.db.with_immediate_tx(|tx| {
            let rt_prop: String = tx.query_row(
                "SELECT property_id FROM room_types WHERE id = ?1;",
                params![room_type_id],
                |r| r.get(0),
            )?;
            if rt_prop != prop_id {
                return Err(staycore_db::DbError::Conflict(
                    "Room type does not belong to the room's property".to_owned(),
                ));
            }
            tx.execute(
                "UPDATE rooms
                 SET room_type_id = ?1, room_number = ?2, display_name = ?3,
                     base_rate_override_minor = ?4, updated_at = ?5
                 WHERE id = ?6;",
                params![
                    room_type_id,
                    num,
                    clean_display,
                    base_rate_override_minor,
                    now,
                    room_id
                ],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room.update",
                "room",
                Some(room_id),
                &format!("Updated room {num}"),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Application,
            &format!("Room updated room_id={room_id} property_id={prop_id}"),
        );
        self.list_rooms(token, Some(&prop_id))?
            .into_iter()
            .find(|r| r.id == room_id)
            .ok_or_else(|| AppError::NotFound("Updated room".to_owned()))
    }

    /// Updates full room details including bed type, count, size, view, smoking policy,
    /// floor assignment, capacity override, amenities, and description.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, validation, cross-property mismatch, or duplicate number.
    pub fn update_room_details(
        &self,
        token: &str,
        room_id: &str,
        input: RoomDetailsInput,
    ) -> Result<RoomDto, AppError> {
        let num = input.room_number.trim();
        if num.is_empty() {
            return Err(AppError::Validation("Room number is required".to_owned()));
        }
        if input.base_rate_override_minor.is_some_and(|r| r < 0) {
            return Err(AppError::Validation(
                "Rate override cannot be negative".to_owned(),
            ));
        }
        if input.capacity_override.is_some_and(|c| c < 1) {
            return Err(AppError::Validation(
                "Max guests must be at least 1".to_owned(),
            ));
        }
        if input.room_size_sqm.is_some_and(|s| s < 1) {
            return Err(AppError::Validation(
                "Room size must be positive".to_owned(),
            ));
        }
        let prop_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM rooms WHERE id = ?1;",
                params![room_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        let smoking = match input.smoking_policy.trim() {
            "smoking" | "outdoor_only" => input.smoking_policy.trim(),
            _ => "non_smoking",
        };
        let bed_count = input.bed_count.max(1);
        let fid = clean_opt(input.floor_id.as_deref());

        self.db.with_immediate_tx(|tx| {
            let rt_prop: String = tx.query_row(
                "SELECT property_id FROM room_types WHERE id = ?1;",
                params![input.room_type_id],
                |r| r.get(0),
            )?;
            if rt_prop != prop_id {
                return Err(staycore_db::DbError::Conflict(
                    "Room type does not belong to the room's property".to_owned(),
                ));
            }
            let mut bld_id: Option<String> = None;
            if let Some(ref f) = fid {
                let (fp, fb): (String, String) = tx.query_row(
                    "SELECT property_id, building_id FROM floors WHERE id = ?1;",
                    params![f],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                if fp != prop_id {
                    return Err(staycore_db::DbError::Conflict(
                        "Floor does not belong to the room's property".to_owned(),
                    ));
                }
                bld_id = Some(fb);
            }
            tx.execute(
                "UPDATE rooms
                 SET room_type_id = ?1, room_number = ?2, display_name = ?3,
                     floor_id = ?4, building_id = ?5, base_rate_override_minor = ?6,
                     capacity_override = ?7, bed_type = ?8, bed_count = ?9,
                     room_size_sqm = ?10, smoking_policy = ?11, view_type = ?12,
                     amenities = ?13, description = ?14, updated_at = ?15
                 WHERE id = ?16;",
                params![
                    input.room_type_id,
                    num,
                    clean_opt(input.display_name.as_deref()),
                    fid,
                    bld_id,
                    input.base_rate_override_minor,
                    input.capacity_override,
                    clean_opt(input.bed_type.as_deref()),
                    bed_count,
                    input.room_size_sqm,
                    smoking,
                    clean_opt(input.view_type.as_deref()),
                    clean_opt(input.amenities.as_deref()),
                    clean_opt(input.description.as_deref()),
                    now,
                    room_id
                ],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room.update",
                "room",
                Some(room_id),
                &format!("Updated room {num} details"),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Application,
            &format!("Room updated room_id={room_id} property_id={prop_id}"),
        );
        self.list_rooms(token, Some(&prop_id))?
            .into_iter()
            .find(|r| r.id == room_id)
            .ok_or_else(|| AppError::NotFound("Updated room".to_owned()))
    }

    /// Soft-deactivates a room (`is_active = 0`) if it has no active or checked-in reservations.
    ///
    /// # Errors
    /// Returns [`AppError::Conflict`] if the room currently has active/checked-in bookings.
    pub fn deactivate_room(&self, token: &str, room_id: &str) -> Result<(), AppError> {
        let (prop_id, room_no): (String, String) = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id, room_number FROM rooms WHERE id = ?1;",
                params![room_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "property:manage", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            let active_cnt: i64 = tx.query_row(
                "SELECT COUNT(*) FROM reservation_rooms WHERE room_id = ?1 AND segment_status IN ('active', 'checked_in');",
                params![room_id],
                |r| r.get(0),
            )?;
            if active_cnt > 0 {
                return Err(staycore_db::DbError::Conflict(format!(
                    "Room {room_no} has active or checked-in bookings and cannot be deleted."
                )));
            }
            tx.execute(
                "UPDATE rooms SET is_active = 0, updated_at = ?1 WHERE id = ?2;",
                params![now, room_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room.deactivate",
                "room",
                Some(room_id),
                &format!("Deactivated room {room_no}"),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Application,
            &format!("Room deactivated room_id={room_id}"),
        );
        Ok(())
    }

    /// Updates a room's operational status independently of future reservations.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission, invalid status, or not found.
    pub fn update_room_status(
        &self,
        token: &str,
        room_id: &str,
        new_status: &str,
    ) -> Result<(), AppError> {
        let Some(status) = RoomStatus::parse(new_status) else {
            return Err(AppError::Validation(format!(
                "Invalid room status: {new_status}"
            )));
        };
        let prop_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM rooms WHERE id = ?1;",
                params![room_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "room:status_update", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE rooms SET operational_status = ?1, updated_at = ?2 WHERE id = ?3;",
                params![status.as_str(), now, room_id],
            )?;
            let pretty_status = match status.as_str() {
                "available" => "Available",
                "occupied" => "Occupied",
                "reserved" => "Reserved",
                "cleaning" => "Cleaning",
                "maintenance" => "Maintenance",
                "out_of_service" => "Out of Service",
                other => other,
            };
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "room.status_update",
                "room",
                Some(room_id),
                &format!("Room status set to {pretty_status}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Creates a unique guest profile (encrypting optional ID/passport number & storing only `last4` plaintext).
    ///
    /// # Errors
    /// Returns [`AppError`] on validation or permission failure.
    #[allow(clippy::too_many_arguments)]
    pub fn create_guest(
        &self,
        token: &str,
        full_name: &str,
        phone: Option<&str>,
        email: Option<&str>,
        nationality_code: Option<&str>,
        category: &str,
        id_doc_type: Option<&str>,
        id_doc_number: Option<&str>,
        notes: Option<&str>,
    ) -> Result<GuestDto, AppError> {
        self.create_guest_full(
            token,
            GuestInput {
                full_name: full_name.to_owned(),
                phone: phone.map(ToOwned::to_owned),
                email: email.map(ToOwned::to_owned),
                nationality_code: nationality_code.map(ToOwned::to_owned),
                category: category.to_owned(),
                id_doc_type: id_doc_type.map(ToOwned::to_owned),
                id_doc_number: id_doc_number.map(ToOwned::to_owned),
                notes: notes.map(ToOwned::to_owned),
                ..GuestInput::default()
            },
        )
    }

    /// Creates a full guest registration card profile with encrypted ID/passport storage.
    ///
    /// # Errors
    /// Returns [`AppError`] on validation or permission failure.
    pub fn create_guest_full(&self, token: &str, input: GuestInput) -> Result<GuestDto, AppError> {
        let actor = self.require_permission(token, "guest:manage", None)?;
        let clean_name = input.full_name.trim();
        if clean_name.is_empty() {
            return Err(AppError::Validation(
                "Guest full name is required".to_owned(),
            ));
        }
        let dob_opt = clean_opt(input.date_of_birth.as_deref());
        if let Some(d) = dob_opt.as_deref() {
            validate_iso_date(d)?;
        }
        let category = match input.category.trim() {
            "returning" | "vip" | "corporate" | "group" => input.category.trim(),
            _ => "regular",
        };
        let norm_name = clean_name.to_ascii_lowercase();
        let raw_doc = clean_opt(input.id_doc_number.as_deref());
        let doc_type_opt: Option<String> = match (raw_doc.as_deref(), clean_opt(input.id_doc_type.as_deref())) {
            (None, _) => None,
            (Some(_), Some(t)) if matches!(t.as_str(), "ic" | "passport" | "driving_license" | "other") => {
                Some(t)
            }
            (Some(_), _) => Some("other".to_owned()),
        };
        let (doc_last4, doc_enc, doc_nonce, doc_hmac) = match raw_doc.as_deref() {
            Some(raw) => {
                let last4 = raw
                    .chars()
                    .rev()
                    .take(4)
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect::<String>();
                let mut nonce = [0u8; 12];
                fill_random_bytes(&mut nonce)?;
                let ct =
                    aes256_gcm_encrypt(self.hmac_key(), &nonce, b"GUEST_ID_DOC", raw.as_bytes())?;
                let blind = hmac_sha256_hex(self.hmac_key(), raw.to_ascii_uppercase().as_bytes())?;
                (Some(last4), Some(ct), Some(nonce.to_vec()), Some(blind))
            }
            None => (None, None, None, None),
        };
        let id = new_id();
        let now = now_utc_rfc3339();
        let guest_code = format!("GST-{}", &id[..8].to_ascii_uppercase());
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "INSERT INTO guests (
                    id, guest_code, salutation, full_name, normalized_name, gender, date_of_birth,
                    phone, alt_phone, email, company_name, address, city, state, postal_code, country_code,
                    nationality_code, category, emergency_contact_name, emergency_contact_phone,
                    vehicle_plate_no, room_preference, notes,
                    id_doc_type, id_doc_last4, id_doc_number_enc, id_doc_nonce, id_doc_lookup_hmac,
                    created_at, updated_at
                 )
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?29);",
                params![
                    id,
                    guest_code,
                    clean_opt(input.salutation.as_deref()),
                    clean_name,
                    norm_name,
                    clean_opt(input.gender.as_deref()),
                    dob_opt,
                    clean_opt(input.phone.as_deref()),
                    clean_opt(input.alt_phone.as_deref()),
                    clean_opt(input.email.as_deref()),
                    clean_opt(input.company_name.as_deref()),
                    clean_opt(input.address.as_deref()),
                    clean_opt(input.city.as_deref()),
                    clean_opt(input.state.as_deref()),
                    clean_opt(input.postal_code.as_deref()),
                    clean_opt(input.country_code.as_deref()),
                    clean_opt(input.nationality_code.as_deref()),
                    category,
                    clean_opt(input.emergency_contact_name.as_deref()),
                    clean_opt(input.emergency_contact_phone.as_deref()),
                    clean_opt(input.vehicle_plate_no.as_deref()),
                    clean_opt(input.room_preference.as_deref()),
                    clean_opt(input.notes.as_deref()),
                    doc_type_opt,
                    doc_last4,
                    doc_enc,
                    doc_nonce,
                    doc_hmac,
                    now
                ],
            )?;
            record_audit(
                tx,
                None,
                Some(&actor.user_id),
                "guest.create",
                "guest",
                Some(&id),
                &format!("Added guest profile: {clean_name}"),
                None,
            )?;
            Ok(())
        })?;
        // Never log raw IC/passport number!
        self.logger
            .info(LogCategory::Guest, &format!("Guest created guest_id={id}"));
        self.list_guests(token, Some(&guest_code))?
            .into_iter()
            .find(|g| g.id == id)
            .ok_or_else(|| AppError::NotFound("Created guest".to_owned()))
    }

    /// Updates an existing guest registration card profile.
    /// If `id_doc_number` is empty, the previously encrypted ID/passport number is preserved.
    ///
    /// # Errors
    /// Returns [`AppError`] on validation, permission, or DB failure.
    pub fn update_guest(
        &self,
        token: &str,
        guest_id: &str,
        input: GuestInput,
    ) -> Result<GuestDto, AppError> {
        let actor = self.require_permission(token, "guest:manage", None)?;
        let clean_name = input.full_name.trim();
        if clean_name.is_empty() {
            return Err(AppError::Validation(
                "Guest full name is required".to_owned(),
            ));
        }
        let dob_opt = clean_opt(input.date_of_birth.as_deref());
        if let Some(d) = dob_opt.as_deref() {
            validate_iso_date(d)?;
        }
        let category = match input.category.trim() {
            "returning" | "vip" | "corporate" | "group" => input.category.trim(),
            _ => "regular",
        };
        let norm_name = clean_name.to_ascii_lowercase();
        let raw_doc = clean_opt(input.id_doc_number.as_deref());
        let doc_update: Option<(String, String, Vec<u8>, Vec<u8>, String)> =
            match raw_doc.as_deref() {
                Some(raw) => {
                    let doc_type = match clean_opt(input.id_doc_type.as_deref()).as_deref() {
                        Some(t @ ("ic" | "passport" | "driving_license" | "other")) => t.to_owned(),
                        _ => "other".to_owned(),
                    };
                    let last4 = raw
                        .chars()
                        .rev()
                        .take(4)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>();
                    let mut nonce = [0u8; 12];
                    fill_random_bytes(&mut nonce)?;
                    let ct = aes256_gcm_encrypt(
                        self.hmac_key(),
                        &nonce,
                        b"GUEST_ID_DOC",
                        raw.as_bytes(),
                    )?;
                    let blind =
                        hmac_sha256_hex(self.hmac_key(), raw.to_ascii_uppercase().as_bytes())?;
                    Some((doc_type, last4, ct, nonce.to_vec(), blind))
                }
                None => None,
            };
        let now = now_utc_rfc3339();

        self.db.with_immediate_tx(|tx| {
            let changed = tx.execute(
                "UPDATE guests SET
                    salutation = ?2, full_name = ?3, normalized_name = ?4, gender = ?5, date_of_birth = ?6,
                    phone = ?7, alt_phone = ?8, email = ?9, company_name = ?10, address = ?11, city = ?12,
                    state = ?13, postal_code = ?14, country_code = ?15, nationality_code = ?16,
                    category = ?17, emergency_contact_name = ?18, emergency_contact_phone = ?19,
                    vehicle_plate_no = ?20, room_preference = ?21, notes = ?22, updated_at = ?23
                 WHERE id = ?1;",
                params![
                    guest_id,
                    clean_opt(input.salutation.as_deref()),
                    clean_name,
                    norm_name,
                    clean_opt(input.gender.as_deref()),
                    dob_opt,
                    clean_opt(input.phone.as_deref()),
                    clean_opt(input.alt_phone.as_deref()),
                    clean_opt(input.email.as_deref()),
                    clean_opt(input.company_name.as_deref()),
                    clean_opt(input.address.as_deref()),
                    clean_opt(input.city.as_deref()),
                    clean_opt(input.state.as_deref()),
                    clean_opt(input.postal_code.as_deref()),
                    clean_opt(input.country_code.as_deref()),
                    clean_opt(input.nationality_code.as_deref()),
                    category,
                    clean_opt(input.emergency_contact_name.as_deref()),
                    clean_opt(input.emergency_contact_phone.as_deref()),
                    clean_opt(input.vehicle_plate_no.as_deref()),
                    clean_opt(input.room_preference.as_deref()),
                    clean_opt(input.notes.as_deref()),
                    now
                ],
            )?;
            if changed == 0 {
                return Err(staycore_db::DbError::Conflict("Guest not found".to_owned()));
            }
            if let Some((doc_type, last4, ct, nonce, blind)) = doc_update {
                tx.execute(
                    "UPDATE guests SET id_doc_type = ?2, id_doc_last4 = ?3, id_doc_number_enc = ?4, id_doc_nonce = ?5, id_doc_lookup_hmac = ?6, updated_at = ?7 WHERE id = ?1;",
                    params![guest_id, doc_type, last4, ct, nonce, blind, now],
                )?;
            }
            record_audit(
                tx,
                None,
                Some(&actor.user_id),
                "guest.update",
                "guest",
                Some(guest_id),
                &format!("Updated guest profile: {clean_name}"),
                None,
            )?;
            Ok(())
        })?;
        self.list_guests(token, None)?
            .into_iter()
            .find(|g| g.id == guest_id)
            .ok_or_else(|| AppError::NotFound("Updated guest".to_owned()))
    }

    /// Searches and lists guests with IC/passport masked.
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_guests(&self, token: &str, query: Option<&str>) -> Result<Vec<GuestDto>, AppError> {
        self.require_permission(token, "guest:read", None)?;
        let pattern = query
            .map(|q| format!("%{}%", q.trim().to_ascii_lowercase()))
            .filter(|p| p != "%%");
        Ok(self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT g.id, g.guest_code, g.salutation, g.full_name, g.gender, g.date_of_birth,
                        g.phone, g.alt_phone, g.email, g.company_name, g.address, g.city, g.state,
                        g.postal_code, g.country_code, g.nationality_code, g.category,
                        g.id_doc_type, g.id_doc_last4, g.emergency_contact_name,
                        g.emergency_contact_phone, g.vehicle_plate_no, g.room_preference, g.notes,
                        (SELECT COUNT(*) FROM reservations r WHERE r.primary_guest_id = g.id)
                 FROM guests g
                 WHERE g.is_archived = 0
                   AND (?1 IS NULL
                        OR g.normalized_name LIKE ?1
                        OR LOWER(COALESCE(g.phone, '')) LIKE ?1
                        OR LOWER(COALESCE(g.email, '')) LIKE ?1
                        OR LOWER(COALESCE(g.company_name, '')) LIKE ?1
                        OR LOWER(COALESCE(g.vehicle_plate_no, '')) LIKE ?1
                        OR LOWER(g.guest_code) LIKE ?1)
                 ORDER BY g.full_name
                 LIMIT 200;",
            )?;
            let rows = stmt
                .query_map(params![pattern], |r| {
                    let last4: Option<String> = r.get(18)?;
                    Ok(GuestDto {
                        id: r.get(0)?,
                        guest_code: r.get(1)?,
                        salutation: r.get(2)?,
                        full_name: r.get(3)?,
                        gender: r.get(4)?,
                        date_of_birth: r.get(5)?,
                        phone: r.get(6)?,
                        alt_phone: r.get(7)?,
                        email: r.get(8)?,
                        company_name: r.get(9)?,
                        address: r.get(10)?,
                        city: r.get(11)?,
                        state: r.get(12)?,
                        postal_code: r.get(13)?,
                        country_code: r.get(14)?,
                        nationality_code: r.get(15)?,
                        category: r.get(16)?,
                        id_doc_type: r.get(17)?,
                        id_doc_masked: last4.map(|l| mask_document_number(&format!("XXXX{l}"))),
                        emergency_contact_name: r.get(19)?,
                        emergency_contact_phone: r.get(20)?,
                        vehicle_plate_no: r.get(21)?,
                        room_preference: r.get(22)?,
                        notes: r.get(23)?,
                        reservations_count: r.get(24)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?)
    }

    /// Creates a reservation inside an immediate transaction with anti-overlap enforcement
    /// and frozen nightly rate snapshots.
    ///
    /// # Errors
    /// Returns [`AppError::Conflict`] if the room is already booked for overlapping dates.
    #[allow(clippy::too_many_arguments)]
    pub fn create_reservation(
        &self,
        token: &str,
        property_id: &str,
        guest_id: &str,
        room_id: &str,
        check_in_date: &str,
        check_out_date: &str,
        adults_count: i64,
        children_count: i64,
        source: &str,
        notes: Option<&str>,
    ) -> Result<ReservationDto, AppError> {
        self.create_reservation_full(
            token,
            ReservationInput {
                property_id: property_id.to_owned(),
                guest_id: guest_id.to_owned(),
                room_id: room_id.to_owned(),
                check_in_date: check_in_date.to_owned(),
                check_out_date: check_out_date.to_owned(),
                adults_count,
                children_count,
                source: source.to_owned(),
                initial_status: "confirmed".to_owned(),
                group_name: None,
                nightly_rate_override_minor: None,
                nightly_discount_minor: 0,
                special_requests: None,
                notes: notes.map(ToOwned::to_owned),
            },
        )
    }

    /// Creates a reservation with full booking details (status, group/company name,
    /// optional rate override & nightly discount, special requests, and notes).
    ///
    /// # Errors
    /// Returns [`AppError::Conflict`] if the room is already booked for overlapping dates.
    pub fn create_reservation_full(
        &self,
        token: &str,
        input: ReservationInput,
    ) -> Result<ReservationDto, AppError> {
        let property_id = input.property_id.trim();
        let guest_id = input.guest_id.trim();
        let room_id = input.room_id.trim();
        let check_in_date = input.check_in_date.trim();
        let check_out_date = input.check_out_date.trim();
        let adults_count = input.adults_count;
        let children_count = input.children_count;
        let actor = self.require_permission(token, "reservation:manage", Some(property_id))?;
        validate_stay_range(check_in_date, check_out_date)?;
        if adults_count < 1 || children_count < 0 {
            return Err(AppError::Validation("Invalid guest count".to_owned()));
        }
        if input.nightly_discount_minor < 0 {
            return Err(AppError::Validation(
                "Discount cannot be negative".to_owned(),
            ));
        }
        if let Some(ov) = input.nightly_rate_override_minor {
            if ov < 0 {
                return Err(AppError::Validation(
                    "Nightly rate cannot be negative".to_owned(),
                ));
            }
        }
        let source = match input.source.trim() {
            "phone" | "direct" | "corporate" | "group" | "other" => input.source.trim(),
            _ => "walk_in",
        };
        let status = match input.initial_status.trim() {
            "pending" | "waitlist" => input.initial_status.trim(),
            _ => "confirmed",
        };
        let dates = enumerate_stay_nights(check_in_date, check_out_date)?;
        let res_id = new_id();
        let seg_id = new_id();
        let now = now_utc_rfc3339();
        let year = &check_in_date[0..4];

        self.db.with_immediate_tx(|tx| {
            let (prefix, currency): (String, String) = tx.query_row(
                "SELECT reservation_prefix, currency_code FROM properties WHERE id = ?1;",
                params![property_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let (room_prop, room_type_id, base_nightly_rate): (String, String, i64) = tx.query_row(
                "SELECT r.property_id, r.room_type_id, COALESCE(r.base_rate_override_minor, rt.base_rate_minor)
                 FROM rooms r JOIN room_types rt ON rt.id = r.room_type_id
                 WHERE r.id = ?1;",
                params![room_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            if room_prop != property_id {
                return Err(staycore_db::DbError::Conflict(
                    "Room does not belong to the selected property".to_owned(),
                ));
            }
            let effective_rate = input.nightly_rate_override_minor.unwrap_or(base_nightly_rate);
            let effective_discount = input.nightly_discount_minor.min(effective_rate);
            let rate_label = if input.nightly_rate_override_minor.is_some() {
                "Custom Rate"
            } else {
                "Base Rate"
            };
            let res_no = next_document_number(tx, property_id, "reservation", &prefix, year)?;
            tx.execute(
                "INSERT INTO reservations (id, property_id, reservation_no, primary_guest_id, source, group_name, status, check_in_date, check_out_date, adults_count, children_count, currency_code, notes, special_requests, created_by, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16);",
                params![
                    res_id,
                    property_id,
                    res_no,
                    guest_id,
                    source,
                    clean_opt(input.group_name.as_deref()),
                    status,
                    check_in_date,
                    check_out_date,
                    adults_count,
                    children_count,
                    currency,
                    clean_opt(input.notes.as_deref()),
                    clean_opt(input.special_requests.as_deref()),
                    actor.user_id,
                    now
                ],
            )?;
            tx.execute(
                "INSERT INTO reservation_rooms (id, property_id, reservation_id, room_id, room_type_id, check_in_date, check_out_date, segment_status, adults_count, children_count, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'active', ?8, ?9, ?10, ?10);",
                params![seg_id, property_id, res_id, room_id, room_type_id, check_in_date, check_out_date, adults_count, children_count, now],
            )?;
            tx.execute(
                "INSERT INTO reservation_guests (id, reservation_id, reservation_room_id, guest_id, is_primary)
                 VALUES (?1, ?2, ?3, ?4, 1);",
                params![new_id(), res_id, seg_id, guest_id],
            )?;
            // Freeze nightly price snapshot
            for night in &dates {
                tx.execute(
                    "INSERT INTO reservation_rate_snapshots (id, reservation_room_id, stay_date, rate_plan_name_snapshot, nightly_rate_minor, discount_minor, currency_code)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7);",
                    params![new_id(), seg_id, night, rate_label, effective_rate, effective_discount, currency],
                )?;
            }
            record_audit(
                tx,
                Some(property_id),
                Some(&actor.user_id),
                "reservation.create",
                "reservation",
                Some(&res_id),
                &format!("Created reservation {res_no} ({check_in_date} → {check_out_date})"),
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Reservation,
            &format!("Reservation created reservation_id={res_id} property_id={property_id}"),
        );
        self.list_reservations(token, Some(property_id))?
            .into_iter()
            .find(|r| r.segment_id == seg_id)
            .ok_or_else(|| AppError::NotFound("Created reservation".to_owned()))
    }

    /// Lists reservation segments (used for Reservations table & Room Timeline Calendar).
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn list_reservations(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<Vec<ReservationDto>, AppError> {
        let sess = self.require_permission(token, "reservation:read", property_id)?;
        let rows = self.db.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT r.id, rr.id, r.property_id, p.name, r.reservation_no,
                        r.primary_guest_id, g.full_name, rr.room_id, rm.room_number,
                        rt.name, r.status, rr.segment_status, rr.check_in_date,
                        rr.check_out_date, r.currency_code,
                        COALESCE((SELECT SUM(s.nightly_rate_minor - s.discount_minor) FROM reservation_rate_snapshots s WHERE s.reservation_room_id = rr.id), 0),
                        r.notes
                 FROM reservation_rooms rr
                 JOIN reservations r ON r.id = rr.reservation_id
                 JOIN properties p ON p.id = r.property_id
                 JOIN guests g ON g.id = r.primary_guest_id
                 JOIN rooms rm ON rm.id = rr.room_id
                 JOIN room_types rt ON rt.id = rr.room_type_id
                 WHERE (?1 IS NULL OR r.property_id = ?1)
                 ORDER BY rr.check_in_date DESC, rm.room_number;",
            )?;
            let list = stmt
                .query_map(params![property_id], |r| {
                    Ok(ReservationDto {
                        id: r.get(0)?,
                        segment_id: r.get(1)?,
                        property_id: r.get(2)?,
                        property_name: r.get(3)?,
                        reservation_no: r.get(4)?,
                        primary_guest_id: r.get(5)?,
                        guest_name: r.get(6)?,
                        room_id: r.get(7)?,
                        room_number: r.get(8)?,
                        room_type_name: r.get(9)?,
                        status: r.get(10)?,
                        segment_status: r.get(11)?,
                        check_in_date: r.get(12)?,
                        check_out_date: r.get(13)?,
                        currency_code: r.get(14)?,
                        total_room_charge_minor: r.get(15)?,
                        notes: r.get(16)?,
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

    /// Cancels a reservation and releases room availability.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or state failure.
    pub fn cancel_reservation(
        &self,
        token: &str,
        reservation_id: &str,
        reason: &str,
    ) -> Result<(), AppError> {
        let prop_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM reservations WHERE id = ?1;",
                params![reservation_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "reservation:manage", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            let status: String = tx.query_row(
                "SELECT status FROM reservations WHERE id = ?1;",
                params![reservation_id],
                |r| r.get(0),
            )?;
            if matches!(status.as_str(), "checked_in" | "completed" | "cancelled") {
                return Err(staycore_db::DbError::Conflict(format!(
                    "Cannot cancel reservation in status '{status}'"
                )));
            }
            tx.execute(
                "UPDATE reservations SET status = 'cancelled', cancel_reason = ?1, cancelled_at = ?2, cancelled_by = ?3, updated_at = ?2 WHERE id = ?4;",
                params![reason.trim(), now, actor.user_id, reservation_id],
            )?;
            tx.execute(
                "UPDATE reservation_rooms SET segment_status = 'cancelled', updated_at = ?1 WHERE reservation_id = ?2 AND segment_status = 'active';",
                params![now, reservation_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "reservation.cancel",
                "reservation",
                Some(reservation_id),
                "Reservation cancelled",
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Reservation,
            &format!("Reservation cancelled reservation_id={reservation_id}"),
        );
        Ok(())
    }

    /// Reschedules or moves a reservation segment after anti-overlap validation (used by Calendar drag-and-drop).
    ///
    /// # Errors
    /// Returns [`AppError::Conflict`] if target room/date range overlaps an existing active booking.
    pub fn reschedule_segment(
        &self,
        token: &str,
        segment_id: &str,
        new_room_id: &str,
        new_check_in: &str,
        new_check_out: &str,
    ) -> Result<(), AppError> {
        validate_stay_range(new_check_in, new_check_out)?;
        let prop_id: String = self.db.with_conn(|c| {
            c.query_row(
                "SELECT property_id FROM reservation_rooms WHERE id = ?1;",
                params![segment_id],
                |r| r.get(0),
            )
            .map_err(Into::into)
        })?;
        let actor = self.require_permission(token, "reservation:manage", Some(&prop_id))?;
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            let res_id: String = tx.query_row(
                "SELECT reservation_id FROM reservation_rooms WHERE id = ?1;",
                params![segment_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "UPDATE reservation_rooms SET room_id = ?1, check_in_date = ?2, check_out_date = ?3, updated_at = ?4 WHERE id = ?5;",
                params![new_room_id, new_check_in, new_check_out, now, segment_id],
            )?;
            tx.execute(
                "UPDATE reservations SET check_in_date = ?1, check_out_date = ?2, updated_at = ?3 WHERE id = ?4;",
                params![new_check_in, new_check_out, now, res_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "reservation.reschedule",
                "reservation",
                Some(&res_id),
                &format!("Rescheduled to {new_check_in} -> {new_check_out}"),
                None,
            )?;
            Ok(())
        })?;
        Ok(())
    }

    /// Front Desk Check-In: transitions reservation -> `checked_in`, room -> `occupied`, creates `stays` row.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or invalid state.
    pub fn check_in(
        &self,
        token: &str,
        segment_id: &str,
        key_card_ref: Option<&str>,
    ) -> Result<(), AppError> {
        let (prop_id, res_id, room_id, seg_status): (String, String, String, String) =
            self.db.with_conn(|c| {
                c.query_row(
                    "SELECT property_id, reservation_id, room_id, segment_status FROM reservation_rooms WHERE id = ?1;",
                    params![segment_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .map_err(Into::into)
            })?;
        let actor = self.require_permission(token, "frontdesk:operate", Some(&prop_id))?;
        if seg_status != "active" {
            return Err(AppError::Conflict(format!(
                "Cannot check in segment in status '{seg_status}'"
            )));
        }
        let now = now_utc_rfc3339();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE reservation_rooms SET segment_status = 'checked_in', updated_at = ?1 WHERE id = ?2;",
                params![now, segment_id],
            )?;
            tx.execute(
                "UPDATE reservations SET status = 'checked_in', updated_at = ?1 WHERE id = ?2;",
                params![now, res_id],
            )?;
            tx.execute(
                "UPDATE rooms SET operational_status = 'occupied', updated_at = ?1 WHERE id = ?2;",
                params![now, room_id],
            )?;
            tx.execute(
                "INSERT INTO stays (id, property_id, reservation_room_id, actual_check_in_at, key_card_ref, checked_in_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6);",
                params![new_id(), prop_id, segment_id, now, key_card_ref, actor.user_id],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "frontdesk.check_in",
                "reservation",
                Some(&res_id),
                "Guest checked in",
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Reservation,
            &format!("Check-in reservation_id={res_id} room_id={room_id}"),
        );
        Ok(())
    }

    /// Front Desk Check-Out: transitions reservation -> `completed`, room -> `cleaning`,
    /// automatically opens a Housekeeping task.
    ///
    /// # Errors
    /// Returns [`AppError`] on permission or invalid state.
    pub fn check_out(&self, token: &str, segment_id: &str) -> Result<(), AppError> {
        let (prop_id, res_id, room_id, seg_status): (String, String, String, String) =
            self.db.with_conn(|c| {
                c.query_row(
                    "SELECT property_id, reservation_id, room_id, segment_status FROM reservation_rooms WHERE id = ?1;",
                    params![segment_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .map_err(Into::into)
            })?;
        let actor = self.require_permission(token, "frontdesk:operate", Some(&prop_id))?;
        if seg_status != "checked_in" {
            return Err(AppError::Conflict(format!(
                "Cannot check out segment in status '{seg_status}'"
            )));
        }
        let now = now_utc_rfc3339();
        let today = Self::today_local();
        self.db.with_immediate_tx(|tx| {
            tx.execute(
                "UPDATE reservation_rooms SET segment_status = 'checked_out', updated_at = ?1 WHERE id = ?2;",
                params![now, segment_id],
            )?;
            tx.execute(
                "UPDATE stays SET actual_check_out_at = ?1, key_returned_at = ?1, checked_out_by = ?2 WHERE reservation_room_id = ?3;",
                params![now, actor.user_id, segment_id],
            )?;
            let remaining: i64 = tx.query_row(
                "SELECT COUNT(*) FROM reservation_rooms WHERE reservation_id = ?1 AND segment_status IN ('active', 'checked_in');",
                params![res_id],
                |r| r.get(0),
            )?;
            if remaining == 0 {
                tx.execute(
                    "UPDATE reservations SET status = 'completed', updated_at = ?1 WHERE id = ?2;",
                    params![now, res_id],
                )?;
            }
            tx.execute(
                "UPDATE rooms SET operational_status = 'cleaning', housekeeping_state = 'dirty', updated_at = ?1 WHERE id = ?2;",
                params![now, room_id],
            )?;
            tx.execute(
                "INSERT INTO housekeeping_tasks (id, property_id, room_id, task_date, task_type, status, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'checkout_clean', 'pending', 'Auto-created on check-out', ?5, ?5);",
                params![new_id(), prop_id, room_id, today, now],
            )?;
            record_audit(
                tx,
                Some(&prop_id),
                Some(&actor.user_id),
                "frontdesk.check_out",
                "reservation",
                Some(&res_id),
                "Guest checked out; room set to cleaning",
                None,
            )?;
            Ok(())
        })?;
        self.logger.info(
            LogCategory::Reservation,
            &format!("Check-out reservation_id={res_id} room_id={room_id}"),
        );
        Ok(())
    }

    /// Computes live Dashboard summary (distinguishing billed revenue, cash received, and outstanding balance).
    ///
    /// # Errors
    /// Returns [`AppError`] on auth or DB failure.
    pub fn dashboard_summary(
        &self,
        token: &str,
        property_id: Option<&str>,
    ) -> Result<DashboardSummaryDto, AppError> {
        let sess = self.require_permission(token, "room:read", property_id)?;
        let today = Self::today_local();
        let month_prefix = format!("{}%", &today[0..7]);
        let allowed_props: Option<Vec<String>> = if sess.all_properties_access {
            None
        } else {
            Some(sess.property_ids.iter().cloned().collect())
        };

        self.db
            .with_conn(|c| {
                let currency_code = match property_id {
                    Some(pid) => c
                        .query_row(
                            "SELECT currency_code FROM properties WHERE id = ?1;",
                            params![pid],
                            |r| r.get::<_, String>(0),
                        )
                        .optional()?
                        .unwrap_or_else(|| "MYR".to_owned()),
                    None => {
                        let cnt: i64 = c.query_row(
                            "SELECT COUNT(DISTINCT currency_code) FROM properties WHERE is_active = 1;",
                            [],
                            |r| r.get(0),
                        )?;
                        if cnt <= 1 {
                            c.query_row(
                                "SELECT currency_code FROM properties WHERE is_active = 1 LIMIT 1;",
                                [],
                                |r| r.get::<_, String>(0),
                            )
                            .optional()?
                            .unwrap_or_else(|| "MYR".to_owned())
                        } else {
                            "MIXED".to_owned()
                        }
                    }
                };

                let mut available_rooms = 0i64;
                let mut reserved_rooms = 0i64;
                let mut occupied_rooms = 0i64;
                let mut cleaning_rooms = 0i64;
                let mut maintenance_rooms = 0i64;
                let mut out_of_service_rooms = 0i64;
                let mut stmt = c.prepare(
                    "SELECT property_id, operational_status FROM rooms WHERE is_active = 1 AND (?1 IS NULL OR property_id = ?1);",
                )?;
                let room_rows = stmt
                    .query_map(params![property_id], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                for (pid, st) in room_rows {
                    if let Some(ref allow) = allowed_props {
                        if !allow.contains(&pid) {
                            continue;
                        }
                    }
                    match st.as_str() {
                        "available" => available_rooms += 1,
                        "reserved" => reserved_rooms += 1,
                        "occupied" => occupied_rooms += 1,
                        "cleaning" => cleaning_rooms += 1,
                        "maintenance" => maintenance_rooms += 1,
                        "out_of_service" => out_of_service_rooms += 1,
                        _ => {}
                    }
                }
                let total_rooms = available_rooms
                    + reserved_rooms
                    + occupied_rooms
                    + cleaning_rooms
                    + maintenance_rooms
                    + out_of_service_rooms;
                let occupancy_bp = calc_occupancy_bp(occupied_rooms, total_rooms, out_of_service_rooms, true);

                let check_ins_today: i64 = c.query_row(
                    "SELECT COUNT(*) FROM reservations WHERE check_in_date = ?1 AND status IN ('pending','confirmed') AND (?2 IS NULL OR property_id = ?2);",
                    params![today, property_id],
                    |r| r.get(0),
                )?;
                let check_outs_today: i64 = c.query_row(
                    "SELECT COUNT(*) FROM reservations WHERE check_out_date = ?1 AND status = 'checked_in' AND (?2 IS NULL OR property_id = ?2);",
                    params![today, property_id],
                    |r| r.get(0),
                )?;
                let upcoming_reservations: i64 = c.query_row(
                    "SELECT COUNT(*) FROM reservations WHERE check_in_date > ?1 AND status IN ('pending','confirmed') AND (?2 IS NULL OR property_id = ?2);",
                    params![today, property_id],
                    |r| r.get(0),
                )?;
                let revenue_today_minor: i64 = c.query_row(
                    "SELECT COALESCE(SUM(total_minor), 0) FROM invoices WHERE status = 'issued' AND issue_date = ?1 AND (?2 IS NULL OR property_id = ?2);",
                    params![today, property_id],
                    |r| r.get(0),
                )?;
                let revenue_month_minor: i64 = c.query_row(
                    "SELECT COALESCE(SUM(total_minor), 0) FROM invoices WHERE status = 'issued' AND issue_date LIKE ?1 AND (?2 IS NULL OR property_id = ?2);",
                    params![month_prefix, property_id],
                    |r| r.get(0),
                )?;
                let gross_paid_month: i64 = c.query_row(
                    "SELECT COALESCE(SUM(base_amount_minor), 0) FROM payments WHERE status = 'posted' AND payment_date LIKE ?1 AND (?2 IS NULL OR property_id = ?2);",
                    params![month_prefix, property_id],
                    |r| r.get(0),
                )?;
                let refunds_month: i64 = c.query_row(
                    "SELECT COALESCE(SUM(base_amount_minor), 0) FROM refunds WHERE status = 'posted' AND refund_date LIKE ?1 AND (?2 IS NULL OR property_id = ?2);",
                    params![month_prefix, property_id],
                    |r| r.get(0),
                )?;
                let total_invoiced: i64 = c.query_row(
                    "SELECT COALESCE(SUM(total_minor), 0) FROM invoices WHERE status = 'issued' AND (?1 IS NULL OR property_id = ?1);",
                    params![property_id],
                    |r| r.get(0),
                )?;
                let total_paid: i64 = c.query_row(
                    "SELECT COALESCE(SUM(base_amount_minor), 0) FROM payments WHERE status = 'posted' AND (?1 IS NULL OR property_id = ?1);",
                    params![property_id],
                    |r| r.get(0),
                )?;
                let total_refunded: i64 = c.query_row(
                    "SELECT COALESCE(SUM(base_amount_minor), 0) FROM refunds WHERE status = 'posted' AND (?1 IS NULL OR property_id = ?1);",
                    params![property_id],
                    |r| r.get(0),
                )?;
                let outstanding_balance_minor = (total_invoiced - (total_paid - total_refunded)).max(0);
                let expenses_month_minor: i64 = c.query_row(
                    "SELECT COALESCE(SUM(amount_minor), 0) FROM expenses WHERE status = 'posted' AND expense_date LIKE ?1 AND (?2 IS NULL OR property_id = ?2);",
                    params![month_prefix, property_id],
                    |r| r.get(0),
                )?;
                let last_backup_at: Option<String> = c.query_row(
                    "SELECT MAX(created_at) FROM backup_history WHERE status = 'verified' AND backup_type IN ('manual', 'automatic');",
                    [],
                    |r| r.get(0),
                )?;
                let backup_overdue = is_backup_overdue(last_backup_at.as_deref(), 24);

                Ok(DashboardSummaryDto {
                    business_date: today,
                    currency_code,
                    total_rooms,
                    available_rooms,
                    reserved_rooms,
                    occupied_rooms,
                    cleaning_rooms,
                    maintenance_rooms,
                    out_of_service_rooms,
                    occupancy_bp,
                    check_ins_today,
                    check_outs_today,
                    upcoming_reservations,
                    revenue_today_minor,
                    revenue_month_minor,
                    payments_received_month_minor: gross_paid_month - refunds_month,
                    outstanding_balance_minor,
                    expenses_month_minor,
                    backup_overdue,
                    last_backup_at,
                })
            })
            .map_err(Into::into)
    }
}

/// Enumerates all stay nights `[check_in, check_out)` as ISO strings.
fn enumerate_stay_nights(check_in: &str, check_out: &str) -> Result<Vec<String>, AppError> {
    validate_iso_date(check_in)?;
    validate_iso_date(check_out)?;
    let mut cur = NaiveDate::parse_from_str(check_in, "%Y-%m-%d")
        .map_err(|_| AppError::Validation("Invalid check-in date".to_owned()))?;
    let end = NaiveDate::parse_from_str(check_out, "%Y-%m-%d")
        .map_err(|_| AppError::Validation("Invalid check-out date".to_owned()))?;
    let mut out = Vec::new();
    while cur < end {
        out.push(cur.format("%Y-%m-%d").to_string());
        cur = cur
            .succ_opt()
            .ok_or_else(|| AppError::Validation("Date overflow".to_owned()))?;
        if out.len() > 3660 {
            return Err(AppError::Validation(
                "Stay duration exceeds 10-year safety limit".to_owned(),
            ));
        }
    }
    Ok(out)
}

fn clean_opt(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn default_if_empty<'a>(raw: &'a str, fallback: &'a str) -> &'a str {
    let t = raw.trim();
    if t.is_empty() {
        fallback
    } else {
        t
    }
}

fn clean_property_type(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "homestay" => "homestay",
        "guesthouse" => "guesthouse",
        "resort" => "resort",
        "motel" => "motel",
        "hostel" => "hostel",
        "other" => "other",
        _ => "hotel",
    }
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = usize::from(chunk[0]);
        let b1 = usize::from(*chunk.get(1).unwrap_or(&0));
        let b2 = usize::from(*chunk.get(2).unwrap_or(&0));
        out.push(char::from(TABLE[b0 >> 2]));
        out.push(char::from(TABLE[((b0 & 0x03) << 4) | (b1 >> 4)]));
        if chunk.len() > 1 {
            out.push(char::from(TABLE[((b1 & 0x0F) << 2) | (b2 >> 6)]));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[b2 & 0x3F]));
        } else {
            out.push('=');
        }
    }
    out
}
