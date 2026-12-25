//! Screenshot 4: Billing & Payment — Invoices table, Invoice Items / Payment History split,
//! colored Totals box, Right Invoice Details / Payment Summary / polished Quick Actions.

use crate::icons::PmsIcon;
use crate::state::AppCtx;
use crate::ui::{
    format_minor, item_type_label, parse_decimal_minor, parse_fx_scaled, payment_method_label,
    payment_record_pill, PaymentBadge,
};
use dioxus::prelude::*;
use staycore_app::dto::InvoiceItemDto;
use staycore_report::PaperSize;

/// Computes exact integer percentage (`bp` = basis points, e.g. `1000` = `10.00%`) using Round Half Up.
fn calc_pct_discount(base_minor: i64, pct_bp: i64) -> i64 {
    if base_minor <= 0 || pct_bp <= 0 {
        return 0;
    }
    let clamped_bp = pct_bp.min(10_000);
    let num = i128::from(base_minor) * i128::from(clamped_bp) + 5_000;
    i64::try_from(num / 10_000).unwrap_or(base_minor)
}

fn paper_from_key(key: &str) -> PaperSize {
    match key {
        "a5" => PaperSize::A5,
        "letter" => PaperSize::Letter,
        "t80" => PaperSize::Thermal80mm,
        "t58" => PaperSize::Thermal58mm,
        _ => PaperSize::A4,
    }
}

