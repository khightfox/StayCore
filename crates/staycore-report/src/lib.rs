//! STAYCORE Print & Report Center engine.
//!
//! Generates:
//! - Formula-injection-safe CSV exports (RFC 4180)
//! - Formatted Excel (`.xlsx`) exports
//! - XSS-safe HTML print templates supporting A4, A5, Letter, Thermal 80mm, and Thermal 58mm

use rust_xlsxwriter::{Format, Workbook};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Report generation errors.
#[derive(Debug, thiserror::Error)]
pub enum ReportError {
    /// Filesystem I/O error.
    #[error("Report I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// CSV serialization error.
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    /// XLSX export error.
    #[error("Excel export error: {0}")]
    Xlsx(#[from] rust_xlsxwriter::XlsxError),
}

/// Supported print paper sizes for STAYCORE Print & Report Center.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperSize {
    /// Standard A4 portrait.
    A4,
    /// A5 half-sheet.
    A5,
    /// US Letter.
    Letter,
    /// Thermal receipt 80mm width (best-effort via OS printer driver).
    Thermal80mm,
    /// Thermal receipt 58mm width (best-effort via OS printer driver).
    Thermal58mm,
}

impl PaperSize {
    /// Returns CSS `@page` size rule string.
    #[must_use]
    pub const fn css_page_size(self) -> &'static str {
        match self {
            Self::A4 => "A4 portrait",
            Self::A5 => "A5 portrait",
            Self::Letter => "Letter portrait",
            Self::Thermal80mm => "80mm auto",
            Self::Thermal58mm => "58mm auto",
        }
    }
}

/// Neutralizes potential spreadsheet formula injection in CSV cell text.
#[must_use]
pub fn sanitize_csv_cell(value: &str) -> String {
    match value.chars().next() {
        Some('=' | '+' | '-' | '@' | '\t' | '\r') => format!("'{value}"),
        _ => value.to_owned(),
    }
}

/// Escapes HTML special characters to prevent XSS in Print Preview templates.
#[must_use]
pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Formats integer minor units as a display string (without floating-point math).
#[must_use]
pub fn format_minor_units(amount_minor: i64, exponent: u8) -> String {
    let neg = amount_minor < 0;
    let abs = amount_minor.unsigned_abs();
    let sign = if neg { "-" } else { "" };
    if exponent == 0 {
        return format!("{sign}{abs}");
    }
    let scale = 10u128.pow(u32::from(exponent));
    let whole = u128::from(abs) / scale;
    let frac = u128::from(abs) % scale;
    format!("{sign}{whole}.{frac:0width$}", width = exponent as usize)
}

/// Writes a formula-injection-safe CSV file.
///
/// # Errors
/// Returns [`ReportError`] if writing fails.
pub fn write_csv_report(
    dest: &Path,
    headers: &[&str],
    rows: &[Vec<String>],
) -> Result<(), ReportError> {
    let mut wtr = csv::Writer::from_path(dest)?;
    let safe_headers: Vec<String> = headers.iter().map(|h| sanitize_csv_cell(h)).collect();
    wtr.write_record(&safe_headers)?;
    for row in rows {
        let safe_row: Vec<String> = row.iter().map(|c| sanitize_csv_cell(c)).collect();
        wtr.write_record(&safe_row)?;
    }
    wtr.flush()?;
    Ok(())
}

/// Writes a formatted `.xlsx` Excel report.
///
/// # Errors
/// Returns [`ReportError`] if writing fails.
pub fn write_xlsx_report(
    dest: &Path,
    sheet_title: &str,
    headers: &[&str],
    rows: &[Vec<String>],
) -> Result<(), ReportError> {
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name(sheet_title)?;
    let header_fmt = Format::new().set_bold();
    for (c, h) in headers.iter().enumerate() {
        let col = u16::try_from(c).unwrap_or(u16::MAX);
        ws.write_string_with_format(0, col, sanitize_csv_cell(h), &header_fmt)?;
    }
    for (r, row) in rows.iter().enumerate() {
        let row_idx = u32::try_from(r + 1).unwrap_or(u32::MAX);
        for (c, cell) in row.iter().enumerate() {
            let col = u16::try_from(c).unwrap_or(u16::MAX);
            ws.write_string(row_idx, col, cell)?;
        }
    }
    wb.save(dest)?;
    Ok(())
}

/// Single line item on a printable hotel invoice or thermal receipt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoicePrintItem {
    /// Item type (`room_charge`, `extra_charge`, `discount`, `tax`, `service_charge`).
    pub item_type: String,
    /// Line description.
    pub description: String,
    /// Quantity.
    pub quantity: i64,
    /// Unit price in integer minor units.
    pub unit_amount_minor: i64,
    /// Line total in integer minor units.
    pub line_total_minor: i64,
}

/// Posted payment entry displayed in the invoice payment history section.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoicePrintPayment {
    /// Receipt number.
    pub receipt_no: String,
    /// Payment date (`YYYY-MM-DD`).
    pub payment_date: String,
    /// Payment method (`cash`, `card`, `bank_transfer`, `e_wallet`).
    pub payment_method: String,
    /// Optional manual reference number.
    pub reference_no: Option<String>,
    /// Amount in base currency minor units.
    pub base_amount_minor: i64,
}

/// Complete real-data payload for rendering a professional Hotel Invoice or Thermal Receipt.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoicePrintData {
    /// Invoice number (`INV-2026-00001`).
    pub invoice_no: String,
    /// Issue date (`YYYY-MM-DD`).
    pub issue_date: String,
    /// Document status (`issued`, `voided`).
    pub doc_status: String,
    /// Payment status (`unpaid`, `partial`, `fully_paid`, `refunded`).
    pub payment_status: String,
    /// Currency code (`MYR`, `USD`, ...).
    pub currency_code: String,
    /// Minor unit exponent (usually `2`).
    pub minor_unit_exponent: u8,
    /// Property / hotel name.
    pub property_name: String,
    /// Optional inline base64 logo URI (`data:image/...;base64,...`).
    pub property_logo_data_url: Option<String>,
    /// Property address.
    pub property_address: Option<String>,
    /// Property phone number.
    pub property_phone: Option<String>,
    /// Property fax number.
    pub property_fax: Option<String>,
    /// Property email address.
    pub property_email: Option<String>,
    /// Property website URL.
    pub property_website: Option<String>,
    /// Business / Company Registration No. (SSM).
    pub property_reg_no: Option<String>,
    /// Tax / SST Registration No.
    pub property_tax_no: Option<String>,
    /// Custom invoice / receipt terms footer.
    pub property_invoice_terms: Option<String>,
    /// Default check-in time (`15:00`).
    pub default_check_in_time: Option<String>,
    /// Default check-out time (`12:00`).
    pub default_check_out_time: Option<String>,
    /// Guest full name.
    pub guest_name: String,
    /// Guest code.
    pub guest_code: String,
    /// Guest phone number.
    pub guest_phone: Option<String>,
    /// Linked reservation number (optional).
    pub reservation_no: Option<String>,
    /// Room labels (e.g. `"101 (Deluxe Queen)"`).
    pub room_label: Option<String>,
    /// Check-in date (`YYYY-MM-DD`).
    pub check_in_date: Option<String>,
    /// Check-out date (`YYYY-MM-DD`).
    pub check_out_date: Option<String>,
    /// Number of nights.
    pub nights: i64,
    /// Subtotal minor units.
    pub subtotal_minor: i64,
    /// Discount minor units (positive magnitude).
    pub discount_minor: i64,
    /// Tax minor units.
    pub tax_minor: i64,
    /// Grand total minor units.
    pub total_minor: i64,
    /// Net paid minor units (posted payments minus posted refunds).
    pub net_paid_minor: i64,
    /// Outstanding balance minor units.
    pub balance_minor: i64,
    /// Invoice line items.
    pub items: Vec<InvoicePrintItem>,
    /// Posted payments linked to this invoice.
    pub payments: Vec<InvoicePrintPayment>,
    /// Timestamp when document was generated.
    pub generated_at: String,
}

fn with_commas_str(n: u128) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn fmt_money(amount_minor: i64, currency_code: &str, exponent: u8) -> String {
    let neg = amount_minor < 0;
    let abs = amount_minor.unsigned_abs();
    let sign = if neg { "-" } else { "" };
    let sym = if currency_code == "MYR" {
        "RM"
    } else {
        currency_code
    };
    let num = if exponent == 0 {
        with_commas_str(u128::from(abs))
    } else {
        let scale = 10u128.pow(u32::from(exponent));
        let whole = with_commas_str(u128::from(abs) / scale);
        let frac = u128::from(abs) % scale;
        format!("{whole}.{frac:0width$}", width = exponent as usize)
    };
    format!("{sym} {sign}{num}")
}