/// Billing & Payment matching Screenshot 4 with complete & tidied Quick Actions.
#[component]
pub fn BillingView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut top_tab = use_signal(|| "invoices".to_owned());
    let mut bottom_tab = use_signal(|| "items".to_owned());
    let mut filter_status = use_signal(String::new);
    let mut search = use_signal(String::new);
    let mut selected_inv_id = use_signal(String::new);

    let mut show_create_inv = use_signal(|| false);
    let mut ci_res_id = use_signal(String::new);

    // Record Payment modal
    let mut show_pay = use_signal(|| false);
    let mut pay_method = use_signal(|| "cash".to_owned());
    let mut pay_amount = use_signal(String::new);
    let mut pay_ref = use_signal(String::new);
    let mut pay_is_deposit = use_signal(|| false);
    let mut pay_foreign = use_signal(|| false);
    let mut pay_cur = use_signal(|| "USD".to_owned());
    let mut pay_fx = use_signal(|| "4.45".to_owned());

    // Add Folio Charge modal
    let mut show_charge = use_signal(|| false);
    let mut chg_desc = use_signal(|| "Breakfast".to_owned());
    let mut chg_qty = use_signal(|| "1".to_owned());
    let mut chg_unit = use_signal(|| "25.00".to_owned());

    // Apply Discount modal (% or Fixed Amount)
    let mut show_disc = use_signal(|| false);
    let mut disc_mode = use_signal(|| "percent".to_owned());
    let mut disc_desc = use_signal(|| "Special Discount".to_owned());
    let mut disc_pct = use_signal(|| "10".to_owned());
    let mut disc_amt = use_signal(|| "20.00".to_owned());

    // Issue Refund modal
    let mut show_refund = use_signal(|| false);
    let mut ref_pay_id = use_signal(String::new);
    let mut ref_method = use_signal(String::new);
    let mut ref_amt = use_signal(String::new);
    let mut ref_reason = use_signal(String::new);

    // Print Invoice Preview modal
    let mut print_paper = use_signal(|| "a4".to_owned());
    let mut print_inv_id = use_signal(|| None::<String>);
    let mut print_html = use_signal(|| None::<String>);

    // Sync top_tab when user navigates via sidebar tree children
    use_effect(move || {
        let sub = ctx.sub_tab.read().clone();
        if matches!(
            sub.as_str(),
            "invoices" | "payments" | "transactions" | "refunds" | "folio"
        ) {
            top_tab.set(sub);
        }
    });

    let properties = ctx.properties.read().clone();
    let reservations = ctx.reservations.read().clone();
    let invoices = ctx.invoices.read().clone();
    let payments = ctx.payments.read().clone();
    let refunds = ctx.refunds.read().clone();
    let currencies = ctx.currencies.read().clone();
    let active_prop = ctx.active_property_id.read().clone().unwrap_or_default();

    let fst = filter_status.read().clone();
    let q = search.read().to_ascii_lowercase();
    let filtered: Vec<_> = invoices
        .iter()
        .filter(|i| {
            (fst.is_empty() || i.payment_status == fst)
                && (q.is_empty()
                    || i.invoice_no.to_ascii_lowercase().contains(&q)
                    || i.guest_name.to_ascii_lowercase().contains(&q))
        })
        .cloned()
        .collect();

    let sel_inv = filtered
        .iter()
        .find(|i| i.id == *selected_inv_id.read())
        .or_else(|| filtered.first())
        .cloned();

    let inv_items: Vec<InvoiceItemDto> = match (&sel_inv, ctx.token_opt()) {
        (Some(inv), Some(tok)) => ctx
            .svc()
            .list_invoice_items(&tok, &inv.id)
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let inv_payments: Vec<_> = match &sel_inv {
        Some(inv) => payments
            .iter()
            .filter(|p| p.invoice_id.as_deref() == Some(inv.id.as_str()) && p.status == "posted")
            .cloned()
            .collect(),
        None => Vec::new(),
    };

    // Action enablement rules
    let can_modify_inv = sel_inv.as_ref().is_some_and(|i| i.status != "voided");
    let can_pay_inv = sel_inv
        .as_ref()
        .is_some_and(|i| i.status != "voided" && i.outstanding_minor > 0);
    let can_refund_inv = !inv_payments.is_empty();

    let sel_for_print = sel_inv.clone();
    let sel_for_print2 = sel_inv.clone();
    let sel_for_pay = sel_inv.clone();
    let sel_for_pay_btn = sel_inv.clone();
    let sel_for_charge = sel_inv.clone();
    let sel_for_charge_modal = sel_inv.clone();
    let inv_items_modal = inv_items.clone();
    let sel_for_disc = sel_inv.clone();
    let sel_for_disc_modal = sel_inv.clone();
    let sel_for_refund_modal = sel_inv.clone();
    let inv_payments_btn = inv_payments.clone();
    let inv_payments_modal = inv_payments.clone();
    let inv_payments_submit = inv_payments.clone();
    let refunds_for_calc = refunds.clone();
    let refunds_for_modal = refunds.clone();
    let refunds_for_modal_list = refunds.clone();
    let invoices_for_refunds_tab = invoices.clone();

    let submit_create_inv = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let rid = {
            let cur = ci_res_id.read().clone();
            if cur.is_empty() {
                ctx.reservations
                    .read()
                    .first()
                    .map(|r| r.id.clone())
                    .unwrap_or_default()
            } else {
                cur
            }
        };
        if rid.is_empty() {
            ctx.notify("error", "Create a reservation first.");
            return;
        }
        match ctx
            .svc()
            .create_invoice_from_reservation(&tok, &rid, 0, None, 0)
        {
            Ok(inv) => {
                selected_inv_id.set(inv.id);
                show_create_inv.set(false);
                ctx.refresh();
                ctx.notify("success", format!("Invoice {} created.", inv.invoice_no));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_pay = move |ev: Event<FormData>| {
        ev.prevent_default();
        let (Some(tok), Some(inv)) = (ctx.token_opt(), sel_for_pay.clone()) else {
            return;
        };
        let is_fx = *pay_foreign.read();
        let use_cur = if is_fx {
            pay_cur.read().clone()
        } else {
            inv.currency_code.clone()
        };
        let exp = ctx
            .currencies
            .read()
            .iter()
            .find(|c| c.code == use_cur)
            .map_or(2, |c| usize::from(c.minor_unit_exponent));
        let amt_raw = pay_amount.read().clone();
        let Some(minor) = parse_decimal_minor(&amt_raw, exp) else {
            ctx.notify("error", "Enter a valid payment amount (e.g. 150.00).");
            return;
        };
        if minor <= 0 {
            ctx.notify("error", "Payment amount must be greater than zero.");
            return;
        }
        let fx = if is_fx {
            let fx_raw = pay_fx.read().clone();
            match parse_fx_scaled(&fx_raw) {
                Some(v) => v,
                None => {
                    ctx.notify("error", "Enter a valid FX rate (e.g. 4.45).");
                    return;
                }
            }
        } else {
            100_000_000
        };
        let method_v = pay_method.read().clone();
        let is_dep = *pay_is_deposit.read();
        let rf = pay_ref.read().clone();
        let rf_opt = if rf.trim().is_empty() {
            None
        } else {
            Some(rf.trim())
        };
        match ctx.svc().record_payment(
            &tok, &inv.id, &method_v, &use_cur, minor, fx, is_dep, rf_opt,
        ) {
            Ok(p) => {
                show_pay.set(false);
                pay_amount.set(String::new());
                pay_ref.set(String::new());
                pay_is_deposit.set(false);
                pay_foreign.set(false);
                bottom_tab.set("history".to_owned());
                ctx.refresh();
                ctx.notify("success", format!("Receipt {} recorded.", p.receipt_no));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_charge = move |ev: Event<FormData>| {
        ev.prevent_default();
        let (Some(tok), Some(inv)) = (ctx.token_opt(), sel_for_charge.clone()) else {
            return;
        };
        let desc_v = chg_desc.read().clone();
        if desc_v.trim().is_empty() {
            ctx.notify("error", "Charge description is required.");
            return;
        }
        let qty = chg_qty.read().trim().parse::<i64>().unwrap_or(0);
        if qty <= 0 {
            ctx.notify("error", "Quantity must be at least 1.");
            return;
        }
        let unit_raw = chg_unit.read().clone();
        let Some(unit) = parse_decimal_minor(&unit_raw, 2).filter(|v| *v > 0) else {
            ctx.notify("error", "Enter a valid positive unit price.");
            return;
        };
        match ctx
            .svc()
            .add_invoice_charge(&tok, &inv.id, desc_v.trim(), qty, unit)
        {
            Ok(()) => {
                chg_desc.set(String::new());
                chg_qty.set("1".to_owned());
                chg_unit.set(String::new());
                bottom_tab.set("items".to_owned());
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!("Added '{}' to {}.", desc_v.trim(), inv.invoice_no),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_disc = move |ev: Event<FormData>| {
        ev.prevent_default();
        let (Some(tok), Some(inv)) = (ctx.token_opt(), sel_for_disc.clone()) else {
            return;
        };
        let mode_v = disc_mode.read().clone();
        let desc_v = disc_desc.read().clone();
        let (minor, label) = if mode_v == "percent" {
            let pct_raw = disc_pct.read().clone();
            let Some(pct_bp) = parse_decimal_minor(&pct_raw, 2).filter(|v| *v > 0 && *v <= 10_000)
            else {
                ctx.notify("error", "Enter a valid percentage between 0.01 and 100.");
                return;
            };
            let calc = calc_pct_discount(inv.subtotal_minor, pct_bp);
            let final_lbl = if desc_v.trim().is_empty() {
                format!("Discount ({pct_raw}%)")
            } else {
                format!("{} ({pct_raw}%)", desc_v.trim())
            };
            (calc, final_lbl)
        } else {
            let amt_raw = disc_amt.read().clone();
            let Some(v) = parse_decimal_minor(&amt_raw, 2).filter(|v| *v > 0) else {
                ctx.notify("error", "Enter a valid positive discount amount.");
                return;
            };
            let final_lbl = if desc_v.trim().is_empty() {
                "Discount".to_owned()
            } else {
                desc_v.trim().to_owned()
            };
            (v, final_lbl)
        };
        if minor <= 0 || minor > inv.subtotal_minor {
            ctx.notify("error", "Discount cannot exceed invoice subtotal.");
            return;
        }
        match ctx
            .svc()
            .apply_invoice_discount(&tok, &inv.id, &label, minor)
        {
            Ok(()) => {
                show_disc.set(false);
                bottom_tab.set("items".to_owned());
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Discount {} applied to {}.",
                        format_minor(minor, &inv.currency_code, 2),
                        inv.invoice_no
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_refund = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let pid = ref_pay_id.read().clone();
        let Some(pay) = inv_payments_submit
            .iter()
            .find(|p| p.id == pid)
            .or_else(|| inv_payments_submit.first())
            .cloned()
        else {
            ctx.notify("error", "No posted payment found to refund.");
            return;
        };
        let already_ref: i64 = refunds_for_calc
            .iter()
            .filter(|rf| rf.payment_id == pay.id && rf.status == "posted")
            .map(|rf| rf.base_amount_minor)
            .sum();
        let max_ref = (pay.base_amount_minor - already_ref).max(0);
        let amt_raw = ref_amt.read().clone();
        let Some(minor) = parse_decimal_minor(&amt_raw, 2).filter(|v| *v > 0) else {
            ctx.notify("error", "Enter a valid positive refund amount.");
            return;
        };
        if minor > max_ref {
            ctx.notify(
                "error",
                format!(
                    "Refund exceeds remaining refundable amount ({}).",
                    format_minor(max_ref, &pay.base_currency_code, 2)
                ),
            );
            return;
        }
        let reason_v = ref_reason.read().clone();
        if reason_v.trim().is_empty() {
            ctx.notify("error", "Refund reason is required.");
            return;
        }
        let meth_raw = ref_method.read().clone();
        let meth_opt = if meth_raw.trim().is_empty() {
            None
        } else {
            Some(meth_raw.as_str())
        };
        match ctx
            .svc()
            .record_refund_with_method(&tok, &pay.id, minor, meth_opt, reason_v.trim())
        {
            Ok(_) => {
                show_refund.set(false);
                ref_amt.set(String::new());
                ref_method.set(String::new());
                ref_reason.set(String::new());
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Refund of {} issued against receipt {}.",
                        format_minor(minor, &pay.base_currency_code, 2),
                        pay.receipt_no
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let mut open_print = move |inv_id: String, paper_key: &str| {
        let Some(tok) = ctx.token_opt() else { return };
        match ctx
            .svc()
            .generate_invoice_preview(&tok, &inv_id, paper_from_key(paper_key))
        {
            Ok(pr) => {
                print_inv_id.set(Some(inv_id));
                print_html.set(Some(pr.html));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let cur_top = top_tab.read().clone();
    let cur_bottom = bottom_tab.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "billing", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "Billing & Payment" }
                    p { class: "pms-page-sub", "Manage guest billing, invoices, payments and folio charges." }
                }
            }
            div { class: "pms-prop-pill",
                span { "Property :" }
                select {
                    class: "pms-select",
                    style: "min-width:205px;",
                    value: "{active_prop}",
                    onchange: move |e| {
                        let v = e.value();
                        ctx.active_property_id.set(if v.is_empty() { None } else { Some(v) });
                        ctx.refresh();
                    },
                    option { value: "", "All Properties" }
                    for pr in properties { option { value: "{pr.id}", "{pr.name}" } }
                }
            }
        }

        div { class: "pms-subtabs-row",
            div { class: "pms-subtabs",
                for (k, lbl) in [
                    ("invoices", "Invoices / Billing"),
                    ("payments", "Payments"),
                    ("transactions", "Payment Transactions"),
                    ("refunds", "Refunds"),
                    ("folio", "Folio (Guest Charges)"),
                ] {
                    button {
                        class: if cur_top == k { "pms-subtab active" } else { "pms-subtab" },
                        onclick: move |_| {
                            top_tab.set(k.to_owned());
                            ctx.sub_tab.set(k.to_owned());
                        },
                        "{lbl}"
                    }
                }
            }
            div { class: "pms-row",
                button { class: "pms-btn pms-btn-primary", onclick: move |_| show_create_inv.set(true), "+ Create Invoice" }
                button {
                    class: "pms-btn",
                    disabled: sel_for_print.is_none(),
                    onclick: move |_| {
                        if let Some(inv) = sel_for_print.clone() {
                            let pk = print_paper.read().clone();
                            open_print(inv.id, &pk);
                        }
                    },
                    PmsIcon { name: "print", size: 14 }
                    "Print"
                }
            }
        }

        div { class: "pms-split-right",
            div { style: "display:flex; flex-direction:column; gap:10px; min-width:0;",
                if cur_top == "payments" || cur_top == "transactions" {
                    div { class: "pms-table-wrap",
                        table { class: "pms-table",
                            thead { tr { th { "Receipt No." } th { "Date" } th { "Method" } th { "Ref No." } th { "Original" } th { "Base" } th { "Status" } } }
                            tbody {
                                if payments.is_empty() {
                                    tr { td { colspan: "7", class: "pms-empty", "No payments recorded yet." } }
                                } else {
                                    for p in payments {
                                        {
                                            let orig_s = format_minor(p.original_amount_minor, &p.original_currency_code, 2);
                                            let base_s = format_minor(p.base_amount_minor, &p.base_currency_code, 2);
                                            let ref_s = p.reference_no.clone().unwrap_or_else(|| "-".to_owned());
                                            let meth_s = payment_method_label(&p.payment_method);
                                            let (st_cls, st_lbl) = payment_record_pill(&p.status);
                                            rsx! {
                                                tr {
                                                    td { class: "mono", "{p.receipt_no}" }
                                                    td { class: "mono", "{p.payment_date}" }
                                                    td { "{meth_s}" }
                                                    td { class: "mono", "{ref_s}" }
                                                    td { class: "mono", "{orig_s}" }
                                                    td { class: "mono", strong { "{base_s}" } }
                                                    td { span { class: "pms-badge {st_cls}", "{st_lbl}" } }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else if cur_top == "refunds" {
                    {
                        let total_ref_sum: i64 = refunds.iter().map(|rf| rf.base_amount_minor).sum();
                        let cur_lbl = refunds
                            .first()
                            .map_or("MYR", |rf| rf.base_currency_code.as_str());
                        let total_ref_s = format_minor(total_ref_sum, cur_lbl, 2);
                        let ref_count = refunds.len();
                        rsx! {
                            div { class: "pms-card",
                                div { class: "pms-card-head",
                                    h3 { class: "pms-card-title", "Refund History ({ref_count})" }
                                    strong { class: "mono", style: "color:#dc2626;", "Total Refunded: {total_ref_s}" }
                                }
                                div { class: "pms-table-wrap",
                                    table { class: "pms-table",
                                        thead { tr { th { "Refund No." } th { "Date" } th { "Invoice" } th { "Method" } th { "Amount" } th { "Reason" } } }
                                        tbody {
                                            if refunds.is_empty() {
                                                tr { td { colspan: "6", class: "pms-empty", "No refunds issued yet." } }
                                            } else {
                                                for rf in refunds {
                                                    {
                                                        let amt_s = format_minor(rf.base_amount_minor, &rf.base_currency_code, 2);
                                                        let rmeth_s = payment_method_label(&rf.refund_method);
                                                        let inv_no_s = rf
                                                            .invoice_id
                                                            .as_deref()
                                                            .and_then(|iid| invoices_for_refunds_tab.iter().find(|i| i.id == iid))
                                                            .map_or_else(|| "-".to_owned(), |i| i.invoice_no.clone());
                                                        rsx! {
                                                            tr {
                                                                td { class: "mono", "{rf.refund_no}" }
                                                                td { class: "mono", "{rf.refund_date}" }
                                                                td { class: "mono", "{inv_no_s}" }
                                                                td { "{rmeth_s}" }
                                                                td { class: "mono", strong { style: "color:#dc2626;", "{amt_s}" } }
                                                                td { "{rf.reason}" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else if cur_top == "folio" {
                    div { class: "pms-card",
                        div { class: "pms-card-head",
                            h3 { class: "pms-card-title", "Folio (Guest Charges)" }
                            if can_modify_inv {
                                div { class: "pms-row", style: "gap:6px;",
                                    button { class: "pms-btn pms-btn-primary", onclick: move |_| show_charge.set(true), "+ Add Charge" }
                                    button { class: "pms-btn", onclick: move |_| show_disc.set(true), "% Apply Discount" }
                                }
                            }
                        }
                        if let Some(inv) = sel_inv.clone() {
                            p { class: "pms-page-sub", "Showing folio lines for {inv.invoice_no} — {inv.guest_name}" }
                            div { class: "pms-table-wrap",
                                table { class: "pms-table",
                                    thead { tr { th { "No." } th { "Type" } th { "Description" } th { "Qty" } th { "Unit Price" } th { "Amount" } th { "Action" } } }
                                    tbody {
                                        for (i, it) in inv_items.iter().enumerate() {
                                            {
                                                let unit_s = format_minor(it.unit_amount_minor, "", 2);
                                                let line_s = format_minor(it.line_total_minor, "", 2);
                                                let type_s = item_type_label(&it.item_type);
                                                let removable = can_modify_inv && matches!(it.item_type.as_str(), "extra_charge" | "discount" | "adjustment");
                                                let iid_rm = inv.id.clone();
                                                let item_id_rm = it.id.clone();
                                                let desc_rm = it.description.clone();
                                                rsx! {
                                                    tr {
                                                        td { "{i + 1}" }
                                                        td { span { class: "pms-badge c-blue", "{type_s}" } }
                                                        td { "{it.description}" }
                                                        td { class: "mono", "{it.quantity}" }
                                                        td { class: "mono", "{unit_s}" }
                                                        td { class: "mono", strong { "{line_s}" } }
                                                        td {
                                                            if removable {
                                                                button {
                                                                    class: "pms-btn pms-btn-danger",
                                                                    style: "height:24px; padding:0 8px; font-size:11px;",
                                                                    onclick: move |_| {
                                                                        let Some(tok) = ctx.token_opt() else { return };
                                                                        match ctx.svc().remove_invoice_item(&tok, &iid_rm, &item_id_rm) {
                                                                            Ok(()) => {
                                                                                ctx.refresh();
                                                                                ctx.notify("success", format!("Removed '{desc_rm}'."));
                                                                            }
                                                                            Err(e) => ctx.notify("error", e.to_string()),
                                                                        }
                                                                    },
                                                                    "Remove"
                                                                }
                                                            } else {
                                                                span { style: "color:#94a3b8; font-size:11px;", "—" }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            div { class: "pms-empty", "Select an invoice to view or manage folio charges." }
                        }
                    }
                } else {
                    div { class: "pms-filterbar",
                        span { class: "pms-filter-lbl", "Status :" }
                        select { class: "pms-select", value: "{fst}", onchange: move |e| filter_status.set(e.value()),
                            option { value: "", "All Status" }
                            option { value: "fully_paid", "Paid" }
                            option { value: "partial", "Partial" }
                            option { value: "unpaid", "Unpaid" }
                            option { value: "refunded", "Refunded" }
                        }
                        input { class: "pms-input", style: "flex:1;", placeholder: "Search by invoice no. or guest name...", value: "{search}", oninput: move |e| search.set(e.value()) }
                    }

                    div { class: "pms-table-wrap",
                        table { class: "pms-table",
                            thead {
                                tr {
                                    th { "No." }
                                    th { "Invoice No." }
                                    th { "Guest Name" }
                                    th { "Issue Date" }
                                    th { "Amount" }
                                    th { "Paid" }
                                    th { "Balance" }
                                    th { "Status" }
                                }
                            }
                            tbody {
                                if filtered.is_empty() {
                                    tr { td { colspan: "8", class: "pms-empty", "No invoices yet. Click '+ Create Invoice'." } }
                                } else {
                                    for (idx, inv) in filtered.iter().enumerate() {
                                        {
                                            let iid = inv.id.clone();
                                            let is_sel = sel_inv.as_ref().is_some_and(|s| s.id == inv.id);
                                            let tot_s = format_minor(inv.total_minor, "", 2);
                                            let paid_s = format_minor(inv.gross_paid_minor - inv.refunded_minor, "", 2);
                                            let bal_s = format_minor(inv.outstanding_minor, "", 2);
                                            rsx! {
                                                tr { class: if is_sel { "selected" } else { "" }, onclick: move |_| selected_inv_id.set(iid.clone()),
                                                    td { "{idx + 1}" }
                                                    td { class: "mono", "{inv.invoice_no}" }
                                                    td { strong { "{inv.guest_name}" } }
                                                    td { class: "mono", "{inv.issue_date}" }
                                                    td { class: "mono", "{tot_s}" }
                                                    td { class: "mono", "{paid_s}" }
                                                    td { class: "mono", strong { "{bal_s}" } }
                                                    td { PaymentBadge { status: inv.payment_status.clone() } }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Bottom Split: Invoice Items / Payment History + Colored Summary Box
                    if let Some(inv) = sel_inv.clone() {
                        div { class: "pms-card",
                            div { class: "pms-subtabs",
                                button { class: if cur_bottom == "items" { "pms-subtab active" } else { "pms-subtab" }, onclick: move |_| bottom_tab.set("items".to_owned()), "Invoice Items" }
                                button { class: if cur_bottom == "history" { "pms-subtab active" } else { "pms-subtab" }, onclick: move |_| bottom_tab.set("history".to_owned()), "Payment History" }
                            }
                            div { style: "display:grid; grid-template-columns:1fr auto; gap:12px; align-items:start;",
                                if cur_bottom == "items" {
                                    div { class: "pms-table-wrap",
                                        table { class: "pms-table",
                                            thead { tr { th { "No." } th { "Description" } th { "Qty" } th { "Unit Price" } th { "Amount" } th { "" } } }
                                            tbody {
                                                for (i, it) in inv_items.iter().enumerate() {
                                                    {
                                                        let unit_s = format_minor(it.unit_amount_minor, "", 2);
                                                        let line_s = format_minor(it.line_total_minor, "", 2);
                                                        let removable = can_modify_inv && matches!(it.item_type.as_str(), "extra_charge" | "discount" | "adjustment");
                                                        let iid_rm = inv.id.clone();
                                                        let item_id_rm = it.id.clone();
                                                        let desc_rm = it.description.clone();
                                                        rsx! {
                                                            tr {
                                                                td { "{i + 1}" }
                                                                td { "{it.description}" }
                                                                td { class: "mono", "{it.quantity}" }
                                                                td { class: "mono", "{unit_s}" }
                                                                td { class: "mono", "{line_s}" }
                                                                td {
                                                                    if removable {
                                                                        button {
                                                                            class: "pms-btn pms-btn-danger",
                                                                            style: "height:22px; padding:0 7px; font-size:10.5px;",
                                                                            onclick: move |_| {
                                                                                let Some(tok) = ctx.token_opt() else { return };
                                                                                match ctx.svc().remove_invoice_item(&tok, &iid_rm, &item_id_rm) {
                                                                                    Ok(()) => {
                                                                                        ctx.refresh();
                                                                                        ctx.notify("success", format!("Removed '{desc_rm}'."));
                                                                                    }
                                                                                    Err(e) => ctx.notify("error", e.to_string()),
                                                                                }
                                                                            },
                                                                            "Remove"
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    div { class: "pms-table-wrap",
                                        table { class: "pms-table",
                                            thead { tr { th { "Receipt" } th { "Date" } th { "Method" } th { "Amount" } } }
                                            tbody {
                                                if inv_payments.is_empty() {
                                                    tr { td { colspan: "4", class: "pms-empty", "No payments yet." } }
                                                } else {
                                                    for p in inv_payments.iter() {
                                                        {
                                                            let p_amt = format_minor(p.base_amount_minor, &p.base_currency_code, 2);
                                                            let pm_s = payment_method_label(&p.payment_method);
                                                            rsx! {
                                                                tr {
                                                                    td { class: "mono", "{p.receipt_no}" }
                                                                    td { class: "mono", "{p.payment_date}" }
                                                                    td { "{pm_s}" }
                                                                    td { class: "mono", "{p_amt}" }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }

                                {
                                    let sub_s = format_minor(inv.subtotal_minor, &inv.currency_code, 2);
                                    let dis_s = format_minor(inv.discount_minor, &inv.currency_code, 2);
                                    let tax_s = format_minor(inv.tax_minor, &inv.currency_code, 2);
                                    let tot_s = format_minor(inv.total_minor, &inv.currency_code, 2);
                                    let net_s = format_minor(inv.gross_paid_minor - inv.refunded_minor, &inv.currency_code, 2);
                                    let bal_s = format_minor(inv.outstanding_minor, &inv.currency_code, 2);
                                    rsx! {
                                        div { class: "pms-bill-totals",
                                            div { class: "pms-bill-row", span { "Subtotal :" } strong { class: "mono", "{sub_s}" } }
                                            div { class: "pms-bill-row", span { "Discount :" } strong { class: "mono", "{dis_s}" } }
                                            div { class: "pms-bill-row", span { "Tax :" } strong { class: "mono", "{tax_s}" } }
                                            div { class: "pms-bill-row pms-bill-total-blue", span { "Total Amount :" } span { class: "mono", "{tot_s}" } }
                                            div { class: "pms-bill-row pms-bill-total-green", span { "Total Paid :" } span { class: "mono", "{net_s}" } }
                                            div { class: "pms-bill-row pms-bill-total-red", span { "Balance :" } span { class: "mono", "{bal_s}" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Right Panel: Invoice Details | Payment Summary | Tidied Quick Actions
            div { style: "display:flex; flex-direction:column; gap:10px; min-width:0;",
                div { class: "pms-card",
                    div { class: "pms-card-head", h3 { class: "pms-card-title", PmsIcon { name: "log", size: 14, color: "#1a56db" } "Invoice Details" } }
                    if let Some(inv) = sel_inv.clone() {
                        div { class: "pms-kv", span { "Invoice No. :" } strong { class: "mono", "{inv.invoice_no}" } }
                        div { class: "pms-kv", span { "Guest Name :" } strong { "{inv.guest_name}" } }
                        div { class: "pms-kv", span { "Issue Date :" } strong { class: "mono", "{inv.issue_date}" } }
                        div { class: "pms-kv", span { "Status :" } PaymentBadge { status: inv.payment_status.clone() } }
                    } else {
                        div { class: "pms-empty", style: "padding:8px;", "Select an invoice." }
                    }
                }

                div { class: "pms-card",
                    div { class: "pms-card-head", h3 { class: "pms-card-title", PmsIcon { name: "coins", size: 14, color: "#1a56db" } "Payment Summary" } }
                    if let Some(inv) = sel_inv.clone() {
                        {
                            let tot_s = format_minor(inv.total_minor, &inv.currency_code, 2);
                            let net_s = format_minor(inv.gross_paid_minor - inv.refunded_minor, &inv.currency_code, 2);
                            let bal_s = format_minor(inv.outstanding_minor, &inv.currency_code, 2);
                            rsx! {
                                div { class: "pms-kv", span { "Total Amount :" } strong { class: "mono", "{tot_s}" } }
                                div { class: "pms-kv", span { "Total Paid :" } strong { class: "mono", style: "color:#15803d;", "{net_s}" } }
                                div { class: "pms-kv", span { "Balance :" } strong { class: "mono", style: "color:#dc2626;", "{bal_s}" } }
                            }
                        }
                    } else {
                        div { class: "pms-empty", style: "padding:8px;", "No invoice selected." }
                    }
                }

                div { class: "pms-card",
                    div { class: "pms-card-head", h3 { class: "pms-card-title", "Quick Actions" } }
                    div { class: "pms-qa-grid-2",
                        button {
                            class: "pms-qa-tile green",
                            disabled: !can_pay_inv,
                            title: if can_pay_inv { "Record a payment for the selected invoice" } else { "Invoice is fully paid or voided" },
                            onclick: move |_| {
                                if let Some(i) = sel_for_pay_btn.clone() {
                                    pay_amount.set(format_minor(i.outstanding_minor, "", 2));
                                    pay_ref.set(String::new());
                                    pay_is_deposit.set(false);
                                    pay_foreign.set(false);
                                    show_pay.set(true);
                                }
                            },
                            PmsIcon { name: "coins", size: 17, color: "#ffffff" }
                            "Record Payment"
                        }
                        button {
                            class: "pms-qa-tile",
                            disabled: sel_for_print2.is_none(),
                            title: "Preview and print invoice",
                            onclick: move |_| {
                                if let Some(inv) = sel_for_print2.clone() {
                                    let pk = print_paper.read().clone();
                                    open_print(inv.id, &pk);
                                }
                            },
                            PmsIcon { name: "print", size: 17, color: "#1e293b" }
                            "Print Invoice"
                        }
                    }
                    div { class: "pms-qa-grid-3",
                        button {
                            class: "pms-qa-tile pms-qa-tile-sm",
                            disabled: !can_modify_inv,
                            title: "Add extra charge item",
                            onclick: move |_| {
                                chg_desc.set("Breakfast".to_owned());
                                chg_qty.set("1".to_owned());
                                chg_unit.set("25.00".to_owned());
                                show_charge.set(true);
                            },
                            span { class: "pms-qa-glyph", style: "color:#1a56db;", "+" }
                            "Charge"
                        }
                        button {
                            class: "pms-qa-tile pms-qa-tile-sm",
                            disabled: !can_modify_inv,
                            title: "Apply percentage or fixed discount",
                            onclick: move |_| {
                                disc_mode.set("percent".to_owned());
                                disc_desc.set("Special Discount".to_owned());
                                disc_pct.set("10".to_owned());
                                disc_amt.set("20.00".to_owned());
                                show_disc.set(true);
                            },
                            span { class: "pms-qa-glyph", style: "color:#6d28d9;", "%" }
                            "Discount"
                        }
                        button {
                            class: "pms-qa-tile pms-qa-tile-sm",
                            disabled: !can_refund_inv,
                            title: if can_refund_inv { "Issue refund on a posted payment" } else { "No posted payments available to refund" },
                            onclick: move |_| {
                                if let Some(first_p) = inv_payments_btn.first() {
                                    ref_pay_id.set(first_p.id.clone());
                                    ref_method.set(first_p.payment_method.clone());
                                    let already: i64 = refunds_for_modal
                                        .iter()
                                        .filter(|rf| rf.payment_id == first_p.id && rf.status == "posted")
                                        .map(|rf| rf.base_amount_minor)
                                        .sum();
                                    let avail = (first_p.base_amount_minor - already).max(0);
                                    ref_amt.set(format_minor(avail, "", 2));
                                }
                                ref_reason.set(String::new());
                                show_refund.set(true);
                            },
                            span { class: "pms-qa-glyph", style: "color:#dc2626;", "↺" }
                            "Refund"
                        }
                    }
                }
            }
        }

        // Modal: Create Invoice
        if *show_create_inv.read() {
            div { class: "pms-dialog-backdrop",
                form { class: "pms-dialog", onsubmit: submit_create_inv,
                    div { class: "pms-card-head",
                        h2 { class: "pms-card-title", style: "font-size:15px;", "Create Invoice from Reservation" }
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_create_inv.set(false), "Close" }
                    }
                    div { class: "pms-field",
                        label { "Select Reservation" }
                        select { class: "pms-select", value: "{ci_res_id}", onchange: move |e| ci_res_id.set(e.value()),
                            for r in reservations { option { value: "{r.id}", "{r.reservation_no} — {r.guest_name} (Room {r.room_number})" } }
                        }
                    }
                    div { class: "pms-row", style: "justify-content:flex-end;",
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_create_inv.set(false), "Cancel" }
                        button { class: "pms-btn pms-btn-primary", r#type: "submit", "Create Invoice" }
                    }
                }
            }
        }

        // Modal: Record Payment
        if *show_pay.read() {
            div { class: "pms-dialog-backdrop",
                form { class: "pms-dialog", onsubmit: submit_pay,
                    div { class: "pms-card-head",
                        h2 { class: "pms-card-title", style: "font-size:15px;",
                            PmsIcon { name: "coins", size: 16, color: "#16a34a" }
                            "Record Payment"
                        }
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_pay.set(false), "Close" }
                    }
                    if let Some(inv) = sel_inv.clone() {
                        {
                            let bal_lbl = format_minor(inv.outstanding_minor, &inv.currency_code, 2);
                            rsx! {
                                div { class: "pms-alert c-blue",
                                    span { strong { "{inv.invoice_no}" } " — {inv.guest_name}" }
                                    strong { class: "mono", "Due: {bal_lbl}" }
                                }
                            }
                        }
                    }
                    div { class: "pms-form-grid",
                        div { class: "pms-field", label { "Payment Method" }
                            select { class: "pms-select", value: "{pay_method}", onchange: move |e| pay_method.set(e.value()),
                                option { value: "cash", "Cash" }
                                option { value: "card", "Card (manual)" }
                                option { value: "bank_transfer", "Bank Transfer" }
                                option { value: "e_wallet", "E-Wallet / QR" }
                            }
                        }
                        div { class: "pms-field", label { "Amount" } input { class: "pms-input mono", value: "{pay_amount}", oninput: move |e| pay_amount.set(e.value()), required: true } }
                    }
                    div { class: "pms-field", label { "Reference No. (optional, never enter card number)" } input { class: "pms-input", placeholder: "e.g. TXN-20261224", value: "{pay_ref}", oninput: move |e| pay_ref.set(e.value()) } }
                    div { class: "pms-row", style: "gap:16px;",
                        label { style: "display:flex; gap:6px; align-items:center; font-size:12px;",
                            input { r#type: "checkbox", checked: *pay_is_deposit.read(), onchange: move |e| pay_is_deposit.set(e.checked()) }
                            "Mark as deposit"
                        }
                        label { style: "display:flex; gap:6px; align-items:center; font-size:12px;",
                            input { r#type: "checkbox", checked: *pay_foreign.read(), onchange: move |e| pay_foreign.set(e.checked()) }
                            "Foreign currency (FX)"
                        }
                    }
                    if *pay_foreign.read() {
                        div { class: "pms-form-grid",
                            div { class: "pms-field", label { "Currency" }
                                select { class: "pms-select", value: "{pay_cur}", onchange: move |e| pay_cur.set(e.value()),
                                    for c in currencies { option { value: "{c.code}", "{c.code}" } }
                                }
                            }
                            div { class: "pms-field", label { "Exchange Rate" }
                                input { class: "pms-input mono", placeholder: "e.g. 4.45", value: "{pay_fx}", oninput: move |e| pay_fx.set(e.value()) }
                            }
                        }
                    }
                    div { class: "pms-row", style: "justify-content:flex-end;",
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_pay.set(false), "Cancel" }
                        button { class: "pms-btn pms-btn-green", r#type: "submit", "Save Payment" }
                    }
                }
            }
        }

        // Modal: Add & Manage Charges (shows quick presets + live list of added charges with Remove)
        if *show_charge.read() {
            {
                let q_val = chg_qty.read().trim().parse::<i64>().unwrap_or(0).max(0);
                let u_val = parse_decimal_minor(&chg_unit.read(), 2).unwrap_or(0).max(0);
                let line_preview = format_minor(q_val.saturating_mul(u_val), "RM", 2);
                let extra_items: Vec<_> = inv_items_modal
                    .iter()
                    .filter(|it| matches!(it.item_type.as_str(), "extra_charge" | "adjustment"))
                    .cloned()
                    .collect();
                let extra_sum: i64 = extra_items.iter().map(|it| it.line_total_minor).sum();
                let inv_cur = sel_for_charge_modal
                    .as_ref()
                    .map_or("MYR", |i| i.currency_code.as_str());
                let extra_sum_lbl = format_minor(extra_sum, inv_cur, 2);
                let extra_count = extra_items.len();
                let inv_id_opt = sel_for_charge_modal.as_ref().map(|i| i.id.clone());
                let inv_no_lbl = sel_for_charge_modal
                    .as_ref()
                    .map_or_else(String::new, |i| format!(" — {}", i.invoice_no));
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog", style: "max-width:560px; width:95vw;",
                            div { class: "pms-card-head",
                                h2 { class: "pms-card-title", style: "font-size:15px;", "Add & Manage Charges{inv_no_lbl}" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_charge.set(false), "Close" }
                            }
                            form { style: "display:flex; flex-direction:column; gap:10px;", onsubmit: submit_charge,
                                div { style: "display:flex; flex-direction:column; gap:5px;",
                                    span { style: "font-size:11px; font-weight:700; color:#475569;", "Quick Add" }
                                    div { class: "pms-row", style: "gap:5px;",
                                        for (lbl, pr) in [
                                            ("Breakfast", "25.00"),
                                            ("Extra Bed", "50.00"),
                                            ("Late Check-out", "40.00"),
                                            ("Laundry", "15.00"),
                                        ] {
                                            button {
                                                class: "pms-chip",
                                                r#type: "button",
                                                onclick: move |_| {
                                                    chg_desc.set(lbl.to_owned());
                                                    chg_qty.set("1".to_owned());
                                                    chg_unit.set(pr.to_owned());
                                                },
                                                "{lbl} (RM {pr})"
                                            }
                                        }
                                    }
                                }
                                div { class: "pms-field", label { "Description" } input { class: "pms-input", placeholder: "e.g. Breakfast, Extra Bed, Minibar", value: "{chg_desc}", oninput: move |e| chg_desc.set(e.value()), required: true } }
                                div { class: "pms-form-grid",
                                    div { class: "pms-field", label { "Qty" } input { class: "pms-input mono", r#type: "number", min: "1", value: "{chg_qty}", oninput: move |e| chg_qty.set(e.value()), required: true } }
                                    div { class: "pms-field", label { "Unit Price" } input { class: "pms-input mono", placeholder: "25.00", value: "{chg_unit}", oninput: move |e| chg_unit.set(e.value()), required: true } }
                                }
                                div { class: "pms-alert c-blue",
                                    span { "Line Total" }
                                    strong { class: "mono", "{line_preview}" }
                                }
                                div { class: "pms-row", style: "justify-content:flex-end;",
                                    button { class: "pms-btn pms-btn-primary", r#type: "submit", "+ Add Charge" }
                                }
                            }

                            // List of charges already added to this invoice with Remove buttons
                            div { class: "pms-card", style: "background:#f8fafd; padding:10px;",
                                div { class: "pms-card-head",
                                    h3 { class: "pms-card-title", style: "font-size:12.5px;", "Added Charges ({extra_count})" }
                                    strong { class: "mono", style: "font-size:12px; color:#1a56db;", "Total: {extra_sum_lbl}" }
                                }
                                if extra_items.is_empty() {
                                    div { class: "pms-empty", style: "padding:12px;", "No extra charges added to this invoice yet." }
                                } else {
                                    div { class: "pms-table-wrap",
                                        table { class: "pms-table",
                                            thead {
                                                tr {
                                                    th { "Description" }
                                                    th { "Qty" }
                                                    th { "Unit Price" }
                                                    th { "Amount" }
                                                    th { "" }
                                                }
                                            }
                                            tbody {
                                                for it in extra_items {
                                                    {
                                                        let unit_s = format_minor(it.unit_amount_minor, "", 2);
                                                        let amt_s = format_minor(it.line_total_minor, "", 2);
                                                        let item_id_rm = it.id.clone();
                                                        let desc_rm = it.description.clone();
                                                        let inv_id_rm = inv_id_opt.clone().unwrap_or_default();
                                                        rsx! {
                                                            tr { key: "{it.id}",
                                                                td { strong { "{it.description}" } }
                                                                td { class: "mono", "{it.quantity}" }
                                                                td { class: "mono", "{unit_s}" }
                                                                td { class: "mono", strong { "{amt_s}" } }
                                                                td { style: "text-align:right;",
                                                                    button {
                                                                        class: "pms-btn pms-btn-danger",
                                                                        style: "height:24px; padding:0 8px; font-size:11px;",
                                                                        r#type: "button",
                                                                        onclick: move |_| {
                                                                            if inv_id_rm.is_empty() { return; }
                                                                            let Some(tok) = ctx.token_opt() else { return };
                                                                            match ctx.svc().remove_invoice_item(&tok, &inv_id_rm, &item_id_rm) {
                                                                                Ok(()) => {
                                                                                    ctx.refresh();
                                                                                    ctx.notify("success", format!("Removed '{desc_rm}'."));
                                                                                }
                                                                                Err(e) => ctx.notify("error", e.to_string()),
                                                                            }
                                                                        },
                                                                        "Remove"
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_charge.set(false), "Done" }
                            }
                        }
                    }
                }
            }
        }

        // Modal: Apply Discount (% Percentage or Fixed Amount, pure integer math)
        if *show_disc.read() {
            {
                let cur_mode = disc_mode.read().clone();
                let preview_minor = match (&sel_for_disc_modal, cur_mode.as_str()) {
                    (Some(inv), "percent") => parse_decimal_minor(&disc_pct.read(), 2)
                        .map_or(0, |bp| calc_pct_discount(inv.subtotal_minor, bp)),
                    (_, _) => parse_decimal_minor(&disc_amt.read(), 2).unwrap_or(0),
                };
                let cur_code = sel_for_disc_modal
                    .as_ref()
                    .map_or("MYR", |i| i.currency_code.as_str());
                let prev_lbl = format_minor(preview_minor, cur_code, 2);
                let sub_lbl = sel_for_disc_modal
                    .as_ref()
                    .map_or_else(|| "-".to_owned(), |i| format_minor(i.subtotal_minor, &i.currency_code, 2));
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", onsubmit: submit_disc,
                            div { class: "pms-card-head",
                                h2 { class: "pms-card-title", style: "font-size:15px;", "% Apply Discount" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_disc.set(false), "Close" }
                            }
                            div { class: "pms-subtabs",
                                button { class: if cur_mode == "percent" { "pms-subtab active" } else { "pms-subtab" }, r#type: "button", onclick: move |_| disc_mode.set("percent".to_owned()), "Percentage (%)" }
                                button { class: if cur_mode == "fixed" { "pms-subtab active" } else { "pms-subtab" }, r#type: "button", onclick: move |_| disc_mode.set("fixed".to_owned()), "Fixed Amount" }
                            }
                            div { class: "pms-field", label { "Reason / Description" } input { class: "pms-input", value: "{disc_desc}", oninput: move |e| disc_desc.set(e.value()), required: true } }
                            if cur_mode == "percent" {
                                div { class: "pms-field", label { "Discount Percent (e.g. 10 or 12.5)" } input { class: "pms-input mono", value: "{disc_pct}", oninput: move |e| disc_pct.set(e.value()), required: true } }
                            } else {
                                div { class: "pms-field", label { "Discount Amount" } input { class: "pms-input mono", value: "{disc_amt}", oninput: move |e| disc_amt.set(e.value()), required: true } }
                            }
                            div { class: "pms-alert c-purple",
                                span { "Subtotal: {sub_lbl} · Discount Preview" }
                                strong { class: "mono", "-{prev_lbl}" }
                            }
                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_disc.set(false), "Cancel" }
                                button { class: "pms-btn pms-btn-primary", r#type: "submit", "Apply Discount" }
                            }
                        }
                    }
                }
            }
        }

        // Modal: Issue Refund (summary + method selector + quick amount & reason chips + history)
        if *show_refund.read() {
            {
                let chosen_pid = ref_pay_id.read().clone();
                let chosen_method = ref_method.read().clone();
                let chosen_pay = inv_payments_modal
                    .iter()
                    .find(|p| p.id == chosen_pid)
                    .or_else(|| inv_payments_modal.first())
                    .cloned();
                let (orig_amt, already_amt, avail_amt, pay_cur) = match &chosen_pay {
                    Some(p) => {
                        let already: i64 = refunds_for_modal_list
                            .iter()
                            .filter(|rf| rf.payment_id == p.id && rf.status == "posted")
                            .map(|rf| rf.base_amount_minor)
                            .sum();
                        let avail = (p.base_amount_minor - already).max(0);
                        (p.base_amount_minor, already, avail, p.base_currency_code.clone())
                    }
                    None => (0, 0, 0, "MYR".to_owned()),
                };
                let typed_minor = parse_decimal_minor(&ref_amt.read(), 2).unwrap_or(0).max(0);
                let after_refund = (avail_amt - typed_minor).max(0);
                let over_limit = typed_minor > avail_amt;
                let orig_lbl = format_minor(orig_amt, &pay_cur, 2);
                let already_lbl = format_minor(already_amt, &pay_cur, 2);
                let max_ref_lbl = format_minor(avail_amt, &pay_cur, 2);
                let after_lbl = format_minor(after_refund, &pay_cur, 2);
                let half_amt = avail_amt / 2;
                let half_str = format_minor(half_amt, "", 2);
                let full_str = format_minor(avail_amt, "", 2);
                let inv_header = sel_for_refund_modal
                    .as_ref()
                    .map_or_else(String::new, |i| format!("{} — {}", i.invoice_no, i.guest_name));
                let inv_id_cur = sel_for_refund_modal.as_ref().map(|i| i.id.clone());
                let prev_refs: Vec<_> = refunds_for_modal_list
                    .iter()
                    .filter(|rf| inv_id_cur.as_deref() == rf.invoice_id.as_deref() && rf.status == "posted")
                    .cloned()
                    .collect();
                let prev_ref_cnt = prev_refs.len();
                let pay_opts_for_change = inv_payments_modal.clone();
                let refs_for_change = refunds_for_modal_list.clone();

                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", style: "max-width:540px; width:95vw;", onsubmit: submit_refund,
                            div { class: "pms-card-head",
                                h2 { class: "pms-card-title", style: "font-size:15px;", "↺ Issue Refund" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_refund.set(false), "Close" }
                            }
                            if !inv_header.is_empty() {
                                div { class: "pms-alert c-blue",
                                    span { "Invoice" }
                                    strong { "{inv_header}" }
                                }
                            }
                            div { class: "pms-form-grid",
                                div { class: "pms-field",
                                    label { "Refund Against Payment" }
                                    select {
                                        class: "pms-select",
                                        value: "{chosen_pid}",
                                        onchange: move |e| {
                                            let new_pid = e.value();
                                            ref_pay_id.set(new_pid.clone());
                                            if let Some(np) = pay_opts_for_change.iter().find(|p| p.id == new_pid) {
                                                ref_method.set(np.payment_method.clone());
                                                let done: i64 = refs_for_change
                                                    .iter()
                                                    .filter(|rf| rf.payment_id == np.id && rf.status == "posted")
                                                    .map(|rf| rf.base_amount_minor)
                                                    .sum();
                                                let left = (np.base_amount_minor - done).max(0);
                                                ref_amt.set(format_minor(left, "", 2));
                                            }
                                        },
                                        for p in inv_payments_modal.iter() {
                                            {
                                                let p_lbl = format!(
                                                    "{} · {} ({})",
                                                    p.receipt_no,
                                                    payment_method_label(&p.payment_method),
                                                    format_minor(p.base_amount_minor, &p.base_currency_code, 2)
                                                );
                                                rsx! { option { value: "{p.id}", "{p_lbl}" } }
                                            }
                                        }
                                    }
                                }
                                div { class: "pms-field",
                                    label { "Refund Method" }
                                    select {
                                        class: "pms-select",
                                        value: "{chosen_method}",
                                        onchange: move |e| ref_method.set(e.value()),
                                        option { value: "cash", "Cash" }
                                        option { value: "bank_transfer", "Bank Transfer" }
                                        option { value: "card", "Card" }
                                        option { value: "e_wallet", "E-Wallet / QR" }
                                        option { value: "other", "Other" }
                                    }
                                }
                            }

                            // 3-box summary row
                            div { style: "display:grid; grid-template-columns:repeat(3,1fr); gap:6px;",
                                div { class: "pms-summary-tile c-sky", strong { class: "mono", style: "font-size:13px;", "{orig_lbl}" } span { "Original Paid" } }
                                div { class: "pms-summary-tile c-gray", strong { class: "mono", style: "font-size:13px;", "{already_lbl}" } span { "Already Refunded" } }
                                div { class: "pms-summary-tile c-yellow", strong { class: "mono", style: "font-size:13px;", "{max_ref_lbl}" } span { "Remaining" } }
                            }

                            div { class: "pms-field",
                                div { style: "display:flex; justify-content:space-between; align-items:center;",
                                    label { "Refund Amount" }
                                    div { class: "pms-row", style: "gap:4px;",
                                        button { class: "pms-chip", r#type: "button", onclick: move |_| ref_amt.set(full_str.clone()), "Full" }
                                        button { class: "pms-chip", r#type: "button", onclick: move |_| ref_amt.set(half_str.clone()), "50%" }
                                        button { class: "pms-chip", r#type: "button", onclick: move |_| ref_amt.set(String::new()), "Clear" }
                                    }
                                }
                                input { class: "pms-input mono", placeholder: "0.00", value: "{ref_amt}", oninput: move |e| ref_amt.set(e.value()), required: true }
                            }

                            if over_limit {
                                div { class: "pms-alert c-red",
                                    "Refund amount exceeds the remaining refundable balance ({max_ref_lbl})."
                                }
                            } else {
                                div { class: "pms-alert c-green",
                                    span { "Remaining After This Refund" }
                                    strong { class: "mono", "{after_lbl}" }
                                }
                            }

                            div { class: "pms-field",
                                label { "Reason" }
                                div { class: "pms-row", style: "gap:4px; margin-bottom:2px;",
                                    for rsn in [
                                        "Early Check-out",
                                        "Overpayment",
                                        "Deposit Return",
                                        "Booking Cancelled",
                                        "Service Recovery",
                                    ] {
                                        button {
                                            class: "pms-chip",
                                            r#type: "button",
                                            onclick: move |_| ref_reason.set(rsn.to_owned()),
                                            "{rsn}"
                                        }
                                    }
                                }
                                input { class: "pms-input", placeholder: "Select above or type a reason...", value: "{ref_reason}", oninput: move |e| ref_reason.set(e.value()), required: true }
                            }

                            if prev_ref_cnt > 0 {
                                div { class: "pms-card", style: "background:#f8fafd; padding:8px 10px;",
                                    div { style: "font-size:11.5px; font-weight:700; color:#334155;", "Previous Refunds ({prev_ref_cnt})" }
                                    for rf in prev_refs {
                                        {
                                            let amt_s = format_minor(rf.base_amount_minor, &rf.base_currency_code, 2);
                                            let m_s = payment_method_label(&rf.refund_method);
                                            rsx! {
                                                div { class: "pms-kv", style: "font-size:11px;",
                                                    span { class: "mono", "{rf.refund_no} · {m_s} · {rf.reason}" }
                                                    strong { class: "mono", style: "color:#dc2626;", "{amt_s}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_refund.set(false), "Cancel" }
                                button { class: "pms-btn pms-btn-danger", r#type: "submit", disabled: over_limit || avail_amt == 0, "Confirm Refund" }
                            }
                        }
                    }
                }
            }
        }

        // Modal: Invoice Print Preview (with live Paper Size, Print Now & Save/Open PDF)
        if let Some(html) = print_html.read().clone() {
            {
                let cur_paper = print_paper.read().clone();
                let pid_opt = print_inv_id.read().clone();
                let pid_save = print_inv_id.read().clone();
                let paper_save = cur_paper.clone();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog", style: "max-width:860px; width:95vw;",
                            div { class: "pms-card-head",
                                h2 { class: "pms-card-title",
                                    PmsIcon { name: "print", size: 16, color: "#1a56db" }
                                    "Official Hotel Invoice"
                                }
                                div { class: "pms-row", style: "gap:6px;",
                                    select {
                                        class: "pms-select",
                                        style: "height:30px;",
                                        value: "{cur_paper}",
                                        onchange: move |e| {
                                            let pk = e.value();
                                            print_paper.set(pk.clone());
                                            if let Some(iid) = pid_opt.clone() {
                                                open_print(iid, &pk);
                                            }
                                        },
                                        option { value: "a4", "A4 Invoice" }
                                        option { value: "a5", "A5 Half-Sheet" }
                                        option { value: "letter", "Letter" }
                                        option { value: "t80", "Thermal 80mm" }
                                        option { value: "t58", "Thermal 58mm" }
                                    }
                                    button {
                                        class: "pms-btn pms-btn-green",
                                        onclick: move |_| crate::ui::trigger_iframe_print("sc-inv-frame"),
                                        PmsIcon { name: "print", size: 14, color: "#ffffff" }
                                        "Print Now"
                                    }
                                    button {
                                        class: "pms-btn pms-btn-primary",
                                        onclick: move |_| {
                                            let (Some(tok), Some(iid)) = (ctx.token_opt(), pid_save.clone()) else { return };
                                            match ctx.svc().save_invoice_pdf(&tok, &iid, paper_from_key(&paper_save)) {
                                                Ok(path) => {
                                                    crate::ui::open_local_file_with_os(&path);
                                                    ctx.notify("success", format!("PDF saved & opened: {path}"));
                                                }
                                                Err(e) => ctx.notify("error", e.to_string()),
                                            }
                                        },
                                        "Save PDF"
                                    }
                                    button { class: "pms-btn", onclick: move |_| print_html.set(None), "Close" }
                                }
                            }
                            iframe {
                                id: "sc-inv-frame",
                                class: "pms-preview-frame",
                                style: "height:620px; background:#e6ebf2;",
                                srcdoc: "{html}",
                            }
                        }
                    }
                }
            }
        }
    }
}