fn fmt_num(amount_minor: i64, exponent: u8) -> String {
    let neg = amount_minor < 0;
    let abs = amount_minor.unsigned_abs();
    let sign = if neg { "-" } else { "" };
    if exponent == 0 {
        format!("{sign}{}", with_commas_str(u128::from(abs)))
    } else {
        let scale = 10u128.pow(u32::from(exponent));
        let whole = with_commas_str(u128::from(abs) / scale);
        let frac = u128::from(abs) % scale;
        format!("{sign}{whole}.{frac:0width$}", width = exponent as usize)
    }
}

/// Renders an XSS-safe professional Hotel Invoice (`A4`/`A5`/`Letter`) or compact Thermal Receipt (`80mm`/`58mm`).
#[must_use]
pub fn render_invoice_html(paper: PaperSize, data: &InvoicePrintData) -> String {
    let cur = &data.currency_code;
    let exp = data.minor_unit_exponent;
    let status_lbl = if data.doc_status == "voided" {
        "VOIDED"
    } else {
        match data.payment_status.as_str() {
            "fully_paid" => "PAID",
            "partial" | "partial_payment" => "PARTIAL",
            "refunded" => "REFUNDED",
            _ => "UNPAID",
        }
    };

    if matches!(paper, PaperSize::Thermal80mm | PaperSize::Thermal58mm) {
        let width_css = if paper == PaperSize::Thermal58mm {
            "54mm"
        } else {
            "74mm"
        };
        let mut items_html = String::new();
        for it in &data.items {
            if it.item_type == "tax" || it.item_type == "discount" {
                continue;
            }
            items_html.push_str(&format!(
                "<div class=\"row\"><span>{} x{}</span><span>{}</span></div>",
                escape_html(&it.description),
                it.quantity,
                escape_html(&fmt_num(it.line_total_minor, exp))
            ));
        }
        let logo_thermal = data
            .property_logo_data_url
            .as_deref()
            .filter(|u| u.starts_with("data:image/"))
            .map(|u| {
                format!(
                    "<div class=\"ctr\" style=\"margin-bottom:4px;\"><img src=\"{}\" alt=\"Logo\" style=\"max-height:38px;max-width:100%;object-fit:contain;\"></div>",
                    escape_html(u)
                )
            })
            .unwrap_or_default();
        let addr_line = data
            .property_address
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|a| format!("<div>{}</div>", escape_html(a)))
            .unwrap_or_default();
        let reg_line = data
            .property_reg_no
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|r| format!("<div>Reg: {}</div>", escape_html(r)))
            .unwrap_or_default();
        let tax_line = data
            .property_tax_no
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|t| format!("<div>SST: {}</div>", escape_html(t)))
            .unwrap_or_default();
        let phone_line = data
            .property_phone
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|p| format!("<div>Tel: {}</div>", escape_html(p)))
            .unwrap_or_default();
        let fax_line = data
            .property_fax
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|f| format!("<div>Fax: {}</div>", escape_html(f)))
            .unwrap_or_default();
        let email_line = data
            .property_email
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|e| format!("<div>{}</div>", escape_html(e)))
            .unwrap_or_default();
        let web_line = data
            .property_website
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|w| format!("<div>{}</div>", escape_html(w)))
            .unwrap_or_default();
        let thermal_terms = data
            .property_invoice_terms
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|t| {
                format!(
                    "<div class=\"ctr\" style=\"font-size:9px;margin-top:4px;\">{}</div>",
                    escape_html(t)
                )
            })
            .unwrap_or_default();
        let disc_row = if data.discount_minor > 0 {
            format!(
                "<div class=\"row\"><span>Discount</span><span>-{}</span></div>",
                escape_html(&fmt_num(data.discount_minor, exp))
            )
        } else {
            String::new()
        };
        let tax_row = if data.tax_minor > 0 {
            format!(
                "<div class=\"row\"><span>Tax / SST</span><span>{}</span></div>",
                escape_html(&fmt_num(data.tax_minor, exp))
            )
        } else {
            String::new()
        };
        return format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
             <style>@page {{ size: {page}; margin: 2mm; }}\
             * {{ box-sizing: border-box; }}\
             body {{ margin: 0; padding: 12px 0; background: #e9edf3; font-family: 'Cascadia Mono','Consolas',monospace; font-size: 11px; color: #111; }}\
             .rcp {{ width: {w}; margin: 0 auto; background: #fff; padding: 10px 8px; box-shadow: 0 2px 10px rgba(0,0,0,.12); }}\
             .ctr {{ text-align: center; }}\
             .b {{ font-weight: 700; }}\
             .hr {{ border-top: 1px dashed #444; margin: 6px 0; }}\
             .row {{ display: flex; justify-content: space-between; gap: 6px; padding: 1px 0; }}\
             .tot {{ font-size: 13px; font-weight: 700; }}\
             @media print {{ body {{ background: #fff; padding: 0; }} .rcp {{ box-shadow: none; width: 100%; padding: 0; }} }}\
             </style></head><body><div class=\"rcp\">\
             {logo_thermal}\
             <div class=\"ctr b\" style=\"font-size:13px;\">{prop}</div>\
             <div class=\"ctr\" style=\"font-size:9.5px;\">{reg}{tax}{addr}{tel}{fax}{email}{web}</div>\
             <div class=\"hr\"></div>\
             <div class=\"ctr b\">OFFICIAL INVOICE / RECEIPT</div>\
             <div class=\"ctr\" style=\"font-size:10px;\">Status: {status}</div>\
             <div class=\"hr\"></div>\
             <div class=\"row\"><span>No:</span><span class=\"b\">{inv_no}</span></div>\
             <div class=\"row\"><span>Date:</span><span>{date}</span></div>\
             <div class=\"row\"><span>Guest:</span><span>{guest}</span></div>\
             {room_row}{res_row}\
             <div class=\"hr\"></div>\
             {items_html}\
             <div class=\"hr\"></div>\
             <div class=\"row\"><span>Subtotal</span><span>{sub}</span></div>\
             {disc_row}{tax_row}\
             <div class=\"hr\"></div>\
             <div class=\"row tot\"><span>TOTAL</span><span>{tot}</span></div>\
             <div class=\"row\"><span>PAID</span><span>{paid}</span></div>\
             <div class=\"row b\"><span>BALANCE</span><span>{bal}</span></div>\
             <div class=\"hr\"></div>\
             <div class=\"ctr\" style=\"font-size:10px;margin-top:6px;\">Thank you for staying with us!</div>\
             {thermal_terms}\
             <div class=\"ctr\" style=\"font-size:9px;color:#555;\">STAYCORE Offline PMS</div>\
             </div></body></html>",
            title = escape_html(&format!("Invoice {}", data.invoice_no)),
            page = paper.css_page_size(),
            w = width_css,
            logo_thermal = logo_thermal,
            prop = escape_html(&data.property_name),
            reg = reg_line,
            tax = tax_line,
            addr = addr_line,
            tel = phone_line,
            fax = fax_line,
            email = email_line,
            web = web_line,
            status = status_lbl,
            inv_no = escape_html(&data.invoice_no),
            date = escape_html(&data.issue_date),
            guest = escape_html(&data.guest_name),
            room_row = data.room_label.as_deref().map_or_else(String::new, |r| format!("<div class=\"row\"><span>Room:</span><span>{}</span></div>", escape_html(r))),
            res_row = data.reservation_no.as_deref().map_or_else(String::new, |r| format!("<div class=\"row\"><span>Booking:</span><span>{}</span></div>", escape_html(r))),
            items_html = items_html,
            sub = escape_html(&fmt_money(data.subtotal_minor, cur, exp)),
            disc_row = disc_row,
            tax_row = tax_row,
            tot = escape_html(&fmt_money(data.total_minor, cur, exp)),
            paid = escape_html(&fmt_money(data.net_paid_minor, cur, exp)),
            bal = escape_html(&fmt_money(data.balance_minor, cur, exp)),
            thermal_terms = thermal_terms,
        );
    }

    // Standard Sheet Layout (A4 / A5 / Letter)
    let sheet_max = match paper {
        PaperSize::A5 => "148mm",
        PaperSize::Letter => "210mm",
        _ => "198mm",
    };
    let (badge_bg, badge_bd, badge_fg) = match status_lbl {
        "PAID" => ("#dff7e6", "#86d6a0", "#146c38"),
        "PARTIAL" => ("#fef3c7", "#f6d365", "#92400e"),
        "REFUNDED" => ("#e0f2fe", "#7dd3fc", "#075985"),
        "VOIDED" => ("#eef1f5", "#cbd5e1", "#475569"),
        _ => ("#fee2e2", "#fca5a5", "#991b1b"),
    };

    let mut items_html = String::new();
    let mut row_num = 0usize;
    for it in &data.items {
        if it.item_type == "tax" || it.item_type == "discount" {
            continue;
        }
        row_num += 1;
        let bg = if row_num.is_multiple_of(2) {
            "background:#f8fafd;"
        } else {
            ""
        };
        items_html.push_str(&format!(
            "<tr style=\"{bg}\">\
             <td class=\"c muted\">{row_num}</td>\
             <td><strong>{}</strong></td>\
             <td class=\"c\">{}</td>\
             <td class=\"r mono\">{}</td>\
             <td class=\"r mono\"><strong>{}</strong></td>\
             </tr>",
            escape_html(&it.description),
            it.quantity,
            escape_html(&fmt_num(it.unit_amount_minor, exp)),
            escape_html(&fmt_num(it.line_total_minor, exp)),
        ));
    }
    if row_num == 0 {
        items_html
            .push_str("<tr><td colspan=\"5\" class=\"c muted\">No billable line items.</td></tr>");
    }

    let mut tax_rows_html = String::new();
    for it in &data.items {
        if it.item_type == "discount" {
            tax_rows_html.push_str(&format!(
                "<div class=\"trow\"><span>{}</span><span class=\"mono\" style=\"color:#6d28d9;\">-{}</span></div>",
                escape_html(&it.description),
                escape_html(&fmt_money(it.line_total_minor.abs(), cur, exp)),
            ));
        } else if it.item_type == "tax" || it.item_type == "service_charge" {
            tax_rows_html.push_str(&format!(
                "<div class=\"trow\"><span>{}</span><span class=\"mono\">{}</span></div>",
                escape_html(&it.description),
                escape_html(&fmt_money(it.line_total_minor, cur, exp)),
            ));
        }
    }
    if data.discount_minor > 0 && !tax_rows_html.contains("color:#6d28d9") {
        tax_rows_html.push_str(&format!(
            "<div class=\"trow\"><span>Discount</span><span class=\"mono\" style=\"color:#6d28d9;\">-{}</span></div>",
            escape_html(&fmt_money(data.discount_minor, cur, exp)),
        ));
    }
    if data.tax_minor > 0
        && !data
            .items
            .iter()
            .any(|i| i.item_type == "tax" || i.item_type == "service_charge")
    {
        tax_rows_html.push_str(&format!(
            "<div class=\"trow\"><span>Tax / SST</span><span class=\"mono\">{}</span></div>",
            escape_html(&fmt_money(data.tax_minor, cur, exp)),
        ));
    }

    let payments_section = if data.payments.is_empty() {
        String::new()
    } else {
        let mut p_rows = String::new();
        for p in &data.payments {
            let method_pretty = match p.payment_method.as_str() {
                "cash" => "Cash",
                "card" => "Card",
                "bank_transfer" => "Bank Transfer",
                "e_wallet" => "E-Wallet / QR",
                "other" => "Other",
                other => other,
            };
            p_rows.push_str(&format!(
                "<tr><td class=\"mono\">{}</td><td>{}</td><td>{}</td><td>{}</td><td class=\"r mono\">{}</td></tr>",
                escape_html(&p.receipt_no),
                escape_html(&p.payment_date),
                escape_html(method_pretty),
                escape_html(p.reference_no.as_deref().unwrap_or("-")),
                escape_html(&fmt_money(p.base_amount_minor, cur, exp)),
            ));
        }
        format!(
            "<div class=\"sec-title\">Payment History</div>\
             <table class=\"pay-tbl\"><thead><tr><th>Receipt No.</th><th>Date</th><th>Method</th><th>Reference</th><th class=\"r\">Amount</th></tr></thead>\
             <tbody>{p_rows}</tbody></table>"
        )
    };

    let logo_html = data
        .property_logo_data_url
        .as_deref()
        .filter(|u| u.starts_with("data:image/"))
        .map(|u| {
            format!(
                "<img src=\"{}\" alt=\"Logo\" style=\"width:64px;height:64px;object-fit:contain;border-radius:6px;border:1px solid #e2eaf4;padding:3px;background:#fff;flex-shrink:0;\">",
                escape_html(u)
            )
        })
        .unwrap_or_default();
    let reg_html = {
        let mut parts = Vec::new();
        if let Some(r) = data
            .property_reg_no
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(format!("Reg. No: {}", escape_html(r)));
        }
        if let Some(t) = data
            .property_tax_no
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            parts.push(format!("Tax / SST No: {}", escape_html(t)));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("<div style=\"font-size:10.5px;color:#334155;font-weight:600;margin-top:2px;\">{}</div>", parts.join(" · "))
        }
    };
    let addr_html = data
        .property_address
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|a| format!("<div>{}</div>", escape_html(a)))
        .unwrap_or_default();
    let contact_html = {
        let mut line1 = Vec::new();
        if let Some(p) = data
            .property_phone
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            line1.push(format!("Tel: {}", escape_html(p)));
        }
        if let Some(f) = data
            .property_fax
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            line1.push(format!("Fax: {}", escape_html(f)));
        }
        let mut line2 = Vec::new();
        if let Some(e) = data
            .property_email
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            line2.push(format!("Email: {}", escape_html(e)));
        }
        if let Some(w) = data
            .property_website
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            line2.push(escape_html(w));
        }
        let mut out = String::new();
        if !line1.is_empty() {
            out.push_str(&format!("<div>{}</div>", line1.join(" &nbsp;|&nbsp; ")));
        }
        if !line2.is_empty() {
            out.push_str(&format!("<div>{}</div>", line2.join(" &nbsp;|&nbsp; ")));
        }
        out
    };
    let terms_html = data
        .property_invoice_terms
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map_or_else(
            || {
                "<strong>Thank you for staying with us!</strong><br>\
                 Please retain this invoice as your official billing statement.<br>\
                 Goods and services billed are inclusive of applicable local taxes where listed."
                    .to_owned()
            },
            |t| {
                format!(
                    "<strong>Thank you for staying with us!</strong><br>{}",
                    escape_html(t).replace('\n', "<br>")
                )
            },
        );
    let policy_times_html = data
        .default_check_out_time
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map_or_else(String::new, |co| {
            format!(
                "<div class=\"brand-sub\" style=\"margin-top:4px;\">Standard Check-out: <strong>{}</strong></div>",
                escape_html(co)
            )
        });
    let guest_phone_html = data
        .guest_phone
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|p| format!("<div>Tel: {}</div>", escape_html(p)))
        .unwrap_or_default();
    let res_no = data.reservation_no.as_deref().unwrap_or("-");
    let room_lbl = data.room_label.as_deref().unwrap_or("-");
    let ci_lbl = data.check_in_date.as_deref().unwrap_or("-");
    let co_lbl = data.check_out_date.as_deref().unwrap_or("-");
    let nights_lbl = if data.nights > 0 {
        format!("{} night(s)", data.nights)
    } else {
        "-".to_owned()
    };
    let bal_bg = if data.balance_minor > 0 {
        "#fee2e2"
    } else {
        "#dff7e6"
    };
    let bal_fg = if data.balance_minor > 0 {
        "#991b1b"
    } else {
        "#146c38"
    };

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>\
         @page {{ size: {page}; margin: 10mm; }}\
         * {{ box-sizing: border-box; -webkit-print-color-adjust: exact; print-color-adjust: exact; }}\
         body {{ margin: 0; padding: 18px 12px; background: #e6ebf2; font-family: 'Segoe UI', system-ui, -apple-system, sans-serif; color: #162436; font-size: 12px; line-height: 1.45; }}\
         .sheet {{ max-width: {sheet_max}; margin: 0 auto; background: #ffffff; border: 1px solid #cfd9e6; border-radius: 6px; overflow: hidden; box-shadow: 0 6px 24px rgba(15,35,70,.10); }}\
         .accent {{ height: 7px; background: linear-gradient(90deg, #1a56db 0%, #0f3d9e 100%); }}\
         .inner {{ padding: 24px 28px 20px; }}\
         .head {{ display: flex; justify-content: space-between; align-items: flex-start; gap: 20px; padding-bottom: 16px; border-bottom: 2px solid #e2eaf4; }}\
         .brand {{ font-size: 20px; font-weight: 800; color: #0f2c59; letter-spacing: -.01em; }}\
         .brand-sub {{ font-size: 11px; color: #52657f; margin-top: 3px; }}\
         .inv-right {{ text-align: right; }}\
         .inv-word {{ font-size: 24px; font-weight: 900; color: #1a56db; letter-spacing: .06em; line-height: 1; }}\
         .inv-no {{ font-family: 'Cascadia Mono','Consolas',monospace; font-size: 12.5px; font-weight: 700; color: #0f2544; margin-top: 5px; }}\
         .stamp {{ display: inline-block; margin-top: 6px; padding: 2px 12px; border-radius: 999px; font-size: 10.5px; font-weight: 800; letter-spacing: .06em; background: {badge_bg}; border: 1.5px solid {badge_bd}; color: {badge_fg}; }}\
         .info-grid {{ display: grid; grid-template-columns: 1fr 1fr; gap: 16px; margin: 16px 0; break-inside: avoid; }}\
         .info-box {{ background: #f5f8fc; border: 1px solid #dce5f2; border-radius: 5px; padding: 10px 13px; }}\
         .info-lbl {{ font-size: 10px; font-weight: 800; text-transform: uppercase; letter-spacing: .06em; color: #1a56db; margin-bottom: 5px; }}\
         .kv {{ display: flex; justify-content: space-between; gap: 8px; font-size: 11.5px; padding: 1px 0; }}\
         .kv span:first-child {{ color: #52657f; }}\
         table {{ width: 100%; border-collapse: collapse; margin-top: 10px; }}\
         tr {{ break-inside: avoid; }}\
         th {{ background: #1a56db; color: #fff; font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: .03em; padding: 8px 10px; text-align: left; }}\
         td {{ padding: 8px 10px; border-bottom: 1px solid #e4ecf5; font-size: 12px; }}\
         .pay-tbl th {{ background: #edf3fb; color: #1f334f; border: 1px solid #d5e1f0; }}\
         .pay-tbl td {{ border: 1px solid #e4ecf5; font-size: 11.5px; padding: 6px 9px; }}\
         .c {{ text-align: center; }} .r {{ text-align: right; }}\
         .mono {{ font-family: 'Cascadia Mono','Consolas',monospace; }}\
         .muted {{ color: #64748b; }}\
         .totals-wrap {{ display: flex; justify-content: space-between; align-items: flex-end; gap: 18px; margin-top: 14px; break-inside: avoid; }}\
         .terms {{ flex: 1; font-size: 10.5px; color: #52657f; }}\
         .totals {{ width: 255px; border: 1px solid #dce5f2; border-radius: 5px; overflow: hidden; }}\
         .trow {{ display: flex; justify-content: space-between; padding: 5px 11px; font-size: 11.5px; border-bottom: 1px solid #edf2f9; }}\
         .trow-grand {{ background: #1a56db; color: #fff; font-size: 13px; font-weight: 800; padding: 7px 11px; border: none; }}\
         .trow-paid {{ background: #dff7e6; color: #146c38; font-weight: 700; padding: 6px 11px; border: none; }}\
         .trow-bal {{ background: {bal_bg}; color: {bal_fg}; font-size: 13px; font-weight: 800; padding: 7px 11px; border: none; }}\
         .sec-title {{ font-size: 11px; font-weight: 800; text-transform: uppercase; letter-spacing: .05em; color: #0f2c59; margin-top: 18px; }}\
         .sigs {{ display: grid; grid-template-columns: 1fr 1fr; gap: 40px; margin-top: 30px; padding-top: 6px; break-inside: avoid; }}\
         .sig-line {{ border-top: 1px solid #64748b; padding-top: 5px; text-align: center; font-size: 10.5px; color: #475569; margin-top: 28px; }}\
         .foot {{ margin-top: 18px; padding-top: 10px; border-top: 1px dashed #cbd5e1; display: flex; justify-content: space-between; font-size: 10px; color: #64748b; break-inside: avoid; }}\
         @media print {{ html, body {{ background: #fff; padding: 0; margin: 0; }} .sheet {{ border: none; border-radius: 0; box-shadow: none; width: 100%; max-width: 100%; }} .inner {{ padding: 14px 12px 10px; }} }}\
         </style></head>\
         <body><div class=\"sheet\"><div class=\"accent\"></div><div class=\"inner\">\
         <div class=\"head\">\
           <div style=\"display:flex;align-items:flex-start;gap:14px;\">\
             {logo}\
             <div>\
               <div class=\"brand\">{prop}</div>\
               {reg}\
               <div class=\"brand-sub\">{addr}{contact}</div>\
             </div>\
           </div>\
           <div class=\"inv-right\">\
             <div class=\"inv-word\">INVOICE</div>\
             <div class=\"inv-no\">{inv_no}</div>\
             <div class=\"brand-sub\">Issue Date: {issue_date} · Currency: {cur}</div>\
             <span class=\"stamp\">{status}</span>\
           </div>\
         </div>\
         <div class=\"info-grid\">\
           <div class=\"info-box\">\
             <div class=\"info-lbl\">Bill To (Guest)</div>\
             <div style=\"font-size:13.5px;font-weight:700;color:#0f172a;\">{guest}</div>\
             <div class=\"brand-sub\">Guest ID: <span class=\"mono\">{guest_code}</span></div>\
             <div class=\"brand-sub\">{guest_phone}</div>\
           </div>\
           <div class=\"info-box\">\
             <div class=\"info-lbl\">Stay Details</div>\
             <div class=\"kv\"><span>Reservation No.</span><strong class=\"mono\">{res_no}</strong></div>\
             <div class=\"kv\"><span>Room</span><strong>{room_lbl}</strong></div>\
             <div class=\"kv\"><span>Check-in / Out</span><strong>{ci_lbl} → {co_lbl}</strong></div>\
             <div class=\"kv\"><span>Duration</span><strong>{nights_lbl}</strong></div>\
           </div>\
         </div>\
         <table>\
           <thead><tr><th class=\"c\" style=\"width:36px;\">#</th><th>Description</th><th class=\"c\" style=\"width:52px;\">Qty</th><th class=\"r\" style=\"width:105px;\">Unit Price ({cur})</th><th class=\"r\" style=\"width:110px;\">Amount ({cur})</th></tr></thead>\
           <tbody>{items_html}</tbody>\
         </table>\
         <div class=\"totals-wrap\">\
           <div class=\"terms\">\
             {terms}\
             {policy_times}\
           </div>\
           <div class=\"totals\">\
             <div class=\"trow\"><span>Subtotal</span><span class=\"mono\">{sub}</span></div>\
             {tax_rows_html}\
             <div class=\"trow-grand\"><span>TOTAL</span><span class=\"mono\">{tot}</span></div>\
             <div class=\"trow-paid\"><span>TOTAL PAID</span><span class=\"mono\">{paid}</span></div>\
             <div class=\"trow-bal\"><span>BALANCE DUE</span><span class=\"mono\">{bal}</span></div>\
           </div>\
         </div>\
         {payments_section}\
         <div class=\"sigs\">\
           <div class=\"sig-line\">Guest Signature</div>\
           <div class=\"sig-line\">Authorized Front Desk / Management</div>\
         </div>\
         <div class=\"foot\">\
           <span>Official billing statement generated offline by STAYCORE PMS.</span>\
           <span class=\"mono\">Printed: {gen}</span>\
         </div>\
         </div></div></body></html>",
        title = escape_html(&format!("Invoice {}", data.invoice_no)),
        page = paper.css_page_size(),
        sheet_max = sheet_max,
        badge_bg = badge_bg,
        badge_bd = badge_bd,
        badge_fg = badge_fg,
        logo = logo_html,
        prop = escape_html(&data.property_name),
        reg = reg_html,
        addr = addr_html,
        contact = contact_html,
        terms = terms_html,
        policy_times = policy_times_html,
        inv_no = escape_html(&data.invoice_no),
        issue_date = escape_html(&data.issue_date),
        cur = escape_html(cur),
        status = status_lbl,
        guest = escape_html(&data.guest_name),
        guest_code = escape_html(&data.guest_code),
        guest_phone = guest_phone_html,
        res_no = escape_html(res_no),
        room_lbl = escape_html(room_lbl),
        ci_lbl = escape_html(ci_lbl),
        co_lbl = escape_html(co_lbl),
        nights_lbl = escape_html(&nights_lbl),
        items_html = items_html,
        sub = escape_html(&fmt_money(data.subtotal_minor, cur, exp)),
        tax_rows_html = tax_rows_html,
        tot = escape_html(&fmt_money(data.total_minor, cur, exp)),
        paid = escape_html(&fmt_money(data.net_paid_minor, cur, exp)),
        bal = escape_html(&fmt_money(data.balance_minor, cur, exp)),
        bal_bg = bal_bg,
        bal_fg = bal_fg,
        payments_section = payments_section,
        gen = escape_html(data.generated_at.get(0..19).unwrap_or(&data.generated_at)),
    )
}

/// Reusable property letterhead metadata printed on invoices, receipts, and reports.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PropertyLetterhead {
    /// Property / hotel name (or `"All Properties"`).
    pub name: String,
    /// Optional inline base64 logo URI (`data:image/...;base64,...`).
    pub logo_data_url: Option<String>,
    /// Combined postal address.
    pub address: Option<String>,
    /// Phone number.
    pub phone: Option<String>,
    /// Fax number.
    pub fax: Option<String>,
    /// Email address.
    pub email: Option<String>,
    /// Website URL.
    pub website: Option<String>,
    /// Business / SSM registration no.
    pub reg_no: Option<String>,
    /// Tax / SST registration no.
    pub tax_no: Option<String>,
    /// Footer terms / notes.
    pub terms: Option<String>,
}

/// Summary KPI tile displayed at the top of a styled printable report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportKpi {
    /// Display label.
    pub label: String,
    /// Formatted value string.
    pub value: String,
    /// Visual tone (`"blue"`, `"green"`, `"yellow"`, `"red"`, `"purple"`).
    pub tone: String,
}

/// Complete real-data payload for an Official Payment Receipt (`A4`/`A5`/`Letter`/`Thermal`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiptPrintData {
    /// Receipt number (`RCP-2026-00001`).
    pub receipt_no: String,
    /// Payment date (`YYYY-MM-DD`).
    pub payment_date: String,
    /// Payment status (`"posted"`, `"voided"`).
    pub status: String,
    /// Whether this payment is recorded as a deposit.
    pub is_deposit: bool,
    /// Payment method (`cash`, `card`, `bank_transfer`, `e_wallet`, `other`).
    pub payment_method: String,
    /// Optional manual reference number.
    pub reference_no: Option<String>,
    /// Linked invoice number (if any).
    pub invoice_no: Option<String>,
    /// Linked reservation number (if any).
    pub reservation_no: Option<String>,
    /// Room label (if any).
    pub room_label: Option<String>,
    /// Guest name.
    pub guest_name: String,
    /// Guest code.
    pub guest_code: Option<String>,
    /// Guest phone.
    pub guest_phone: Option<String>,
    /// Original currency code received from guest.
    pub original_currency_code: String,
    /// Original amount in minor units.
    pub original_amount_minor: i64,
    /// Original currency exponent.
    pub original_exponent: u8,
    /// FX rate scaled by `10^8` (used only when original != base currency).
    pub fx_rate_scaled: i64,
    /// Base property currency code.
    pub base_currency_code: String,
    /// Converted base amount in minor units.
    pub base_amount_minor: i64,
    /// Base currency exponent.
    pub base_exponent: u8,
    /// Linked invoice total in base minor units (if any).
    pub invoice_total_minor: Option<i64>,
    /// Linked invoice remaining balance in base minor units (if any).
    pub invoice_balance_minor: Option<i64>,
    /// Property letterhead details.
    pub letterhead: PropertyLetterhead,
    /// Timestamp generated.
    pub generated_at: String,
}

fn render_letterhead_block(lh: &PropertyLetterhead) -> (String, String, String, String) {
    let logo_html = lh
        .logo_data_url
        .as_deref()
        .filter(|u| u.starts_with("data:image/"))
        .map(|u| {
            format!(
                "<img src=\"{}\" alt=\"Logo\" style=\"width:58px;height:58px;object-fit:contain;border-radius:6px;border:1px solid #e2eaf4;padding:3px;background:#fff;flex-shrink:0;\">",
                escape_html(u)
            )
        })
        .unwrap_or_default();
    let reg_html = {
        let mut parts = Vec::new();
        if let Some(r) = lh.reg_no.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(format!("Reg. No: {}", escape_html(r)));
        }
        if let Some(t) = lh.tax_no.as_deref().filter(|s| !s.trim().is_empty()) {
            parts.push(format!("Tax / SST No: {}", escape_html(t)));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!(
                "<div style=\"font-size:10px;color:#334155;font-weight:600;margin-top:2px;\">{}</div>",
                parts.join(" · ")
            )
        }
    };
    let addr_html = lh
        .address
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|a| format!("<div>{}</div>", escape_html(a)))
        .unwrap_or_default();
    let contact_html = {
        let mut line1 = Vec::new();
        if let Some(p) = lh.phone.as_deref().filter(|s| !s.trim().is_empty()) {
            line1.push(format!("Tel: {}", escape_html(p)));
        }
        if let Some(f) = lh.fax.as_deref().filter(|s| !s.trim().is_empty()) {
            line1.push(format!("Fax: {}", escape_html(f)));
        }
        let mut line2 = Vec::new();
        if let Some(e) = lh.email.as_deref().filter(|s| !s.trim().is_empty()) {
            line2.push(format!("Email: {}", escape_html(e)));
        }
        if let Some(w) = lh.website.as_deref().filter(|s| !s.trim().is_empty()) {
            line2.push(escape_html(w));
        }
        let mut out = String::new();
        if !line1.is_empty() {
            out.push_str(&format!("<div>{}</div>", line1.join(" &nbsp;|&nbsp; ")));
        }
        if !line2.is_empty() {
            out.push_str(&format!("<div>{}</div>", line2.join(" &nbsp;|&nbsp; ")));
        }
        out
    };
    (logo_html, reg_html, addr_html, contact_html)
}

fn pretty_method(method: &str) -> &str {
    match method {
        "cash" => "Cash",
        "card" => "Card",
        "bank_transfer" => "Bank Transfer",
        "e_wallet" => "E-Wallet / QR",
        "other" => "Other",
        other => other,
    }
}

fn format_fx_scaled(fx_scaled: i64) -> String {
    let abs = fx_scaled.unsigned_abs();
    let scale = 100_000_000u128;
    let whole = u128::from(abs) / scale;
    let frac = format!("{:08}", u128::from(abs) % scale);
    let trimmed = frac.trim_end_matches('0');
    if trimmed.is_empty() {
        format!("{whole}.00")
    } else {
        let padded = if trimmed.len() == 1 {
            format!("{trimmed}0")
        } else {
            trimmed.to_owned()
        };
        format!("{whole}.{padded}")
    }
}

/// Renders an XSS-safe Official Payment Receipt (`A4`/`A5`/`Letter` or `Thermal80mm`/`Thermal58mm`).
#[must_use]
pub fn render_receipt_html(paper: PaperSize, data: &ReceiptPrintData) -> String {
    let is_void = data.status == "voided";
    let stamp_txt = if is_void {
        "VOIDED"
    } else if data.is_deposit {
        "DEPOSIT RECEIVED"
    } else {
        "RECEIVED"
    };
    let method_lbl = pretty_method(&data.payment_method);
    let orig_amt_s = fmt_money(
        data.original_amount_minor,
        &data.original_currency_code,
        data.original_exponent,
    );
    let base_amt_s = fmt_money(
        data.base_amount_minor,
        &data.base_currency_code,
        data.base_exponent,
    );
    let has_fx = data.original_currency_code != data.base_currency_code;

    if matches!(paper, PaperSize::Thermal80mm | PaperSize::Thermal58mm) {
        let width_css = if paper == PaperSize::Thermal58mm {
            "54mm"
        } else {
            "74mm"
        };
        let logo_thermal = data
            .letterhead
            .logo_data_url
            .as_deref()
            .filter(|u| u.starts_with("data:image/"))
            .map(|u| {
                format!(
                    "<div class=\"ctr\" style=\"margin-bottom:4px;\"><img src=\"{}\" alt=\"Logo\" style=\"max-height:36px;max-width:100%;object-fit:contain;\"></div>",
                    escape_html(u)
                )
            })
            .unwrap_or_default();
        let addr_line = data
            .letterhead
            .address
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|a| format!("<div>{}</div>", escape_html(a)))
            .unwrap_or_default();
        let tel_line = data
            .letterhead
            .phone
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|p| format!("<div>Tel: {}</div>", escape_html(p)))
            .unwrap_or_default();
        let fx_row = if has_fx {
            format!(
                "<div class=\"row\"><span>Paid In ({}):</span><span>{}</span></div><div class=\"row\"><span>FX Rate:</span><span>{}</span></div>",
                escape_html(&data.original_currency_code),
                escape_html(&orig_amt_s),
                escape_html(&format_fx_scaled(data.fx_rate_scaled))
            )
        } else {
            String::new()
        };
        let bal_row = data
            .invoice_balance_minor
            .map(|b| {
                format!(
                    "<div class=\"row b\"><span>Balance Due:</span><span>{}</span></div>",
                    escape_html(&fmt_money(b, &data.base_currency_code, data.base_exponent))
                )
            })
            .unwrap_or_default();
        let inv_row = data
            .invoice_no
            .as_deref()
            .map(|i| {
                format!(
                    "<div class=\"row\"><span>Invoice:</span><span>{}</span></div>",
                    escape_html(i)
                )
            })
            .unwrap_or_default();
        let ref_row = data
            .reference_no
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|r| {
                format!(
                    "<div class=\"row\"><span>Ref:</span><span>{}</span></div>",
                    escape_html(r)
                )
            })
            .unwrap_or_default();

        return format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
             <style>@page {{ size: {page}; margin: 2mm; }}\
             * {{ box-sizing: border-box; }}\
             body {{ margin: 0; padding: 12px 0; background: #e9edf3; font-family: 'Cascadia Mono','Consolas',monospace; font-size: 11px; color: #111; }}\
             .rcp {{ width: {w}; margin: 0 auto; background: #fff; padding: 10px 8px; box-shadow: 0 2px 10px rgba(0,0,0,.12); }}\
             .ctr {{ text-align: center; }} .b {{ font-weight: 700; }}\
             .hr {{ border-top: 1px dashed #444; margin: 6px 0; }}\
             .row {{ display: flex; justify-content: space-between; gap: 6px; padding: 1px 0; }}\
             .tot {{ font-size: 13px; font-weight: 700; }}\
             @media print {{ body {{ background: #fff; padding: 0; }} .rcp {{ box-shadow: none; width: 100%; padding: 0; }} }}\
             </style></head><body><div class=\"rcp\">\
             {logo_thermal}\
             <div class=\"ctr b\" style=\"font-size:13px;\">{prop}</div>\
             <div class=\"ctr\" style=\"font-size:9.5px;\">{addr}{tel}</div>\
             <div class=\"hr\"></div>\
             <div class=\"ctr b\">OFFICIAL PAYMENT RECEIPT</div>\
             <div class=\"ctr\" style=\"font-size:10px;\">{stamp}</div>\
             <div class=\"hr\"></div>\
             <div class=\"row\"><span>Receipt:</span><span class=\"b\">{rcp_no}</span></div>\
             <div class=\"row\"><span>Date:</span><span>{date}</span></div>\
             <div class=\"row\"><span>Guest:</span><span>{guest}</span></div>\
             {inv_row}\
             <div class=\"row\"><span>Method:</span><span>{method}</span></div>\
             {ref_row}\
             <div class=\"hr\"></div>\
             {fx_row}\
             <div class=\"row tot\"><span>RECEIVED</span><span>{base_amt}</span></div>\
             {bal_row}\
             <div class=\"hr\"></div>\
             <div class=\"ctr\" style=\"font-size:10px;margin-top:6px;\">Thank you for your payment!</div>\
             <div class=\"ctr\" style=\"font-size:9px;color:#555;\">STAYCORE Offline PMS</div>\
             </div></body></html>",
            title = escape_html(&format!("Receipt {}", data.receipt_no)),
            page = paper.css_page_size(),
            w = width_css,
            logo_thermal = logo_thermal,
            prop = escape_html(&data.letterhead.name),
            addr = addr_line,
            tel = tel_line,
            stamp = stamp_txt,
            rcp_no = escape_html(&data.receipt_no),
            date = escape_html(&data.payment_date),
            guest = escape_html(&data.guest_name),
            inv_row = inv_row,
            method = escape_html(method_lbl),
            ref_row = ref_row,
            fx_row = fx_row,
            base_amt = escape_html(&base_amt_s),
            bal_row = bal_row,
        );
    }

    let sheet_max = match paper {
        PaperSize::A5 => "148mm",
        PaperSize::Letter => "210mm",
        _ => "198mm",
    };
    let (badge_bg, badge_bd, badge_fg) = if is_void {
        ("#fee2e2", "#fca5a5", "#991b1b")
    } else if data.is_deposit {
        ("#e0f2fe", "#7dd3fc", "#075985")
    } else {
        ("#dff7e6", "#86d6a0", "#146c38")
    };
    let (logo_html, reg_html, addr_html, contact_html) = render_letterhead_block(&data.letterhead);
    let guest_code_html = data
        .guest_code
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|g| {
            format!(
                "<div class=\"brand-sub\">Guest ID: <span class=\"mono\">{}</span></div>",
                escape_html(g)
            )
        })
        .unwrap_or_default();
    let guest_phone_html = data
        .guest_phone
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|p| format!("<div class=\"brand-sub\">Tel: {}</div>", escape_html(p)))
        .unwrap_or_default();
    let inv_no = data.invoice_no.as_deref().unwrap_or("-");
    let res_no = data.reservation_no.as_deref().unwrap_or("-");
    let room_lbl = data.room_label.as_deref().unwrap_or("-");
    let ref_lbl = data
        .reference_no
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("-");
    let fx_detail = if has_fx {
        format!(
            "<tr><td>Foreign Currency Received</td><td class=\"mono\">{}</td></tr>\
             <tr><td>Applied Exchange Rate</td><td class=\"mono\">1 {} = {} {}</td></tr>",
            escape_html(&orig_amt_s),
            escape_html(&data.original_currency_code),
            escape_html(&format_fx_scaled(data.fx_rate_scaled)),
            escape_html(&data.base_currency_code),
        )
    } else {
        String::new()
    };
    let inv_total_row = data
        .invoice_total_minor
        .map(|t| {
            format!(
                "<tr><td>Invoice Grand Total</td><td class=\"r mono\">{}</td></tr>",
                escape_html(&fmt_money(t, &data.base_currency_code, data.base_exponent))
            )
        })
        .unwrap_or_default();
    let inv_bal_row = data
        .invoice_balance_minor
        .map(|b| {
            let color = if b > 0 { "#991b1b" } else { "#146c38" };
            let bg = if b > 0 { "#fee2e2" } else { "#dff7e6" };
            format!(
                "<tr style=\"background:{bg};color:{color};font-weight:800;\"><td>Remaining Balance After Payment</td><td class=\"r mono\">{}</td></tr>",
                escape_html(&fmt_money(b, &data.base_currency_code, data.base_exponent))
            )
        })
        .unwrap_or_default();
    let terms_html = data
        .letterhead
        .terms
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map_or_else(
            || "Please retain this official receipt for your records.".to_owned(),
            |t| escape_html(t).replace('\n', "<br>"),
        );

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>\
         @page {{ size: {page}; margin: 10mm; }}\
         * {{ box-sizing: border-box; -webkit-print-color-adjust: exact; print-color-adjust: exact; }}\
         body {{ margin: 0; padding: 18px 12px; background: #e6ebf2; font-family: 'Segoe UI', system-ui, sans-serif; color: #162436; font-size: 12px; line-height: 1.45; }}\
         .sheet {{ max-width: {sheet_max}; margin: 0 auto; background: #fff; border: 1px solid #cfd9e6; border-radius: 6px; overflow: hidden; box-shadow: 0 6px 24px rgba(15,35,70,.10); }}\
         .accent {{ height: 7px; background: linear-gradient(90deg, #16a34a 0%, #15803d 100%); }}\
         .inner {{ padding: 24px 28px 20px; }}\
         .head {{ display: flex; justify-content: space-between; align-items: flex-start; gap: 20px; padding-bottom: 16px; border-bottom: 2px solid #e2eaf4; }}\
         .brand {{ font-size: 19px; font-weight: 800; color: #0f2c59; }}\
         .brand-sub {{ font-size: 11px; color: #52657f; margin-top: 2px; }}\
         .inv-right {{ text-align: right; }}\
         .inv-word {{ font-size: 20px; font-weight: 900; color: #15803d; letter-spacing: .05em; line-height: 1.1; }}\
         .inv-no {{ font-family: 'Cascadia Mono','Consolas',monospace; font-size: 12.5px; font-weight: 700; color: #0f2544; margin-top: 5px; }}\
         .stamp {{ display: inline-block; margin-top: 6px; padding: 2px 12px; border-radius: 999px; font-size: 10.5px; font-weight: 800; letter-spacing: .05em; background: {badge_bg}; border: 1.5px solid {badge_bd}; color: {badge_fg}; }}\
         .info-grid {{ display: grid; grid-template-columns: 1fr 1fr; gap: 16px; margin: 16px 0; break-inside: avoid; }}\
         .info-box {{ background: #f5f8fc; border: 1px solid #dce5f2; border-radius: 5px; padding: 10px 13px; }}\
         .info-lbl {{ font-size: 10px; font-weight: 800; text-transform: uppercase; letter-spacing: .06em; color: #15803d; margin-bottom: 5px; }}\
         .kv {{ display: flex; justify-content: space-between; gap: 8px; font-size: 11.5px; padding: 1px 0; }}\
         .kv span:first-child {{ color: #52657f; }}\
         .amount-banner {{ background: #effdf4; border: 1.5px solid #86d6a0; border-radius: 6px; padding: 14px 18px; display: flex; justify-content: space-between; align-items: center; margin: 16px 0; break-inside: avoid; }}\
         .amount-banner .lbl {{ font-size: 11px; font-weight: 800; text-transform: uppercase; letter-spacing: .06em; color: #166534; }}\
         .amount-banner .val {{ font-family: 'Cascadia Mono','Consolas',monospace; font-size: 22px; font-weight: 900; color: #14532d; }}\
         table {{ width: 100%; border-collapse: collapse; margin-top: 10px; }}\
         td {{ padding: 8px 10px; border: 1px solid #e4ecf5; font-size: 12px; }}\
         .r {{ text-align: right; }} .mono {{ font-family: 'Cascadia Mono','Consolas',monospace; }}\
         .sigs {{ display: grid; grid-template-columns: 1fr 1fr; gap: 40px; margin-top: 34px; break-inside: avoid; }}\
         .sig-line {{ border-top: 1px solid #64748b; padding-top: 5px; text-align: center; font-size: 10.5px; color: #475569; margin-top: 28px; }}\
         .foot {{ margin-top: 18px; padding-top: 10px; border-top: 1px dashed #cbd5e1; display: flex; justify-content: space-between; font-size: 10px; color: #64748b; }}\
         @media print {{ html, body {{ background: #fff; padding: 0; margin: 0; }} .sheet {{ border: none; border-radius: 0; box-shadow: none; width: 100%; max-width: 100%; }} .inner {{ padding: 14px 12px 10px; }} }}\
         </style></head>\
         <body><div class=\"sheet\"><div class=\"accent\"></div><div class=\"inner\">\
         <div class=\"head\">\
           <div style=\"display:flex;align-items:flex-start;gap:14px;\">\
             {logo}\
             <div>\
               <div class=\"brand\">{prop}</div>\
               {reg}\
               <div class=\"brand-sub\">{addr}{contact}</div>\
             </div>\
           </div>\
           <div class=\"inv-right\">\
             <div class=\"inv-word\">OFFICIAL RECEIPT</div>\
             <div class=\"inv-no\">{rcp_no}</div>\
             <div class=\"brand-sub\">Payment Date: {pay_date}</div>\
             <span class=\"stamp\">{stamp}</span>\
           </div>\
         </div>\
         <div class=\"info-grid\">\
           <div class=\"info-box\">\
             <div class=\"info-lbl\">Received From</div>\
             <div style=\"font-size:13.5px;font-weight:700;color:#0f172a;\">{guest}</div>\
             {guest_code}{guest_phone}\
           </div>\
           <div class=\"info-box\">\
             <div class=\"info-lbl\">Reference Details</div>\
             <div class=\"kv\"><span>Invoice No.</span><strong class=\"mono\">{inv_no}</strong></div>\
             <div class=\"kv\"><span>Reservation No.</span><strong class=\"mono\">{res_no}</strong></div>\
             <div class=\"kv\"><span>Room</span><strong>{room_lbl}</strong></div>\
             <div class=\"kv\"><span>Payment Method</span><strong>{method}</strong></div>\
           </div>\
         </div>\
         <div class=\"amount-banner\">\
           <div>\
             <div class=\"lbl\">Amount Received ({cur})</div>\
             <div class=\"brand-sub\">Reference: <span class=\"mono\">{ref_lbl}</span></div>\
           </div>\
           <div class=\"val\">{base_amt}</div>\
         </div>\
         <table>\
           <tbody>\
             <tr><td>Payment Type</td><td class=\"r\">{pay_kind}</td></tr>\
             {fx_detail}\
             {inv_total_row}\
             {inv_bal_row}\
           </tbody>\
         </table>\
         <div style=\"margin-top:14px;font-size:11px;color:#52657f;\">{terms}</div>\
         <div class=\"sigs\">\
           <div class=\"sig-line\">Paid By (Guest)</div>\
           <div class=\"sig-line\">Received By (Authorized Staff)</div>\
         </div>\
         <div class=\"foot\">\
           <span>Official payment receipt generated offline by STAYCORE PMS.</span>\
           <span class=\"mono\">Printed: {gen}</span>\
         </div>\
         </div></div></body></html>",
        title = escape_html(&format!("Receipt {}", data.receipt_no)),
        page = paper.css_page_size(),
        sheet_max = sheet_max,
        badge_bg = badge_bg,
        badge_bd = badge_bd,
        badge_fg = badge_fg,
        logo = logo_html,
        prop = escape_html(&data.letterhead.name),
        reg = reg_html,
        addr = addr_html,
        contact = contact_html,
        rcp_no = escape_html(&data.receipt_no),
        pay_date = escape_html(&data.payment_date),
        stamp = stamp_txt,
        guest = escape_html(&data.guest_name),
        guest_code = guest_code_html,
        guest_phone = guest_phone_html,
        inv_no = escape_html(inv_no),
        res_no = escape_html(res_no),
        room_lbl = escape_html(room_lbl),
        method = escape_html(method_lbl),
        cur = escape_html(&data.base_currency_code),
        ref_lbl = escape_html(ref_lbl),
        base_amt = escape_html(&base_amt_s),
        pay_kind = if data.is_deposit { "Security / Advance Deposit" } else { "Invoice Settlement Payment" },
        fx_detail = fx_detail,
        inv_total_row = inv_total_row,
        inv_bal_row = inv_bal_row,
        terms = terms_html,
        gen = escape_html(data.generated_at.get(0..19).unwrap_or(&data.generated_at)),
    )
}

/// Renders a polished, XSS-safe printable management report (`A4`/`A5`/`Letter`/`Thermal`).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn render_report_html(
    paper: PaperSize,
    title: &str,
    subtitle: &str,
    letterhead: &PropertyLetterhead,
    period_label: &str,
    currency_code: &str,
    generated_at: &str,
    kpis: &[ReportKpi],
    headers: &[&str],
    rows: &[Vec<String>],
    right_align_cols: &[usize],
    metric_note: &str,
) -> String {
    let sheet_max = match paper {
        PaperSize::A5 => "148mm",
        PaperSize::Letter => "210mm",
        PaperSize::Thermal80mm => "76mm",
        PaperSize::Thermal58mm => "54mm",
        PaperSize::A4 => "198mm",
    };
    let (logo_html, reg_html, addr_html, contact_html) = render_letterhead_block(letterhead);

    let kpi_html = if kpis.is_empty() {
        String::new()
    } else {
        let mut cards = String::new();
        for k in kpis {
            let (bg, bd, fg) = match k.tone.as_str() {
                "green" => ("#effdf4", "#86d6a0", "#14532d"),
                "yellow" => ("#fffbeb", "#fcd34d", "#92400e"),
                "red" => ("#fef2f2", "#fca5a5", "#991b1b"),
                "purple" => ("#f5f3ff", "#c4b5fd", "#5b21b6"),
                _ => ("#eff6ff", "#93c5fd", "#1e3a8a"),
            };
            cards.push_str(&format!(
                "<div class=\"kpi\" style=\"background:{bg};border-color:{bd};color:{fg};\">\
                 <div class=\"kpi-lbl\">{}</div><div class=\"kpi-val\">{}</div></div>",
                escape_html(&k.label),
                escape_html(&k.value),
            ));
        }
        format!("<div class=\"kpi-grid\">{cards}</div>")
    };

    let mut thead = String::new();
    for (idx, h) in headers.iter().enumerate() {
        let cls = if right_align_cols.contains(&idx) {
            " class=\"r\""
        } else {
            ""
        };
        thead.push_str(&format!("<th{cls}>{}</th>", escape_html(h)));
    }
    let mut tbody = String::new();
    if rows.is_empty() {
        let span = headers.len().max(1);
        tbody.push_str(&format!(
            "<tr><td colspan=\"{span}\" style=\"text-align:center;color:#64748b;padding:18px;\">No records found for the selected period.</td></tr>"
        ));
    } else {
        for (ri, row) in rows.iter().enumerate() {
            let bg = if ri % 2 == 1 {
                " style=\"background:#f8fafd;\""
            } else {
                ""
            };
            tbody.push_str(&format!("<tr{bg}>"));
            for (ci, cell) in row.iter().enumerate() {
                let cls = if right_align_cols.contains(&ci) {
                    " class=\"r mono\""
                } else {
                    ""
                };
                tbody.push_str(&format!("<td{cls}>{}</td>", escape_html(cell)));
            }
            tbody.push_str("</tr>");
        }
    }

    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>\
         @page {{ size: {page}; margin: 10mm; }}\
         * {{ box-sizing: border-box; -webkit-print-color-adjust: exact; print-color-adjust: exact; }}\
         body {{ margin: 0; padding: 16px 10px; background: #e6ebf2; font-family: 'Segoe UI', system-ui, sans-serif; color: #162436; font-size: 11.5px; line-height: 1.4; }}\
         .sheet {{ max-width: {sheet_max}; margin: 0 auto; background: #fff; border: 1px solid #cfd9e6; border-radius: 6px; overflow: hidden; box-shadow: 0 6px 24px rgba(15,35,70,.09); }}\
         .accent {{ height: 6px; background: linear-gradient(90deg, #1a56db 0%, #0f3d9e 100%); }}\
         .inner {{ padding: 20px 24px 16px; }}\
         .head {{ display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; padding-bottom: 12px; border-bottom: 2px solid #e2eaf4; }}\
         .brand {{ font-size: 17px; font-weight: 800; color: #0f2c59; }}\
         .brand-sub {{ font-size: 10.5px; color: #52657f; margin-top: 2px; }}\
         .rpt-right {{ text-align: right; }}\
         .rpt-title {{ font-size: 17px; font-weight: 800; color: #1a56db; margin: 0; }}\
         .rpt-sub {{ font-size: 10.5px; color: #475569; margin-top: 3px; }}\
         .kpi-grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 8px; margin: 14px 0; break-inside: avoid; }}\
         .kpi {{ border: 1px solid #dce5f2; border-radius: 5px; padding: 8px 10px; }}\
         .kpi-lbl {{ font-size: 9.5px; font-weight: 700; text-transform: uppercase; letter-spacing: .04em; opacity: .82; }}\
         .kpi-val {{ font-size: 14.5px; font-weight: 800; margin-top: 2px; font-family: 'Cascadia Mono','Consolas',monospace; }}\
         table {{ width: 100%; border-collapse: collapse; margin-top: 10px; }}\
         tr {{ break-inside: avoid; }}\
         th {{ background: #1a56db; color: #fff; font-size: 10.5px; font-weight: 700; text-transform: uppercase; letter-spacing: .03em; padding: 7px 8px; text-align: left; }}\
         td {{ padding: 6px 8px; border-bottom: 1px solid #e4ecf5; font-size: 11px; vertical-align: top; }}\
         .r {{ text-align: right; }} .mono {{ font-family: 'Cascadia Mono','Consolas',monospace; white-space: nowrap; }}\
         .note {{ margin-top: 14px; padding: 8px 10px; background: #f8fafc; border-left: 3px solid #93c5fd; font-size: 10px; color: #475569; break-inside: avoid; }}\
         .foot {{ margin-top: 14px; padding-top: 8px; border-top: 1px dashed #cbd5e1; display: flex; justify-content: space-between; font-size: 9.5px; color: #64748b; break-inside: avoid; }}\
         @media print {{ html, body {{ background: #fff; padding: 0; margin: 0; }} .sheet {{ border: none; border-radius: 0; box-shadow: none; width: 100%; max-width: 100%; }} .inner {{ padding: 10px 8px; }} }}\
         </style></head>\
         <body><div class=\"sheet\"><div class=\"accent\"></div><div class=\"inner\">\
         <div class=\"head\">\
           <div style=\"display:flex;align-items:flex-start;gap:12px;\">\
             {logo}\
             <div>\
               <div class=\"brand\">{prop}</div>\
               {reg}\
               <div class=\"brand-sub\">{addr}{contact}</div>\
             </div>\
           </div>\
           <div class=\"rpt-right\">\
             <h1 class=\"rpt-title\">{title}</h1>\
             <div class=\"rpt-sub\">{subtitle}</div>\
             <div class=\"rpt-sub\"><strong>Period:</strong> {period} &nbsp;|&nbsp; <strong>Currency:</strong> {cur}</div>\
           </div>\
         </div>\
         {kpi_html}\
         <table><thead><tr>{thead}</tr></thead><tbody>{tbody}</tbody></table>\
         <div class=\"note\">{note}</div>\
         <div class=\"foot\">\
           <span>STAYCORE Offline PMS · Report &amp; Document Center ({row_count} record(s))</span>\
           <span class=\"mono\">Generated: {gen}</span>\
         </div>\
         </div></div></body></html>",
        title = escape_html(title),
        page = paper.css_page_size(),
        sheet_max = sheet_max,
        logo = logo_html,
        prop = escape_html(&letterhead.name),
        reg = reg_html,
        addr = addr_html,
        contact = contact_html,
        subtitle = escape_html(subtitle),
        period = escape_html(period_label),
        cur = escape_html(currency_code),
        kpi_html = kpi_html,
        thead = thead,
        tbody = tbody,
        note = escape_html(metric_note),
        row_count = rows.len(),
        gen = escape_html(generated_at.get(0..19).unwrap_or(generated_at)),
    )
}

/// Renders an XSS-safe printable HTML document for STAYCORE Print & Report Center.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn render_printable_html(
    paper: PaperSize,
    title: &str,
    property_name: &str,
    period_label: &str,
    currency_code: &str,
    generated_at: &str,
    metric_note: &str,
    headers: &[&str],
    rows: &[Vec<String>],
    footer_terms: &str,
) -> String {
    let mut thead = String::new();
    for h in headers {
        thead.push_str("<th>");
        thead.push_str(&escape_html(h));
        thead.push_str("</th>");
    }
    let mut tbody = String::new();
    for row in rows {
        tbody.push_str("<tr>");
        for cell in row {
            tbody.push_str("<td>");
            tbody.push_str(&escape_html(cell));
            tbody.push_str("</td>");
        }
        tbody.push_str("</tr>");
    }
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title>\
         <style>@page {{ size: {page}; margin: 10mm; }} \
         body {{ font-family: 'Segoe UI', system-ui, sans-serif; color: #111; font-size: 12px; }} \
         h1 {{ font-size: 18px; margin: 0 0 4px; }} \
         .meta {{ color: #444; font-size: 11px; margin-bottom: 12px; }} \
         table {{ width: 100%; border-collapse: collapse; margin-top: 8px; }} \
         th, td {{ border: 1px solid #ccc; padding: 6px; text-align: left; }} \
         th {{ background: #f2f4f7; }} \
         .note {{ margin-top: 12px; font-size: 10px; color: #555; }}</style></head>\
         <body><h1>{title}</h1>\
         <div class=\"meta\"><strong>{prop}</strong> | Period: {period} | Currency: {cur} | Generated: {gen}</div>\
         <table><thead><tr>{thead}</tr></thead><tbody>{tbody}</tbody></table>\
         <div class=\"note\">{note}<br>{terms}</div></body></html>",
        title = escape_html(title),
        page = paper.css_page_size(),
        prop = escape_html(property_name),
        period = escape_html(period_label),
        cur = escape_html(currency_code),
        gen = escape_html(generated_at),
        thead = thead,
        tbody = tbody,
        note = escape_html(metric_note),
        terms = escape_html(footer_terms),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutralizes_formula_prefixes() {
        assert_eq!(
            sanitize_csv_cell("=CMD|' /C calc'!A0"),
            "'=CMD|' /C calc'!A0"
        );
        assert_eq!(sanitize_csv_cell("Room 101"), "Room 101");
    }

    #[test]
    fn escapes_html_xss_and_formats_money() {
        let html = render_printable_html(
            PaperSize::A4,
            "Invoice",
            "<script>alert(1)</script>",
            "2026-12-24",
            "MYR",
            "2026-12-24T08:00:00+08:00",
            "Operational summary only",
            &["Item", "Amount"],
            &[vec!["Room 101".to_owned(), format_minor_units(15050, 2)]],
            "Thank you",
        );
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("150.50"));
        assert_eq!(format_minor_units(-505, 2), "-5.05");
        assert_eq!(format_minor_units(1000, 0), "1000");
    }

    #[test]
    fn renders_receipt_and_styled_report_safely() {
        let lh = PropertyLetterhead {
            name: "Grand <Hotel>".to_owned(),
            phone: Some("+60 3-1234 5678".to_owned()),
            reg_no: Some("202601001234".to_owned()),
            ..PropertyLetterhead::default()
        };
        let rcp = ReceiptPrintData {
            receipt_no: "RCP-2026-00001".to_owned(),
            payment_date: "2026-12-24".to_owned(),
            status: "posted".to_owned(),
            is_deposit: false,
            payment_method: "bank_transfer".to_owned(),
            reference_no: Some("MBB-9988".to_owned()),
            invoice_no: Some("INV-2026-00001".to_owned()),
            reservation_no: Some("RES-2026-00001".to_owned()),
            room_label: Some("101 (Deluxe)".to_owned()),
            guest_name: "Ali <b>Bin</b>".to_owned(),
            guest_code: Some("GST-0001".to_owned()),
            guest_phone: None,
            original_currency_code: "USD".to_owned(),
            original_amount_minor: 5000,
            original_exponent: 2,
            fx_rate_scaled: 445_000_000,
            base_currency_code: "MYR".to_owned(),
            base_amount_minor: 22_250,
            base_exponent: 2,
            invoice_total_minor: Some(43_200),
            invoice_balance_minor: Some(20_950),
            letterhead: lh.clone(),
            generated_at: "2026-12-24T10:00:00Z".to_owned(),
        };
        let a4_rcp = render_receipt_html(PaperSize::A4, &rcp);
        assert!(a4_rcp.contains("OFFICIAL RECEIPT"));
        assert!(a4_rcp.contains("Grand &lt;Hotel&gt;"));
        assert!(a4_rcp.contains("Ali &lt;b&gt;Bin&lt;/b&gt;"));
        assert!(a4_rcp.contains("4.45"));
        assert!(a4_rcp.contains("222.50"));
        assert!(a4_rcp.contains("209.50"));

        let th_rcp = render_receipt_html(PaperSize::Thermal80mm, &rcp);
        assert!(th_rcp.contains("80mm auto"));
        assert!(th_rcp.contains("RCP-2026-00001"));

        let rpt = render_report_html(
            PaperSize::A4,
            "Revenue Report",
            "Billed invoices",
            &lh,
            "2026-12-01 to 2026-12-31",
            "MYR",
            "2026-12-24T10:00:00Z",
            &[ReportKpi {
                label: "Total Billed".to_owned(),
                value: "RM 1,500.00".to_owned(),
                tone: "blue".to_owned(),
            }],
            &["Invoice", "Amount"],
            &[vec!["INV-2026-00001".to_owned(), "RM 1,500.00".to_owned()]],
            &[1],
            "Operational summary.",
        );
        assert!(rpt.contains("Revenue Report"));
        assert!(rpt.contains("Grand &lt;Hotel&gt;"));
        assert!(rpt.contains("RM 1,500.00"));
    }
}
