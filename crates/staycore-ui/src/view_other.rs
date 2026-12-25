//! Secondary Desktop PMS views and the global `NewReservationModal`.
//! Covers: Reservations, Guests, Rate & Pricing, Front Desk Check-in/out, Housekeeping,
//! Maintenance, Inventory, Expenses & EOD Closing, Reports & Print Center,
//! Encrypted Backup & Restore (Option B), Log Explorer, User Management, and System Settings.

use crate::icons::PmsIcon;
use crate::state::{AppCtx, Page};
use crate::ui::{
    backup_status_pill, backup_type_label, format_friendly_log, format_minor, format_tax_value,
    guest_category_label, hk_task_pill, hk_task_type_label, maintenance_status_pill,
    parse_decimal_minor, payment_method_label, priority_pill, property_type_label, role_label,
    tax_calc_type_label, BookingBadge, PaymentBadge,
};
use chrono::Local;
use dioxus::prelude::*;
use staycore_app::dto::{
    GuestDto, GuestInput, PropertyDto, PropertyInput, ReservationDto, ReservationInput, TaxRuleDto,
};
use staycore_logging::LogEntry;
use staycore_report::PaperSize;

/// Global modal for creating a new reservation with full booking details, live availability check & price summary.
#[component]
pub fn NewReservationModal() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let properties = ctx.properties.read().clone();
    let guests = ctx.guests.read().clone();
    let all_rooms = ctx.rooms.read().clone();
    let all_res = ctx.reservations.read().clone();

    let today_nd = Local::now().date_naive();
    let today = today_nd.format("%Y-%m-%d").to_string();
    let tomorrow = (today_nd + chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();

    let default_prop = ctx
        .active_property_id
        .read()
        .clone()
        .or_else(|| all_rooms.first().map(|r| r.property_id.clone()))
        .or_else(|| properties.first().map(|p| p.id.clone()))
        .unwrap_or_default();

    let init_room = all_rooms
        .iter()
        .find(|r| default_prop.is_empty() || r.property_id == default_prop)
        .or_else(|| all_rooms.first());
    let init_room_id = init_room.map(|r| r.id.clone()).unwrap_or_default();
    let init_rate_s = init_room
        .map(|r| format_minor(r.effective_rate_minor, "", 2).replace(',', ""))
        .unwrap_or_default();

    let mut prop_filter = use_signal(move || default_prop);
    let mut guest_id = use_signal(|| guests.first().map(|g| g.id.clone()).unwrap_or_default());
    let mut room_id = use_signal(move || init_room_id);
    let mut check_in = use_signal(|| today);
    let mut check_out = use_signal(|| tomorrow);
    let mut adults = use_signal(|| "2".to_owned());
    let mut children = use_signal(|| "0".to_owned());
    let mut source = use_signal(|| "walk_in".to_owned());
    let mut status = use_signal(|| "confirmed".to_owned());
    let mut group_name = use_signal(String::new);
    let mut rate_input = use_signal(move || init_rate_s);
    let mut discount_input = use_signal(String::new);
    let mut special_req = use_signal(String::new);
    let mut notes = use_signal(String::new);
    let mut create_inv_now = use_signal(|| false);

    let cur_prop = prop_filter.read().clone();
    let filtered_rooms: Vec<_> = all_rooms
        .iter()
        .filter(|r| cur_prop.is_empty() || r.property_id == cur_prop)
        .cloned()
        .collect();
    let rooms_for_prop_cb = all_rooms.clone();
    let rooms_for_room_cb = all_rooms.clone();
    let multi_prop = properties.len() > 1;
    let room_field_style = if multi_prop { "grid-column: span 2;" } else { "" };

    let cur_rid = room_id.read().clone();
    let selected_room = all_rooms.iter().find(|r| r.id == cur_rid).cloned();
    let cur_currency = selected_room
        .as_ref()
        .and_then(|rm| properties.iter().find(|p| p.id == rm.property_id))
        .map_or_else(|| "MYR".to_owned(), |p| p.currency_code.clone());

    let cur_ci = check_in.read().clone();
    let cur_co = check_out.read().clone();
    let nights: i64 = chrono::NaiveDate::parse_from_str(&cur_ci, "%Y-%m-%d")
        .ok()
        .zip(chrono::NaiveDate::parse_from_str(&cur_co, "%Y-%m-%d").ok())
        .map_or(0, |(a, b)| (b - a).num_days());

    let has_overlap = !cur_rid.is_empty()
        && nights > 0
        && all_res.iter().any(|r| {
            r.room_id == cur_rid
                && matches!(r.segment_status.as_str(), "active" | "checked_in")
                && r.check_in_date < cur_co
                && r.check_out_date > cur_ci
        });

    let base_rate_minor = selected_room.as_ref().map_or(0, |r| r.effective_rate_minor);
    let eff_rate_minor = {
        let raw = rate_input.read().clone();
        if raw.trim().is_empty() {
            base_rate_minor
        } else {
            parse_decimal_minor(&raw, 2).unwrap_or(base_rate_minor)
        }
    };
    let eff_disc_minor = {
        let raw = discount_input.read().clone();
        if raw.trim().is_empty() {
            0
        } else {
            parse_decimal_minor(&raw, 2).unwrap_or(0).max(0)
        }
    };
    let nightly_net = (eff_rate_minor - eff_disc_minor).max(0);
    let est_total_minor = if nights > 0 {
        nightly_net.saturating_mul(nights)
    } else {
        0
    };
    let est_total_s = format_minor(est_total_minor, &cur_currency, 2);
    let nightly_s = format_minor(eff_rate_minor, &cur_currency, 2);
    let disc_total_s = format_minor(eff_disc_minor.saturating_mul(nights.max(0)), &cur_currency, 2);

    let has_guests = !guests.is_empty();
    let has_rooms = !filtered_rooms.is_empty();
    let can_submit = has_guests && has_rooms && nights > 0 && !has_overlap;

    let mut set_nights_preset = move |n: i64| {
        let ci_s = check_in.read().clone();
        if let Ok(d) = chrono::NaiveDate::parse_from_str(&ci_s, "%Y-%m-%d") {
            let co_d = d + chrono::Duration::days(n);
            check_out.set(co_d.format("%Y-%m-%d").to_string());
        }
    };

    let submit = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let gid = guest_id.read().clone();
        let rid = room_id.read().clone();
        let ci = check_in.read().clone();
        let co = check_out.read().clone();
        let ad = adults.read().trim().parse::<i64>().unwrap_or(1).max(1);
        let ch = children.read().trim().parse::<i64>().unwrap_or(0).max(0);
        let src = source.read().clone();
        let st = status.read().clone();
        let to_opt = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_owned())
            }
        };
        let room_opt = ctx.rooms.read().iter().find(|r| r.id == rid).cloned();
        let Some(rm) = room_opt else {
            ctx.notify("error", "Please select a valid room.");
            return;
        };
        let rate_raw = rate_input.read().clone();
        let rate_override = if rate_raw.trim().is_empty() {
            None
        } else if let Some(v) = parse_decimal_minor(&rate_raw, 2) {
            if v == rm.effective_rate_minor {
                None
            } else {
                Some(v)
            }
        } else {
            ctx.notify("error", "Enter a valid nightly rate (e.g. 200.00).");
            return;
        };
        let disc_raw = discount_input.read().clone();
        let disc_minor = if disc_raw.trim().is_empty() {
            0
        } else if let Some(v) = parse_decimal_minor(&disc_raw, 2) {
            v
        } else {
            ctx.notify("error", "Enter a valid discount amount (e.g. 20.00).");
            return;
        };
        let make_inv = *create_inv_now.read();
        let input = ReservationInput {
            property_id: rm.property_id,
            guest_id: gid,
            room_id: rid,
            check_in_date: ci,
            check_out_date: co,
            adults_count: ad,
            children_count: ch,
            source: src,
            initial_status: st,
            group_name: to_opt(&group_name.read()),
            nightly_rate_override_minor: rate_override,
            nightly_discount_minor: disc_minor,
            special_requests: to_opt(&special_req.read()),
            notes: to_opt(&notes.read()),
        };

        match ctx.svc().create_reservation_full(&tok, input) {
            Ok(res) => {
                let mut extra_msg = String::new();
                if make_inv {
                    if let Ok(inv) = ctx
                        .svc()
                        .create_invoice_from_reservation(&tok, &res.id, 0, None, 0)
                    {
                        extra_msg = format!(" Invoice {} issued.", inv.invoice_no);
                    }
                }
                ctx.show_new_booking_modal.set(false);
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Reservation {} saved ({} → {}).{extra_msg}",
                        res.reservation_no, res.check_in_date, res.check_out_date
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let avail_badge_cls = if nights <= 0 {
        "c-yellow"
    } else if has_overlap {
        "c-red"
    } else {
        "c-green"
    };
    let avail_text = if nights <= 0 {
        "Check-out must be after check-in".to_owned()
    } else if has_overlap {
        "Room is already booked on these dates".to_owned()
    } else {
        format!("Available · {nights} night(s)")
    };

    rsx! {
        div { class: "pms-dialog-backdrop",
            form { class: "pms-dialog", style: "max-width:650px; width:95vw;", onsubmit: submit,
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title",
                        PmsIcon { name: "calendar", size: 15, color: "#1a56db" }
                        "New Reservation"
                    }
                    button {
                        class: "pms-btn",
                        r#type: "button",
                        onclick: move |_| ctx.show_new_booking_modal.set(false),
                        "Close"
                    }
                }

                if !has_guests || !has_rooms {
                    div { class: "pms-alert c-yellow",
                        "Add at least one guest and one room before creating a reservation."
                    }
                }

                div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em;", "Guest & Room" }
                div { class: "pms-form-grid", style: "grid-template-columns: repeat(2, 1fr);",
                    if multi_prop {
                        div { class: "pms-field",
                            label { "Property" }
                            select {
                                class: "pms-select",
                                value: "{cur_prop}",
                                onchange: move |e| {
                                    let pv = e.value();
                                    prop_filter.set(pv.clone());
                                    if let Some(first_rm) = rooms_for_prop_cb.iter().find(|r| pv.is_empty() || r.property_id == pv) {
                                        room_id.set(first_rm.id.clone());
                                        rate_input.set(format_minor(first_rm.effective_rate_minor, "", 2).replace(',', ""));
                                    }
                                },
                                option { value: "", "All Properties" }
                                for p in properties {
                                    option { value: "{p.id}", "{p.name}" }
                                }
                            }
                        }
                    }
                    div { class: "pms-field",
                        label { "Guest *" }
                        select { class: "pms-select", value: "{guest_id}", onchange: move |e| guest_id.set(e.value()), required: true,
                            for g in guests {
                                {
                                    let g_lbl = match g.phone.as_deref().filter(|s| !s.is_empty()) {
                                        Some(ph) => format!("{} ({})", g.full_name, ph),
                                        None => format!("{} ({})", g.full_name, g.guest_code),
                                    };
                                    rsx! { option { value: "{g.id}", "{g_lbl}" } }
                                }
                            }
                        }
                    }
                    div { class: "pms-field", style: "{room_field_style}",
                        label { "Room *" }
                        select {
                            class: "pms-select",
                            value: "{cur_rid}",
                            onchange: move |e| {
                                let new_rid = e.value();
                                room_id.set(new_rid.clone());
                                if let Some(rm) = rooms_for_room_cb.iter().find(|r| r.id == new_rid) {
                                    rate_input.set(format_minor(rm.effective_rate_minor, "", 2).replace(',', ""));
                                }
                            },
                            required: true,
                            for r in filtered_rooms {
                                {
                                    let r_rate = format_minor(r.effective_rate_minor, &cur_currency, 2);
                                    let r_lbl = format!("{} — {} ({r_rate}/night)", r.room_number, r.room_type_name);
                                    rsx! { option { value: "{r.id}", "{r_lbl}" } }
                                }
                            }
                        }
                    }
                }

                div { class: "pms-form-grid", style: "grid-template-columns: 1fr 1fr 90px 90px;",
                    div { class: "pms-field",
                        label { "Check-in Date *" }
                        input { class: "pms-input", r#type: "date", value: "{cur_ci}", oninput: move |e| check_in.set(e.value()), required: true }
                    }
                    div { class: "pms-field",
                        label { "Check-out Date *" }
                        input { class: "pms-input", r#type: "date", value: "{cur_co}", oninput: move |e| check_out.set(e.value()), required: true }
                    }
                    div { class: "pms-field",
                        label { "Adults" }
                        input { class: "pms-input", r#type: "number", min: "1", value: "{adults}", oninput: move |e| adults.set(e.value()) }
                    }
                    div { class: "pms-field",
                        label { "Children" }
                        input { class: "pms-input", r#type: "number", min: "0", value: "{children}", oninput: move |e| children.set(e.value()) }
                    }
                }
                div { class: "pms-row", style: "justify-content:space-between; gap:6px;",
                    div { class: "pms-row", style: "gap:5px;",
                        for n in [1i64, 2, 3, 5, 7] {
                            {
                                let lbl = if n == 1 { "1 Night".to_owned() } else { format!("{n} Nights") };
                                rsx! {
                                    button {
                                        class: "pms-chip",
                                        r#type: "button",
                                        onclick: move |_| set_nights_preset(n),
                                        "{lbl}"
                                    }
                                }
                            }
                        }
                    }
                    span { class: "pms-badge {avail_badge_cls}", "{avail_text}" }
                }

                div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em; margin-top:2px;", "Booking Details & Room Rate" }
                div { class: "pms-form-grid", style: "grid-template-columns: repeat(3, 1fr);",
                    div { class: "pms-field",
                        label { "Booking Status" }
                        select { class: "pms-select", value: "{status}", onchange: move |e| status.set(e.value()),
                            option { value: "confirmed", "Confirmed" }
                            option { value: "pending", "Pending" }
                            option { value: "waitlist", "Waitlist" }
                        }
                    }
                    div { class: "pms-field",
                        label { "Booking Source" }
                        select { class: "pms-select", value: "{source}", onchange: move |e| source.set(e.value()),
                            option { value: "walk_in", "Walk-in" }
                            option { value: "phone", "Phone / WhatsApp" }
                            option { value: "direct", "Direct Booking" }
                            option { value: "corporate", "Corporate" }
                            option { value: "group", "Group" }
                            option { value: "other", "Other / OTA" }
                        }
                    }
                    div { class: "pms-field",
                        label { "Company / Group Name" }
                        input { class: "pms-input", value: "{group_name}", oninput: move |e| group_name.set(e.value()), placeholder: "Optional" }
                    }
                }
                div { class: "pms-form-grid", style: "grid-template-columns: 1fr 1fr 1.25fr; align-items:end;",
                    div { class: "pms-field",
                        label { "Rate / Night ({cur_currency})" }
                        input { class: "pms-input", value: "{rate_input}", oninput: move |e| rate_input.set(e.value()), placeholder: "0.00" }
                    }
                    div { class: "pms-field",
                        label { "Discount / Night ({cur_currency})" }
                        input { class: "pms-input", value: "{discount_input}", oninput: move |e| discount_input.set(e.value()), placeholder: "0.00" }
                    }
                    div { class: "pms-alert c-blue", style: "flex-direction:column; align-items:flex-end; gap:1px; padding:6px 10px;",
                        span { style: "font-size:10px; font-weight:700; text-transform:uppercase;", "Estimated Room Total" }
                        strong { class: "mono", style: "font-size:15px;", "{est_total_s}" }
                        if eff_disc_minor > 0 && nights > 0 {
                            span { style: "font-size:10px;", "{nightly_s} × {nights} − {disc_total_s}" }
                        }
                    }
                }

                div { class: "pms-form-grid", style: "grid-template-columns: 1fr 1fr;",
                    div { class: "pms-field",
                        label { "Special Requests" }
                        input { class: "pms-input", value: "{special_req}", oninput: move |e| special_req.set(e.value()), placeholder: "e.g. Early check-in, Extra bed" }
                    }
                    div { class: "pms-field",
                        label { "Staff Notes (Optional)" }
                        input { class: "pms-input", value: "{notes}", oninput: move |e| notes.set(e.value()), placeholder: "Arrival time, parking, etc." }
                    }
                }
                div { class: "pms-row", style: "gap:5px;",
                    for tag in ["Early Check-in", "Late Check-out", "Non-smoking", "Extra Bed", "Baby Cot", "Airport Transfer"] {
                        {
                            let tag_s = tag.to_owned();
                            rsx! {
                                button {
                                    class: "pms-chip",
                                    r#type: "button",
                                    onclick: move |_| {
                                        let cur = special_req.read().clone();
                                        if cur.trim().is_empty() {
                                            special_req.set(tag_s.clone());
                                        } else if !cur.to_ascii_lowercase().contains(&tag_s.to_ascii_lowercase()) {
                                            special_req.set(format!("{cur}, {tag_s}"));
                                        }
                                    },
                                    "+ {tag}"
                                }
                            }
                        }
                    }
                }

                div { class: "pms-row", style: "justify-content:space-between; margin-top:4px; padding-top:8px; border-top:1px solid #e2e8f0;",
                    label { style: "display:inline-flex; align-items:center; gap:6px; font-size:12px; color:#334155; cursor:pointer;",
                        input {
                            r#type: "checkbox",
                            checked: *create_inv_now.read(),
                            onchange: move |e| create_inv_now.set(e.checked()),
                        }
                        "Create invoice automatically after booking"
                    }
                    div { class: "pms-row", style: "gap:8px;",
                        button { class: "pms-btn", r#type: "button", onclick: move |_| ctx.show_new_booking_modal.set(false), "Cancel" }
                        button { class: "pms-btn pms-btn-primary", r#type: "submit", disabled: !can_submit, "Confirm Reservation" }
                    }
                }
            }
        }
    }
}

/// Reservation List screen with filters and full Check-in / Check-out / Invoice / Cancel dialogs.
#[component]
pub fn ReservationsView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut search = use_signal(String::new);
    let mut status_f = use_signal(String::new);

    // Interactive action dialogs
    let mut checkin_target = use_signal(|| None::<ReservationDto>);
    let mut key_card_ref = use_signal(String::new);

    let mut checkout_target = use_signal(|| None::<ReservationDto>);

    let mut invoice_target = use_signal(|| None::<ReservationDto>);
    let mut inv_extra_desc = use_signal(String::new);
    let mut inv_extra_amt = use_signal(String::new);
    let mut inv_disc_amt = use_signal(String::new);
    let mut inv_preview_html = use_signal(|| None::<String>);
    let mut inv_preview_id = use_signal(|| None::<String>);
    let mut inv_preview_paper = use_signal(|| "a4".to_owned());

    let mut cancel_target = use_signal(|| None::<ReservationDto>);
    let mut cancel_reason = use_signal(|| "Guest request".to_owned());

    let q = search.read().trim().to_ascii_lowercase();
    let sf = status_f.read().clone();
    let all_invoices = ctx.invoices.read().clone();
    let rows: Vec<_> = ctx
        .reservations
        .read()
        .iter()
        .filter(|r| sf.is_empty() || r.status == sf)
        .filter(|r| {
            q.is_empty()
                || r.guest_name.to_ascii_lowercase().contains(&q)
                || r.reservation_no.to_ascii_lowercase().contains(&q)
                || r.room_number.to_ascii_lowercase().contains(&q)
        })
        .cloned()
        .collect();

    let submit_checkin = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(target) = checkin_target.read().clone() else {
            return;
        };
        let Some(tok) = ctx.token_opt() else { return };
        let k_raw = key_card_ref.read().clone();
        let k_opt = if k_raw.trim().is_empty() {
            None
        } else {
            Some(k_raw.trim())
        };
        match ctx.svc().check_in(&tok, &target.segment_id, k_opt) {
            Ok(()) => {
                checkin_target.set(None);
                key_card_ref.set(String::new());
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Checked in {} to Room {}.",
                        target.guest_name, target.room_number
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_checkout = move |_| {
        let Some(target) = checkout_target.read().clone() else {
            return;
        };
        let Some(tok) = ctx.token_opt() else { return };
        match ctx.svc().check_out(&tok, &target.segment_id) {
            Ok(()) => {
                checkout_target.set(None);
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Checked out {} from Room {}. Housekeeping task auto-created.",
                        target.guest_name, target.room_number
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_invoice = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(target) = invoice_target.read().clone() else {
            return;
        };
        let Some(tok) = ctx.token_opt() else { return };
        let ex_raw = inv_extra_amt.read().clone();
        let ex_minor = if ex_raw.trim().is_empty() {
            0
        } else if let Some(v) = parse_decimal_minor(&ex_raw, 2) {
            v
        } else {
            ctx.notify("error", "Enter a valid Extra Charge amount (e.g. 25.00).");
            return;
        };
        let ds_raw = inv_disc_amt.read().clone();
        let ds_minor = if ds_raw.trim().is_empty() {
            0
        } else if let Some(v) = parse_decimal_minor(&ds_raw, 2) {
            v
        } else {
            ctx.notify("error", "Enter a valid Discount amount (e.g. 10.00).");
            return;
        };
        let ex_desc = inv_extra_desc.read().clone();
        let ex_desc_opt = if ex_desc.trim().is_empty() {
            None
        } else {
            Some(ex_desc.trim())
        };
        match ctx.svc().create_invoice_from_reservation(
            &tok,
            &target.id,
            ex_minor,
            ex_desc_opt,
            ds_minor,
        ) {
            Ok(inv) => {
                inv_extra_desc.set(String::new());
                inv_extra_amt.set(String::new());
                inv_disc_amt.set(String::new());
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Invoice {} created for {}.",
                        inv.invoice_no, target.guest_name
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_cancel = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(target) = cancel_target.read().clone() else {
            return;
        };
        let Some(tok) = ctx.token_opt() else { return };
        let reason_v = cancel_reason.read().clone();
        let final_reason = if reason_v.trim().is_empty() {
            "Cancelled by staff"
        } else {
            reason_v.trim()
        };
        match ctx.svc().cancel_reservation(&tok, &target.id, final_reason) {
            Ok(()) => {
                cancel_target.set(None);
                cancel_reason.set("Guest request".to_owned());
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Reservation {} cancelled. Room {} released.",
                        target.reservation_no, target.room_number
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let ci_modal = checkin_target.read().clone();
    let co_modal = checkout_target.read().clone();
    let inv_modal = invoice_target.read().clone();
    let can_modal = cancel_target.read().clone();
    let preview_opt = inv_preview_html.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "log", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "Reservation List" }
                    p { class: "pms-page-sub", "Search, manage check-ins, check-outs, invoices and cancellations." }
                }
            }
            div { class: "pms-head-controls",
                button { class: "pms-btn pms-btn-primary", onclick: move |_| ctx.show_new_booking_modal.set(true), "+ New Reservation" }
                button { class: "pms-btn", onclick: move |_| ctx.open_page(Page::Calendar), "Calendar View" }
            }
        }

        div { class: "pms-filterbar",
            span { class: "pms-filter-lbl", "Status :" }
            select { class: "pms-select", value: "{status_f}", onchange: move |e| status_f.set(e.value()),
                option { value: "", "All Status" }
                option { value: "confirmed", "Confirmed" }
                option { value: "checked_in", "Checked-in" }
                option { value: "completed", "Checked-out" }
                option { value: "cancelled", "Cancelled" }
            }
            input {
                class: "pms-input",
                style: "min-width:240px;",
                placeholder: "Search guest, reservation no., room...",
                value: "{search}",
                oninput: move |e| search.set(e.value()),
            }
        }

        div { class: "pms-table-wrap",
            if rows.is_empty() {
                div { class: "pms-empty", "No matching reservations found." }
            } else {
                table { class: "pms-table",
                    thead {
                        tr {
                            th { "Reservation No." }
                            th { "Guest" }
                            th { "Room" }
                            th { "Check-in" }
                            th { "Check-out" }
                            th { style: "text-align:right;", "Room Charge" }
                            th { style: "text-align:center; width:116px;", "Status" }
                            th { style: "width:260px;", "Actions" }
                        }
                    }
                    tbody {
                        for r in rows {
                            {
                                let amt = format_minor(r.total_room_charge_minor, &r.currency_code, 2);
                                let inv_count = all_invoices
                                    .iter()
                                    .filter(|i| i.reservation_id.as_deref() == Some(r.id.as_str()) && i.status != "voided")
                                    .count();
                                let r_ci = r.clone();
                                let r_co = r.clone();
                                let r_inv = r.clone();
                                let r_can = r.clone();
                                let st = r.status.clone();
                                let rno = r.reservation_no.clone();
                                rsx! {
                                    tr { key: "{r.segment_id}",
                                        td { class: "mono", "{rno}" }
                                        td { strong { "{r.guest_name}" } }
                                        td { "{r.room_number} ({r.room_type_name})" }
                                        td { class: "mono", "{r.check_in_date}" }
                                        td { class: "mono", "{r.check_out_date}" }
                                        td { class: "mono", style: "text-align:right;", strong { "{amt}" } }
                                        td { style: "text-align:center;",
                                            span { class: "pms-status-fixed", BookingBadge { status: st.clone() } }
                                        }
                                        td {
                                            div { class: "pms-res-actions",
                                                // Slot 1: Stay action (Check-in / Check-out / empty spacer)
                                                if st == "confirmed" {
                                                    button {
                                                        class: "pms-act-btn pms-act-checkin",
                                                        onclick: move |_| {
                                                            key_card_ref.set(String::new());
                                                            checkin_target.set(Some(r_ci.clone()));
                                                        },
                                                        "Check-in"
                                                    }
                                                } else if st == "checked_in" {
                                                    button {
                                                        class: "pms-act-btn pms-act-checkout",
                                                        onclick: move |_| {
                                                            checkout_target.set(Some(r_co.clone()));
                                                        },
                                                        "Check-out"
                                                    }
                                                } else {
                                                    span { class: "pms-act-empty", "—" }
                                                }

                                                // Slot 2: Invoice (always vertically aligned)
                                                if st != "cancelled" {
                                                    button {
                                                        class: if inv_count > 0 { "pms-act-btn pms-act-inv-has" } else { "pms-act-btn pms-act-inv" },
                                                        onclick: move |_| {
                                                            inv_extra_desc.set(String::new());
                                                            inv_extra_amt.set(String::new());
                                                            inv_disc_amt.set(String::new());
                                                            invoice_target.set(Some(r_inv.clone()));
                                                        },
                                                        span { "Invoice" }
                                                        if inv_count > 0 {
                                                            span { class: "pms-act-count", "{inv_count}" }
                                                        }
                                                    }
                                                } else {
                                                    span { class: "pms-act-empty", "—" }
                                                }

                                                // Slot 3: Cancel (always vertically aligned)
                                                if st == "confirmed" || st == "pending" {
                                                    button {
                                                        class: "pms-act-btn pms-act-cancel",
                                                        onclick: move |_| {
                                                            cancel_reason.set("Guest request".to_owned());
                                                            cancel_target.set(Some(r_can.clone()));
                                                        },
                                                        "Cancel"
                                                    }
                                                } else {
                                                    span { class: "pms-act-empty", "" }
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

        // Check-in Modal
        if let Some(target) = ci_modal {
            {
                let stay_lbl = format!("{} → {}", target.check_in_date, target.check_out_date);
                let amt_lbl = format_minor(target.total_room_charge_minor, &target.currency_code, 2);
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", onsubmit: submit_checkin,
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title",
                                    PmsIcon { name: "checkin", size: 16, color: "#16a34a" }
                                    "Confirm Check-In"
                                }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| checkin_target.set(None), "Close" }
                            }
                            div { class: "pms-kv", span { "Reservation No." } strong { class: "mono", "{target.reservation_no}" } }
                            div { class: "pms-kv", span { "Guest" } strong { "{target.guest_name}" } }
                            div { class: "pms-kv", span { "Room" } strong { "{target.room_number} — {target.room_type_name}" } }
                            div { class: "pms-kv", span { "Stay Dates" } strong { "{stay_lbl}" } }
                            div { class: "pms-kv", span { "Room Charge" } strong { "{amt_lbl}" } }
                            div { class: "pms-field",
                                label { "Key Card / Room Key Ref (optional)" }
                                input {
                                    class: "pms-input",
                                    placeholder: "e.g. KEY-101",
                                    value: "{key_card_ref}",
                                    oninput: move |e| key_card_ref.set(e.value()),
                                }
                            }
                            div { class: "pms-alert c-green",
                                "Room status will automatically change to Occupied."
                            }
                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| checkin_target.set(None), "Cancel" }
                                button { class: "pms-btn pms-btn-green", r#type: "submit", "Confirm Check-In" }
                            }
                        }
                    }
                }
            }
        }

        // Check-out Modal
        if let Some(target) = co_modal {
            {
                let linked_invs: Vec<_> = all_invoices
                    .iter()
                    .filter(|i| i.reservation_id.as_deref() == Some(target.id.as_str()) && i.status != "voided")
                    .cloned()
                    .collect();
                let outstanding: i64 = linked_invs.iter().map(|i| i.outstanding_minor).sum();
                let has_due = outstanding > 0;
                let due_lbl = format_minor(outstanding, &target.currency_code, 2);
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog",
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title",
                                    PmsIcon { name: "checkout", size: 16, color: "#dc2626" }
                                    "Confirm Check-Out"
                                }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| checkout_target.set(None), "Close" }
                            }
                            div { class: "pms-kv", span { "Reservation No." } strong { class: "mono", "{target.reservation_no}" } }
                            div { class: "pms-kv", span { "Guest" } strong { "{target.guest_name}" } }
                            div { class: "pms-kv", span { "Room" } strong { "{target.room_number} — {target.room_type_name}" } }
                            div { class: "pms-kv", span { "Check-out Date" } strong { "{target.check_out_date}" } }
                            if has_due {
                                div { class: "pms-alert c-yellow",
                                    span { "Outstanding Balance: {due_lbl}" }
                                    button {
                                        class: "pms-btn pms-btn-primary",
                                        style: "height:24px; font-size:11px;",
                                        onclick: move |_| {
                                            checkout_target.set(None);
                                            ctx.sub_tab.set("invoices".to_owned());
                                            ctx.open_page(Page::Billing);
                                        },
                                        "Open Billing"
                                    }
                                }
                            } else if linked_invs.is_empty() {
                                div { class: "pms-alert c-blue",
                                    "No invoice created yet for this stay. You can create one now or after check-out."
                                }
                            } else {
                                div { class: "pms-alert c-green",
                                    "All linked invoices are fully settled."
                                }
                            }
                            div { class: "pms-alert c-gray",
                                "After check-out, Room {target.room_number} changes to Cleaning and a Housekeeping task is auto-created."
                            }
                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| checkout_target.set(None), "Cancel" }
                                button { class: "pms-btn pms-btn-danger", onclick: submit_checkout, "Confirm Check-Out" }
                            }
                        }
                    }
                }
            }
        }

        // Invoice Modal (View existing invoices / Print / Open Billing / Create new)
        if let Some(target) = inv_modal {
            {
                let linked_invs: Vec<_> = all_invoices
                    .iter()
                    .filter(|i| i.reservation_id.as_deref() == Some(target.id.as_str()) && i.status != "voided")
                    .cloned()
                    .collect();
                let stay_amt = format_minor(target.total_room_charge_minor, &target.currency_code, 2);
                let has_existing = !linked_invs.is_empty();
                let create_btn_lbl = if has_existing {
                    "Create Additional Invoice"
                } else {
                    "Create Invoice"
                };
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog", style: "max-width:600px;",
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title",
                                    PmsIcon { name: "billing", size: 16, color: "#1a56db" }
                                    "Invoice — {target.reservation_no}"
                                }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| invoice_target.set(None), "Close" }
                            }
                            div { class: "pms-kv", span { "Guest" } strong { "{target.guest_name}" } }
                            div { class: "pms-kv", span { "Room" } strong { "{target.room_number} ({target.room_type_name})" } }
                            div { class: "pms-kv", span { "Frozen Room Charge Snapshot" } strong { "{stay_amt}" } }

                            if has_existing {
                                div { class: "pms-card", style: "background:#f8fafd;",
                                    div { class: "pms-card-head",
                                        h4 { class: "pms-card-title", "Existing Invoice(s) ({linked_invs.len()})" }
                                        button {
                                            class: "pms-btn pms-btn-primary",
                                            style: "height:26px; font-size:11.5px;",
                                            onclick: move |_| {
                                                invoice_target.set(None);
                                                ctx.sub_tab.set("invoices".to_owned());
                                                ctx.open_page(Page::Billing);
                                            },
                                            "Open in Billing & Payment"
                                        }
                                    }
                                    div { class: "pms-table-wrap",
                                        table { class: "pms-table",
                                            thead {
                                                tr {
                                                    th { "Invoice No." }
                                                    th { "Total" }
                                                    th { "Balance" }
                                                    th { "Status" }
                                                    th { "Print" }
                                                }
                                            }
                                            tbody {
                                                for inv in linked_invs {
                                                    {
                                                        let inv_id_p = inv.id.clone();
                                                        let tot_s = format_minor(inv.total_minor, &inv.currency_code, 2);
                                                        let bal_s = format_minor(inv.outstanding_minor, &inv.currency_code, 2);
                                                        rsx! {
                                                            tr { key: "{inv.id}",
                                                                td { class: "mono", "{inv.invoice_no}" }
                                                                td { class: "mono", "{tot_s}" }
                                                                td { class: "mono", strong { "{bal_s}" } }
                                                                td { PaymentBadge { status: inv.payment_status.clone() } }
                                                                td {
                                                                    button {
                                                                        class: "pms-btn",
                                                                        style: "height:24px; padding:0 8px; font-size:11px;",
                                                                        onclick: move |_| {
                                                                            let Some(tok) = ctx.token_opt() else { return };
                                                                            let pk = inv_preview_paper.read().clone();
                                                                            let ps = match pk.as_str() {
                                                                                "a5" => PaperSize::A5,
                                                                                "letter" => PaperSize::Letter,
                                                                                "t80" => PaperSize::Thermal80mm,
                                                                                "t58" => PaperSize::Thermal58mm,
                                                                                _ => PaperSize::A4,
                                                                            };
                                                                            match ctx.svc().generate_invoice_preview(&tok, &inv_id_p, ps) {
                                                                                Ok(doc) => {
                                                                                    inv_preview_id.set(Some(inv_id_p.clone()));
                                                                                    inv_preview_html.set(Some(doc.html));
                                                                                }
                                                                                Err(e) => ctx.notify("error", e.to_string()),
                                                                            }
                                                                        },
                                                                        "Preview / Print"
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

                            form { class: "pms-card", onsubmit: submit_invoice,
                                div { class: "pms-card-head",
                                    h4 { class: "pms-card-title", "{create_btn_lbl}" }
                                }
                                if has_existing {
                                    div { class: "pms-alert c-yellow",
                                        "An invoice already exists above. Only create another invoice if you need a separate bill."
                                    }
                                }
                                div { class: "pms-form-grid",
                                    div { class: "pms-field",
                                        label { "Extra Charge Description (optional)" }
                                        input {
                                            class: "pms-input",
                                            placeholder: "e.g. Breakfast / Extra Bed",
                                            value: "{inv_extra_desc}",
                                            oninput: move |e| inv_extra_desc.set(e.value()),
                                        }
                                    }
                                    div { class: "pms-field",
                                        label { "Extra Charge Amount (optional)" }
                                        input {
                                            class: "pms-input",
                                            placeholder: "0.00",
                                            value: "{inv_extra_amt}",
                                            oninput: move |e| inv_extra_amt.set(e.value()),
                                        }
                                    }
                                    div { class: "pms-field",
                                        label { "Discount Amount (optional)" }
                                        input {
                                            class: "pms-input",
                                            placeholder: "0.00",
                                            value: "{inv_disc_amt}",
                                            oninput: move |e| inv_disc_amt.set(e.value()),
                                        }
                                    }
                                }
                                p { class: "pms-page-sub", "Active property tax rules (SST / tourism tax) are applied automatically." }
                                div { class: "pms-row", style: "justify-content:flex-end;",
                                    button { class: "pms-btn", r#type: "button", onclick: move |_| invoice_target.set(None), "Close" }
                                    button { class: "pms-btn pms-btn-primary", r#type: "submit", "{create_btn_lbl}" }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Invoice Print Preview Modal (Official Hotel Invoice + Print Now / Save & Open PDF)
        if let Some(html) = preview_opt {
            {
                let cur_p = inv_preview_paper.read().clone();
                let pid_change = inv_preview_id.read().clone();
                let pid_save = inv_preview_id.read().clone();
                let p_save = cur_p.clone();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog", style: "max-width:860px; width:95vw;",
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title",
                                    PmsIcon { name: "print", size: 16, color: "#1a56db" }
                                    "Official Hotel Invoice"
                                }
                                div { class: "pms-row", style: "gap:6px;",
                                    select {
                                        class: "pms-select",
                                        style: "height:30px;",
                                        value: "{cur_p}",
                                        onchange: move |e| {
                                            let pk = e.value();
                                            inv_preview_paper.set(pk.clone());
                                            let (Some(tok), Some(iid)) = (ctx.token_opt(), pid_change.clone()) else { return };
                                            let ps = match pk.as_str() {
                                                "a5" => PaperSize::A5,
                                                "letter" => PaperSize::Letter,
                                                "t80" => PaperSize::Thermal80mm,
                                                "t58" => PaperSize::Thermal58mm,
                                                _ => PaperSize::A4,
                                            };
                                            match ctx.svc().generate_invoice_preview(&tok, &iid, ps) {
                                                Ok(doc) => inv_preview_html.set(Some(doc.html)),
                                                Err(err) => ctx.notify("error", err.to_string()),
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
                                        onclick: move |_| crate::ui::trigger_iframe_print("sc-res-inv-frame"),
                                        PmsIcon { name: "print", size: 14, color: "#ffffff" }
                                        "Print Now"
                                    }
                                    button {
                                        class: "pms-btn pms-btn-primary",
                                        onclick: move |_| {
                                            let (Some(tok), Some(iid)) = (ctx.token_opt(), pid_save.clone()) else { return };
                                            let ps = match p_save.as_str() {
                                                "a5" => PaperSize::A5,
                                                "letter" => PaperSize::Letter,
                                                "t80" => PaperSize::Thermal80mm,
                                                "t58" => PaperSize::Thermal58mm,
                                                _ => PaperSize::A4,
                                            };
                                            match ctx.svc().save_invoice_pdf(&tok, &iid, ps) {
                                                Ok(path) => {
                                                    crate::ui::open_local_file_with_os(&path);
                                                    ctx.notify("success", format!("PDF saved & opened: {path}"));
                                                }
                                                Err(err) => ctx.notify("error", err.to_string()),
                                            }
                                        },
                                        "Save PDF"
                                    }
                                    button { class: "pms-btn", onclick: move |_| inv_preview_html.set(None), "Close" }
                                }
                            }
                            iframe {
                                id: "sc-res-inv-frame",
                                class: "pms-preview-frame",
                                style: "height:620px; background:#e6ebf2;",
                                srcdoc: "{html}",
                            }
                        }
                    }
                }
            }
        }

        // Cancel Reservation Modal
        if let Some(target) = can_modal {
            {
                let stay_lbl = format!("{} → {}", target.check_in_date, target.check_out_date);
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", onsubmit: submit_cancel,
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title", "Cancel Reservation" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| cancel_target.set(None), "Close" }
                            }
                            div { class: "pms-kv", span { "Reservation No." } strong { class: "mono", "{target.reservation_no}" } }
                            div { class: "pms-kv", span { "Guest" } strong { "{target.guest_name}" } }
                            div { class: "pms-kv", span { "Room" } strong { "{target.room_number}" } }
                            div { class: "pms-kv", span { "Stay Dates" } strong { "{stay_lbl}" } }
                            div { class: "pms-field",
                                label { "Cancellation Reason" }
                                input {
                                    class: "pms-input",
                                    placeholder: "Guest request / change of plan",
                                    value: "{cancel_reason}",
                                    oninput: move |e| cancel_reason.set(e.value()),
                                    required: true,
                                }
                            }
                            div { class: "pms-alert c-red",
                                "Room {target.room_number} will be released immediately for new bookings. This action is recorded in the audit log."
                            }
                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| cancel_target.set(None), "Keep Reservation" }
                                button { class: "pms-btn pms-btn-danger", r#type: "submit", "Confirm Cancel" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Guest Management screen (IC/Passport numbers are encrypted at rest and masked in UI).
#[component]
pub fn GuestsView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut search = use_signal(String::new);
    let mut show_modal = use_signal(|| false);
    let mut editing_id = use_signal(|| None::<String>);
    let mut editing_masked = use_signal(|| None::<String>);

    // Personal Details
    let mut salutation = use_signal(String::new);
    let mut full_name = use_signal(String::new);
    let mut gender = use_signal(String::new);
    let mut dob = use_signal(String::new);
    let mut category = use_signal(|| "regular".to_owned());
    let mut nationality = use_signal(|| "MY".to_owned());

    // Contact & Company
    let mut phone = use_signal(String::new);
    let mut alt_phone = use_signal(String::new);
    let mut email = use_signal(String::new);
    let mut company_name = use_signal(String::new);

    // Address
    let mut address = use_signal(String::new);
    let mut city = use_signal(String::new);
    let mut state_name = use_signal(String::new);
    let mut postal_code = use_signal(String::new);
    let mut country_code = use_signal(|| "Malaysia".to_owned());

    // Identity, Emergency & Preferences
    let mut doc_type = use_signal(|| "ic".to_owned());
    let mut doc_num = use_signal(String::new);
    let mut ec_name = use_signal(String::new);
    let mut ec_phone = use_signal(String::new);
    let mut vehicle_plate = use_signal(String::new);
    let mut room_pref = use_signal(String::new);
    let mut notes = use_signal(String::new);

    let mut reset_form = move || {
        editing_id.set(None);
        editing_masked.set(None);
        salutation.set(String::new());
        full_name.set(String::new());
        gender.set(String::new());
        dob.set(String::new());
        category.set("regular".to_owned());
        nationality.set("MY".to_owned());
        phone.set(String::new());
        alt_phone.set(String::new());
        email.set(String::new());
        company_name.set(String::new());
        address.set(String::new());
        city.set(String::new());
        state_name.set(String::new());
        postal_code.set(String::new());
        country_code.set("Malaysia".to_owned());
        doc_type.set("ic".to_owned());
        doc_num.set(String::new());
        ec_name.set(String::new());
        ec_phone.set(String::new());
        vehicle_plate.set(String::new());
        room_pref.set(String::new());
        notes.set(String::new());
    };

    let mut load_guest_into_form = move |g: GuestDto| {
        editing_id.set(Some(g.id));
        editing_masked.set(g.id_doc_masked);
        salutation.set(g.salutation.unwrap_or_default());
        full_name.set(g.full_name);
        gender.set(g.gender.unwrap_or_default());
        dob.set(g.date_of_birth.unwrap_or_default());
        category.set(g.category);
        nationality.set(g.nationality_code.unwrap_or_else(|| "MY".to_owned()));
        phone.set(g.phone.unwrap_or_default());
        alt_phone.set(g.alt_phone.unwrap_or_default());
        email.set(g.email.unwrap_or_default());
        company_name.set(g.company_name.unwrap_or_default());
        address.set(g.address.unwrap_or_default());
        city.set(g.city.unwrap_or_default());
        state_name.set(g.state.unwrap_or_default());
        postal_code.set(g.postal_code.unwrap_or_default());
        country_code.set(g.country_code.unwrap_or_else(|| "Malaysia".to_owned()));
        doc_type.set(g.id_doc_type.unwrap_or_else(|| "ic".to_owned()));
        doc_num.set(String::new());
        ec_name.set(g.emergency_contact_name.unwrap_or_default());
        ec_phone.set(g.emergency_contact_phone.unwrap_or_default());
        vehicle_plate.set(g.vehicle_plate_no.unwrap_or_default());
        room_pref.set(g.room_preference.unwrap_or_default());
        notes.set(g.notes.unwrap_or_default());
        show_modal.set(true);
    };

    let q = search.read().trim().to_ascii_lowercase();
    let rows: Vec<_> = ctx
        .guests
        .read()
        .iter()
        .filter(|g| {
            q.is_empty()
                || g.full_name.to_ascii_lowercase().contains(&q)
                || g.guest_code.to_ascii_lowercase().contains(&q)
                || g.phone
                    .as_deref()
                    .is_some_and(|p| p.to_ascii_lowercase().contains(&q))
                || g.email
                    .as_deref()
                    .is_some_and(|e| e.to_ascii_lowercase().contains(&q))
                || g.company_name
                    .as_deref()
                    .is_some_and(|c| c.to_ascii_lowercase().contains(&q))
                || g.vehicle_plate_no
                    .as_deref()
                    .is_some_and(|v| v.to_ascii_lowercase().contains(&q))
        })
        .cloned()
        .collect();

    let submit_guest = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let to_opt = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_owned())
            }
        };
        let input = GuestInput {
            salutation: to_opt(&salutation.read()),
            full_name: full_name.read().clone(),
            gender: to_opt(&gender.read()),
            date_of_birth: to_opt(&dob.read()),
            phone: to_opt(&phone.read()),
            alt_phone: to_opt(&alt_phone.read()),
            email: to_opt(&email.read()),
            company_name: to_opt(&company_name.read()),
            address: to_opt(&address.read()),
            city: to_opt(&city.read()),
            state: to_opt(&state_name.read()),
            postal_code: to_opt(&postal_code.read()),
            country_code: to_opt(&country_code.read()),
            nationality_code: to_opt(&nationality.read()),
            category: category.read().clone(),
            id_doc_type: to_opt(&doc_type.read()),
            id_doc_number: to_opt(&doc_num.read()),
            emergency_contact_name: to_opt(&ec_name.read()),
            emergency_contact_phone: to_opt(&ec_phone.read()),
            vehicle_plate_no: to_opt(&vehicle_plate.read()),
            room_preference: to_opt(&room_pref.read()),
            notes: to_opt(&notes.read()),
        };

        let cur_edit = editing_id.read().clone();
        let was_edit = cur_edit.is_some();
        let res = match cur_edit {
            Some(id) => ctx.svc().update_guest(&tok, &id, input),
            None => ctx.svc().create_guest_full(&tok, input),
        };
        match res {
            Ok(g) => {
                reset_form();
                show_modal.set(false);
                ctx.refresh();
                let msg = if was_edit {
                    format!("Guest '{}' updated.", g.full_name)
                } else {
                    format!("Guest '{}' saved ({}).", g.full_name, g.guest_code)
                };
                ctx.notify("success", msg);
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let is_editing = editing_id.read().is_some();
    let existing_masked = editing_masked.read().clone();
    let doc_placeholder = match existing_masked.as_deref() {
        Some(m) => format!("Current: {m} — leave blank to keep"),
        None => "Optional — hidden in guest list".to_owned(),
    };

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "guests", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "Guest Management" }
                    p { class: "pms-page-sub", "Complete guest registration profiles with protected ID/passport storage." }
                }
            }
            button {
                class: "pms-btn pms-btn-primary",
                onclick: move |_| {
                    reset_form();
                    show_modal.set(true);
                },
                "+ Add Guest"
            }
        }

        div { class: "pms-filterbar",
            input {
                class: "pms-input",
                style: "min-width:290px;",
                placeholder: "Search name, code, phone, email, company, plate...",
                value: "{search}",
                oninput: move |e| search.set(e.value()),
            }
            span { class: "pms-filter-lbl", "Total: {rows.len()} guest(s)" }
        }

        div { class: "pms-table-wrap",
            if rows.is_empty() {
                div { class: "pms-empty", "No guests recorded yet. Click '+ Add Guest' to create one." }
            } else {
                table { class: "pms-table",
                    thead {
                        tr {
                            th { "Code" }
                            th { "Guest Name" }
                            th { "Phone" }
                            th { "Category" }
                            th { "Nationality" }
                            th { "Vehicle" }
                            th { "ID / Passport" }
                            th { "Stays" }
                            th { style: "width:76px;", "Actions" }
                        }
                    }
                    tbody {
                        for g in rows {
                            {
                                let g_edit = g.clone();
                                let display_name = match g.salutation.as_deref().filter(|s| !s.trim().is_empty()) {
                                    Some(sal) => format!("{sal} {}", g.full_name),
                                    None => g.full_name.clone(),
                                };
                                let company_sub = g.company_name.clone().unwrap_or_default();
                                let ph = g.phone.clone().unwrap_or_else(|| "-".to_owned());
                                let nat = g.nationality_code.clone().unwrap_or_else(|| "-".to_owned());
                                let veh = g.vehicle_plate_no.clone().unwrap_or_else(|| "-".to_owned());
                                let masked = g.id_doc_masked.clone().unwrap_or_else(|| "-".to_owned());
                                let cat_s = guest_category_label(&g.category);
                                rsx! {
                                    tr { key: "{g.id}",
                                        td { class: "mono", "{g.guest_code}" }
                                        td {
                                            strong { "{display_name}" }
                                            if !company_sub.is_empty() {
                                                div { style: "font-size:11px; color:#64748b;", "{company_sub}" }
                                            }
                                        }
                                        td { "{ph}" }
                                        td { span { class: "pms-badge c-blue", "{cat_s}" } }
                                        td { "{nat}" }
                                        td { class: "mono", "{veh}" }
                                        td { class: "mono", "{masked}" }
                                        td { "{g.reservations_count}" }
                                        td {
                                            button {
                                                class: "pms-btn",
                                                style: "height:25px; padding:0 10px; font-size:11px;",
                                                onclick: move |_| load_guest_into_form(g_edit.clone()),
                                                "Edit"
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

        if *show_modal.read() {
            div { class: "pms-dialog-backdrop",
                form { class: "pms-dialog", style: "max-width:680px; width:95vw;", onsubmit: submit_guest,
                    div { class: "pms-card-head",
                        h3 { class: "pms-card-title", if is_editing { "Edit Guest Profile" } else { "Add Guest Profile" } }
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_modal.set(false), "Close" }
                    }

                    // Section 1: Personal Details
                    div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em;", "Personal Details" }
                    div { class: "pms-form-grid", style: "grid-template-columns: 165px 1fr 130px;",
                        div { class: "pms-field",
                            label { "Title" }
                            select { class: "pms-select", value: "{salutation}", onchange: move |e| salutation.set(e.value()),
                                option { value: "", "-" }
                                optgroup { label: "General",
                                    option { value: "Mr", "Mr" }
                                    option { value: "Mrs", "Mrs" }
                                    option { value: "Ms", "Ms" }
                                    option { value: "Tuan", "Tuan" }
                                    option { value: "Encik", "Encik" }
                                    option { value: "Puan", "Puan" }
                                    option { value: "Cik", "Cik" }
                                    option { value: "Dr", "Dr" }
                                    option { value: "Prof", "Prof" }
                                    option { value: "Ir", "Ir" }
                                    option { value: "Ts", "Ts" }
                                    option { value: "Haji", "Haji" }
                                    option { value: "Hajah", "Hajah" }
                                }
                                optgroup { label: "Sabah & Sarawak",
                                    option { value: "Datuk Patinggi", "Datuk Patinggi" }
                                    option { value: "Datuk Amar", "Datuk Amar" }
                                    option { value: "Datuk Seri Panglima", "Datuk Seri Panglima" }
                                    option { value: "Datuk", "Datuk" }
                                    option { value: "Datin Patinggi", "Datin Patinggi" }
                                    option { value: "Datin Amar", "Datin Amar" }
                                    option { value: "Datin Seri Panglima", "Datin Seri Panglima" }
                                    option { value: "Datin", "Datin" }
                                    option { value: "OKK", "OKK" }
                                    option { value: "Pengiran", "Pengiran" }
                                    option { value: "Awang", "Awang" }
                                    option { value: "Awangku", "Awangku" }
                                    option { value: "Dayang", "Dayang" }
                                    option { value: "Dayangku", "Dayangku" }
                                    option { value: "Abang", "Abang" }
                                    option { value: "Temenggong", "Temenggong" }
                                    option { value: "Pemanca", "Pemanca" }
                                    option { value: "Penghulu", "Penghulu" }
                                    option { value: "Tuai Rumah", "Tuai Rumah" }
                                }
                                optgroup { label: "Federal / Others",
                                    option { value: "Tun", "Tun" }
                                    option { value: "Toh Puan", "Toh Puan" }
                                    option { value: "Tan Sri", "Tan Sri" }
                                    option { value: "Puan Sri", "Puan Sri" }
                                    option { value: "Dato' Seri", "Dato' Seri" }
                                    option { value: "Datin Seri", "Datin Seri" }
                                    option { value: "Dato'", "Dato'" }
                                }
                            }
                        }
                        div { class: "pms-field",
                            label { "Full Name *" }
                            input { class: "pms-input", value: "{full_name}", oninput: move |e| full_name.set(e.value()), placeholder: "As per IC / Passport", required: true }
                        }
                        div { class: "pms-field",
                            label { "Gender" }
                            select { class: "pms-select", value: "{gender}", onchange: move |e| gender.set(e.value()),
                                option { value: "", "Not specified" }
                                option { value: "male", "Male" }
                                option { value: "female", "Female" }
                                option { value: "other", "Other" }
                            }
                        }
                    }
                    div { class: "pms-form-grid", style: "grid-template-columns: repeat(3, 1fr);",
                        div { class: "pms-field",
                            label { "Date of Birth" }
                            input { class: "pms-input", r#type: "date", value: "{dob}", oninput: move |e| dob.set(e.value()) }
                        }
                        div { class: "pms-field",
                            label { "Category" }
                            select { class: "pms-select", value: "{category}", onchange: move |e| category.set(e.value()),
                                option { value: "regular", "Regular" }
                                option { value: "vip", "VIP" }
                                option { value: "returning", "Returning" }
                                option { value: "corporate", "Corporate" }
                                option { value: "group", "Group" }
                            }
                        }
                        div { class: "pms-field",
                            label { "Nationality" }
                            input { class: "pms-input", value: "{nationality}", oninput: move |e| nationality.set(e.value()), placeholder: "e.g. MY, SG, ID" }
                        }
                    }

                    // Section 2: Contact & Company
                    div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em; margin-top:4px;", "Contact & Company" }
                    div { class: "pms-form-grid", style: "grid-template-columns: repeat(2, 1fr);",
                        div { class: "pms-field",
                            label { "Phone / WhatsApp" }
                            input { class: "pms-input", value: "{phone}", oninput: move |e| phone.set(e.value()), placeholder: "e.g. 012-345 6789" }
                        }
                        div { class: "pms-field",
                            label { "Alternate Phone" }
                            input { class: "pms-input", value: "{alt_phone}", oninput: move |e| alt_phone.set(e.value()), placeholder: "Optional secondary number" }
                        }
                        div { class: "pms-field",
                            label { "Email (Optional)" }
                            input { class: "pms-input", r#type: "email", value: "{email}", oninput: move |e| email.set(e.value()), placeholder: "guest@example.com" }
                        }
                        div { class: "pms-field",
                            label { "Company / Organization" }
                            input { class: "pms-input", value: "{company_name}", oninput: move |e| company_name.set(e.value()), placeholder: "For corporate bookings & invoices" }
                        }
                    }

                    // Section 3: Address
                    div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em; margin-top:4px;", "Address" }
                    div { class: "pms-field",
                        label { "Street Address" }
                        input { class: "pms-input", value: "{address}", oninput: move |e| address.set(e.value()), placeholder: "House / unit no., street name" }
                    }
                    div { class: "pms-form-grid", style: "grid-template-columns: 1fr 1fr 110px 130px;",
                        div { class: "pms-field",
                            label { "City" }
                            input { class: "pms-input", value: "{city}", oninput: move |e| city.set(e.value()), placeholder: "e.g. Kuala Lumpur" }
                        }
                        div { class: "pms-field",
                            label { "State / Province" }
                            input { class: "pms-input", value: "{state_name}", oninput: move |e| state_name.set(e.value()), placeholder: "e.g. Selangor" }
                        }
                        div { class: "pms-field",
                            label { "Postal Code" }
                            input { class: "pms-input", value: "{postal_code}", oninput: move |e| postal_code.set(e.value()), placeholder: "e.g. 50000" }
                        }
                        div { class: "pms-field",
                            label { "Country" }
                            input { class: "pms-input", value: "{country_code}", oninput: move |e| country_code.set(e.value()), placeholder: "Malaysia" }
                        }
                    }

                    // Section 4: Identity, Emergency & Preferences
                    div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em; margin-top:4px;", "Identity, Emergency Contact & Preferences" }
                    div { class: "pms-form-grid", style: "grid-template-columns: repeat(2, 1fr);",
                        div { class: "pms-field",
                            label { "ID Document Type" }
                            select { class: "pms-select", value: "{doc_type}", onchange: move |e| doc_type.set(e.value()),
                                option { value: "ic", "IC / MyKad" }
                                option { value: "passport", "Passport" }
                                option { value: "driving_license", "Driving License" }
                                option { value: "other", "Other" }
                            }
                        }
                        div { class: "pms-field",
                            label { "ID / Passport No. (Protected)" }
                            input {
                                class: "pms-input",
                                value: "{doc_num}",
                                oninput: move |e| doc_num.set(e.value()),
                                placeholder: "{doc_placeholder}",
                            }
                        }
                        div { class: "pms-field",
                            label { "Emergency Contact Name" }
                            input { class: "pms-input", value: "{ec_name}", oninput: move |e| ec_name.set(e.value()), placeholder: "Family or next of kin" }
                        }
                        div { class: "pms-field",
                            label { "Emergency Contact Phone" }
                            input { class: "pms-input", value: "{ec_phone}", oninput: move |e| ec_phone.set(e.value()), placeholder: "e.g. 012-987 6543" }
                        }
                        div { class: "pms-field",
                            label { "Vehicle Plate No." }
                            input { class: "pms-input", value: "{vehicle_plate}", oninput: move |e| vehicle_plate.set(e.value()), placeholder: "e.g. WAB 1234 (for parking)" }
                        }
                        div { class: "pms-field",
                            label { "Room Preference" }
                            input { class: "pms-input", value: "{room_pref}", oninput: move |e| room_pref.set(e.value()), placeholder: "e.g. Non-smoking, High floor" }
                        }
                    }
                    div { class: "pms-row", style: "gap:5px;",
                        for tag in ["Non-smoking", "High Floor", "Quiet Room", "Near Lift", "King Bed", "Twin Bed", "Extra Pillow"] {
                            {
                                let tag_s = tag.to_owned();
                                rsx! {
                                    button {
                                        class: "pms-chip",
                                        r#type: "button",
                                        onclick: move |_| {
                                            let cur = room_pref.read().clone();
                                            if cur.trim().is_empty() {
                                                room_pref.set(tag_s.clone());
                                            } else if !cur.to_ascii_lowercase().contains(&tag_s.to_ascii_lowercase()) {
                                                room_pref.set(format!("{cur}, {tag_s}"));
                                            }
                                        },
                                        "+ {tag}"
                                    }
                                }
                            }
                        }
                    }
                    div { class: "pms-field",
                        label { "Notes / Special Requests" }
                        input { class: "pms-input", value: "{notes}", oninput: move |e| notes.set(e.value()), placeholder: "Allergies, late arrival notes, VIP requests..." }
                    }

                    div { class: "pms-row", style: "justify-content:flex-end; margin-top:4px;",
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_modal.set(false), "Cancel" }
                        button { class: "pms-btn pms-btn-primary", r#type: "submit", if is_editing { "Update Guest" } else { "Save Guest" } }
                    }
                }
            }
        }
    }
}

/// Rate & Pricing screen: Room Type base rates + Property Tax & Service Charge Rules.
#[component]
pub fn PricingView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let props = ctx.properties.read().clone();
    let rts = ctx.room_types.read().clone();
    let default_prop = ctx
        .active_property_id
        .read()
        .clone()
        .or_else(|| props.first().map(|p| p.id.clone()))
        .unwrap_or_default();
    let mut prop_id = use_signal(move || default_prop);
    let mut taxes = use_signal(Vec::<TaxRuleDto>::new);
    let mut editing_tax_id = use_signal(|| None::<String>);
    let mut delete_target = use_signal(|| None::<TaxRuleDto>);
    let mut tax_code = use_signal(|| "SST".to_owned());
    let mut tax_name = use_signal(|| "SST 8%".to_owned());
    let mut calc_type = use_signal(|| "percent_bp".to_owned());
    let mut rate_val = use_signal(|| "8.00".to_owned());

    let mut reload_taxes = move |pid_s: &str| {
        if pid_s.is_empty() {
            taxes.set(Vec::new());
            return;
        }
        if let Some(tok) = ctx.token_opt() {
            if let Ok(list) = ctx.svc().list_tax_rules(&tok, pid_s) {
                taxes.set(list);
            }
        }
    };

    use_effect(move || {
        let pid = prop_id.read().clone();
        if pid.is_empty() {
            return;
        }
        if let Some(tok) = ctx.token_opt() {
            if let Ok(list) = ctx.svc().list_tax_rules(&tok, &pid) {
                taxes.set(list);
            }
        }
    });

    let mut reset_tax_form = move || {
        editing_tax_id.set(None);
        tax_code.set("".to_owned());
        tax_name.set("".to_owned());
        calc_type.set("percent_bp".to_owned());
        rate_val.set("".to_owned());
    };

    let save_tax = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let pid = prop_id.read().clone();
        let tc = tax_code.read().clone();
        let tn = tax_name.read().clone();
        let ct = calc_type.read().clone();
        let raw_rv = rate_val.read().clone();
        let Some(rv) = parse_decimal_minor(&raw_rv, 2) else {
            ctx.notify("error", "Enter a valid rate value (e.g. 8 or 8.00).");
            return;
        };
        let cur_edit = editing_tax_id.read().clone();
        let res = match cur_edit {
            Some(ref tid) => ctx.svc().update_tax_rule(&tok, tid, &tc, &tn, &ct, rv),
            None => ctx.svc().create_tax_rule(&tok, &pid, &tc, &tn, &ct, rv),
        };
        match res {
            Ok(_) => {
                let msg = if cur_edit.is_some() {
                    "Tax rule updated."
                } else {
                    "Tax rule added."
                };
                reset_tax_form();
                reload_taxes(&pid);
                ctx.notify("success", msg);
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let confirm_remove_tax = move |_| {
        let Some(target) = delete_target.read().clone() else {
            return;
        };
        let Some(tok) = ctx.token_opt() else { return };
        let pid = prop_id.read().clone();
        match ctx.svc().delete_tax_rule(&tok, &target.id) {
            Ok(hard_deleted) => {
                if editing_tax_id.read().as_deref() == Some(target.id.as_str()) {
                    reset_tax_form();
                }
                delete_target.set(None);
                reload_taxes(&pid);
                let msg = if hard_deleted {
                    format!("Tax rule '{}' removed.", target.name)
                } else {
                    format!(
                        "Tax rule '{}' deactivated (kept for past invoices).",
                        target.name
                    )
                };
                ctx.notify("success", msg);
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let tax_list = taxes.read().clone();
    let is_editing_tax = editing_tax_id.read().is_some();
    let rate_lbl = if calc_type.read().as_str() == "percent_bp" {
        "Rate (%)"
    } else {
        "Amount (RM)"
    };
    let rate_ph = if calc_type.read().as_str() == "percent_bp" {
        "e.g. 8.00"
    } else {
        "e.g. 10.00"
    };
    let del_modal = delete_target.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "tag", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "Rate & Pricing" }
                    p { class: "pms-page-sub", "Manage room base rates, taxes, and service charge rules." }
                }
            }
            select {
                class: "pms-select",
                value: "{prop_id}",
                onchange: move |e| {
                    let v = e.value();
                    prop_id.set(v.clone());
                    reset_tax_form();
                    reload_taxes(&v);
                },
                for p in props {
                    option { value: "{p.id}", "{p.name} ({p.currency_code})" }
                }
            }
        }

        div { class: "pms-dash-row2", style: "grid-template-columns: 0.9fr 1.25fr;",
            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Room Type Base Rates" } }
                div { class: "pms-table-wrap",
                    if rts.is_empty() {
                        div { class: "pms-empty", "No room types configured yet." }
                    } else {
                        table { class: "pms-table",
                            thead { tr { th { "Code" } th { "Type" } th { "Capacity" } th { style: "text-align:right;", "Base Rate" } } }
                            tbody {
                                for rt in rts {
                                    {
                                        let rate = format_minor(rt.base_rate_minor, "MYR", 2);
                                        rsx! {
                                            tr { key: "{rt.id}",
                                                td { class: "mono", "{rt.code}" }
                                                td { strong { "{rt.name}" } }
                                                td { "{rt.max_adults}A / {rt.max_children}C" }
                                                td { class: "mono", style: "text-align:right;", "{rate}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "pms-card",
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", if is_editing_tax { "Edit Tax Rule" } else { "Tax & Service Charge Rules" } }
                    if is_editing_tax {
                        span { class: "pms-badge c-yellow", "Editing" }
                    }
                }
                form { style: "display:flex; flex-direction:column; gap:8px;", onsubmit: save_tax,
                    div { class: "pms-form-grid", style: "grid-template-columns: 0.7fr 1.3fr 1.15fr 0.85fr;",
                        div { class: "pms-field",
                            label { "Code" }
                            input { class: "pms-input mono", value: "{tax_code}", oninput: move |e| tax_code.set(e.value()), placeholder: "SST", required: true }
                        }
                        div { class: "pms-field",
                            label { "Name" }
                            input { class: "pms-input", value: "{tax_name}", oninput: move |e| tax_name.set(e.value()), placeholder: "SST 8%", required: true }
                        }
                        div { class: "pms-field",
                            label { "Calculation" }
                            select { class: "pms-select", value: "{calc_type}", onchange: move |e| calc_type.set(e.value()),
                                option { value: "percent_bp", "Percentage (%)" }
                                option { value: "fixed_per_night_minor", "Fixed / Night (RM)" }
                                option { value: "fixed_per_stay_minor", "Fixed / Stay (RM)" }
                            }
                        }
                        div { class: "pms-field",
                            label { "{rate_lbl}" }
                            input { class: "pms-input mono", value: "{rate_val}", oninput: move |e| rate_val.set(e.value()), placeholder: "{rate_ph}", required: true }
                        }
                    }
                    div { class: "pms-row", style: "gap:6px;",
                        button {
                            class: "pms-btn pms-btn-primary",
                            r#type: "submit",
                            if is_editing_tax { "Save Changes" } else { "+ Add Tax Rule" }
                        }
                        if is_editing_tax {
                            button {
                                class: "pms-btn",
                                r#type: "button",
                                onclick: move |_| reset_tax_form(),
                                "Cancel"
                            }
                        }
                    }
                }
                div { class: "pms-table-wrap",
                    if tax_list.is_empty() {
                        div { class: "pms-empty", "No tax rules for this property yet." }
                    } else {
                        table { class: "pms-table",
                            thead {
                                tr {
                                    th { "Code" }
                                    th { "Name" }
                                    th { "Type" }
                                    th { style: "text-align:right;", "Value" }
                                    th { style: "width:142px; text-align:right;", "Actions" }
                                }
                            }
                            tbody {
                                for t in tax_list {
                                    {
                                        let ct_s = tax_calc_type_label(&t.calc_type);
                                        let val_s = format_tax_value(&t.calc_type, t.rate_value);
                                        let t_edit = t.clone();
                                        let t_del = t.clone();
                                        let is_row_editing = editing_tax_id.read().as_deref() == Some(t.id.as_str());
                                        let row_cls = if is_row_editing { "selected" } else { "" };
                                        rsx! {
                                            tr { key: "{t.id}", class: "{row_cls}",
                                                td { class: "mono", "{t.code}" }
                                                td { "{t.name}" }
                                                td { "{ct_s}" }
                                                td { style: "text-align:right;", strong { class: "mono", "{val_s}" } }
                                                td { style: "text-align:right;",
                                                    div { class: "pms-row", style: "gap:5px; justify-content:flex-end; flex-wrap:nowrap;",
                                                        button {
                                                            class: "pms-btn",
                                                            style: "height:25px; padding:0 9px; font-size:11px;",
                                                            r#type: "button",
                                                            onclick: move |_| {
                                                                editing_tax_id.set(Some(t_edit.id.clone()));
                                                                tax_code.set(t_edit.code.clone());
                                                                tax_name.set(t_edit.name.clone());
                                                                calc_type.set(t_edit.calc_type.clone());
                                                                rate_val.set(format_minor(t_edit.rate_value, "", 2).replace(',', ""));
                                                            },
                                                            "Edit"
                                                        }
                                                        button {
                                                            class: "pms-btn pms-btn-danger",
                                                            style: "height:25px; padding:0 9px; font-size:11px;",
                                                            r#type: "button",
                                                            onclick: move |_| delete_target.set(Some(t_del.clone())),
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
            }
        }

        if let Some(target) = del_modal {
            div { class: "pms-dialog-backdrop",
                div { class: "pms-dialog", style: "max-width:420px;",
                    div { class: "pms-card-head",
                        h3 { class: "pms-card-title", "Remove Tax Rule" }
                        button { class: "pms-btn", r#type: "button", onclick: move |_| delete_target.set(None), "Close" }
                    }
                    p { style: "margin:0; font-size:12.5px; color:#334155;",
                        "Are you sure you want to remove "
                        strong { "{target.code} — {target.name}" }
                        "?"
                    }
                    p { style: "margin:0; font-size:11.5px; color:#64748b;",
                        "Future invoices will no longer apply this tax. Any past invoices already issued remain unchanged."
                    }
                    div { class: "pms-row", style: "justify-content:flex-end; gap:8px;",
                        button { class: "pms-btn", r#type: "button", onclick: move |_| delete_target.set(None), "Cancel" }
                        button { class: "pms-btn pms-btn-danger", r#type: "button", onclick: confirm_remove_tax, "Yes, Remove" }
                    }
                }
            }
        }
    }
}

/// Front Desk Check-in / Check-out queue.
#[component]
pub fn FrontDeskView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let today = Local::now().format("%Y-%m-%d").to_string();
    let res = ctx.reservations.read().clone();
    let arrivals: Vec<_> = res
        .iter()
        .filter(|r| r.status == "confirmed")
        .cloned()
        .collect();
    let in_house: Vec<_> = res
        .iter()
        .filter(|r| r.status == "checked_in")
        .cloned()
        .collect();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "checkin", size: 28, color: "#16a34a" }
                div {
                    h1 { class: "pms-page-title", "Check-in / Check-out" }
                    p { class: "pms-page-sub", "Fast front-desk desk queue for today ({today})." }
                }
            }
            button { class: "pms-btn pms-btn-primary", onclick: move |_| ctx.show_new_booking_modal.set(true), "+ New Reservation" }
        }

        div { class: "pms-dash-row2", style: "grid-template-columns:1fr 1fr;",
            div { class: "pms-card",
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", "Arrivals Ready for Check-in ({arrivals.len()})" }
                }
                if arrivals.is_empty() {
                    div { class: "pms-empty", "No pending arrivals." }
                } else {
                    table { class: "pms-table",
                        thead { tr { th { "Room" } th { "Guest" } th { "Dates" } th { "Action" } } }
                        tbody {
                            for a in arrivals {
                                {
                                    let seg = a.segment_id.clone();
                                    rsx! {
                                        tr { key: "{a.segment_id}",
                                            td { strong { "{a.room_number}" } }
                                            td { "{a.guest_name}" }
                                            td { "{a.check_in_date} → {a.check_out_date}" }
                                            td {
                                                button {
                                                    class: "pms-btn pms-btn-green",
                                                    onclick: move |_| {
                                                        let Some(tok) = ctx.token_opt() else { return };
                                                        match ctx.svc().check_in(&tok, &seg, None) {
                                                            Ok(()) => { ctx.refresh(); ctx.notify("success", "Guest checked in."); }
                                                            Err(e) => ctx.notify("error", e.to_string()),
                                                        }
                                                    },
                                                    "Check-In"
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

            div { class: "pms-card",
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", "In-House Guests ({in_house.len()})" }
                }
                if in_house.is_empty() {
                    div { class: "pms-empty", "No guests currently checked in." }
                } else {
                    table { class: "pms-table",
                        thead { tr { th { "Room" } th { "Guest" } th { "Check-out" } th { "Action" } } }
                        tbody {
                            for ih in in_house {
                                {
                                    let seg = ih.segment_id.clone();
                                    rsx! {
                                        tr { key: "{ih.segment_id}",
                                            td { strong { "{ih.room_number}" } }
                                            td { "{ih.guest_name}" }
                                            td { "{ih.check_out_date}" }
                                            td {
                                                button {
                                                    class: "pms-btn pms-btn-danger",
                                                    onclick: move |_| {
                                                        let Some(tok) = ctx.token_opt() else { return };
                                                        match ctx.svc().check_out(&tok, &seg) {
                                                            Ok(()) => { ctx.refresh(); ctx.notify("success", "Checked out & cleaning task created."); }
                                                            Err(e) => ctx.notify("error", e.to_string()),
                                                        }
                                                    },
                                                    "Check-Out"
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
    }
}

/// Housekeeping workflow: Pending -> Start -> Inspect -> Ready.
#[component]
pub fn HousekeepingView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let tasks = ctx.hk_tasks.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "broom", size: 28, color: "#d97706" }
                div {
                    h1 { class: "pms-page-title", "Housekeeping" }
                    p { class: "pms-page-sub", "Auto-created tasks on check-out. Marking 'Ready' restores room to Available." }
                }
            }
        }
        div { class: "pms-table-wrap",
            if tasks.is_empty() {
                div { class: "pms-empty", "No housekeeping tasks pending." }
            } else {
                table { class: "pms-table",
                    thead { tr { th { "Room" } th { "Date" } th { "Type" } th { "Status" } th { "Notes" } th { "Update" } } }
                    tbody {
                        for t in tasks {
                            {
                                let t1 = t.id.clone();
                                let t2 = t.id.clone();
                                let t3 = t.id.clone();
                                let notes_s = t.notes.clone().unwrap_or_else(|| "-".to_owned());
                                let type_s = hk_task_type_label(&t.task_type);
                                let (st_cls, st_lbl) = hk_task_pill(&t.status);
                                rsx! {
                                    tr { key: "{t.id}",
                                        td { strong { "{t.room_number}" } }
                                        td { "{t.task_date}" }
                                        td { "{type_s}" }
                                        td { span { class: "pms-badge {st_cls}", "{st_lbl}" } }
                                        td { "{notes_s}" }
                                        td {
                                            div { class: "pms-row", style: "gap:4px;",
                                                button { class: "pms-btn", onclick: move |_| {
                                                    let Some(tok) = ctx.token_opt() else { return };
                                                    if let Err(e) = ctx.svc().update_housekeeping_status(&tok, &t1, "in_progress") {
                                                        ctx.notify("error", e.to_string());
                                                    } else { ctx.refresh(); }
                                                }, "Start" }
                                                button { class: "pms-btn", onclick: move |_| {
                                                    let Some(tok) = ctx.token_opt() else { return };
                                                    if let Err(e) = ctx.svc().update_housekeeping_status(&tok, &t2, "inspection") {
                                                        ctx.notify("error", e.to_string());
                                                    } else { ctx.refresh(); }
                                                }, "Inspect" }
                                                button { class: "pms-btn pms-btn-green", onclick: move |_| {
                                                    let Some(tok) = ctx.token_opt() else { return };
                                                    if let Err(e) = ctx.svc().update_housekeeping_status(&tok, &t3, "ready") {
                                                        ctx.notify("error", e.to_string());
                                                    } else { ctx.refresh(); ctx.notify("success", "Room marked clean & available."); }
                                                }, "Mark Ready" }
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
}

/// Maintenance requests screen with option to flag room as Out of Service.
#[component]
pub fn MaintenanceView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let reqs = ctx.maint_reqs.read().clone();
    let rooms = ctx.rooms.read().clone();
    let props = ctx.properties.read().clone();
    let mut show_add = use_signal(|| false);
    let mut room_id = use_signal(|| rooms.first().map(|r| r.id.clone()).unwrap_or_default());
    let mut title = use_signal(String::new);
    let mut priority = use_signal(|| "medium".to_owned());
    let mut mark_oos = use_signal(|| false);

    let submit = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let rid = room_id.read().clone();
        let prop_id = ctx
            .rooms
            .read()
            .iter()
            .find(|r| r.id == rid)
            .map(|r| r.property_id.clone())
            .or_else(|| props.first().map(|p| p.id.clone()));
        let Some(pid) = prop_id else {
            ctx.notify("error", "Create a property first.");
            return;
        };
        let t_v = title.read().clone();
        let pr_v = priority.read().clone();
        let oos = *mark_oos.read();
        let r_opt = if rid.is_empty() {
            None
        } else {
            Some(rid.as_str())
        };
        match ctx
            .svc()
            .create_maintenance_request(&tok, &pid, r_opt, &t_v, &pr_v, oos)
        {
            Ok(_) => {
                title.set(String::new());
                show_add.set(false);
                ctx.refresh();
                ctx.notify("success", "Maintenance request logged.");
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "wrench", size: 28, color: "#dc2626" }
                div {
                    h1 { class: "pms-page-title", "Maintenance" }
                    p { class: "pms-page-sub", "Track repairs and mark rooms under Maintenance or Out of Service." }
                }
            }
            button { class: "pms-btn pms-btn-primary", onclick: move |_| show_add.set(true), "+ Report Issue" }
        }
        div { class: "pms-table-wrap",
            if reqs.is_empty() {
                div { class: "pms-empty", "No maintenance tickets logged." }
            } else {
                table { class: "pms-table",
                    thead { tr { th { "Room" } th { "Issue" } th { "Priority" } th { "Status" } } }
                    tbody {
                        for m in reqs {
                            {
                                let rno = m.room_number.clone().unwrap_or_else(|| "Common Area".to_owned());
                                let (pcls, plbl) = priority_pill(&m.priority);
                                let (scls, slbl) = maintenance_status_pill(&m.status);
                                rsx! {
                                    tr { key: "{m.id}",
                                        td { strong { "{rno}" } }
                                        td { "{m.title}" }
                                        td { span { class: "pms-badge {pcls}", "{plbl}" } }
                                        td { span { class: "pms-badge {scls}", "{slbl}" } }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if *show_add.read() {
            div { class: "pms-dialog-backdrop",
                form { class: "pms-dialog", onsubmit: submit,
                    div { class: "pms-card-head",
                        h3 { class: "pms-card-title", "Report Maintenance Issue" }
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_add.set(false), "Close" }
                    }
                    div { class: "pms-field",
                        label { "Room" }
                        select { class: "pms-select", value: "{room_id}", onchange: move |e| room_id.set(e.value()),
                            option { value: "", "Common Area" }
                            for r in rooms { option { value: "{r.id}", "{r.room_number} — {r.room_type_name}" } }
                        }
                    }
                    div { class: "pms-field",
                        label { "Issue Title" }
                        input { class: "pms-input", value: "{title}", oninput: move |e| title.set(e.value()), required: true }
                    }
                    div { class: "pms-field",
                        label { "Priority" }
                        select { class: "pms-select", value: "{priority}", onchange: move |e| priority.set(e.value()),
                            option { value: "low", "Low" }
                            option { value: "medium", "Medium" }
                            option { value: "high", "High" }
                            option { value: "urgent", "Urgent" }
                        }
                    }
                    label { style: "display:flex; gap:6px; align-items:center; font-size:12px;",
                        input { r#type: "checkbox", checked: *mark_oos.read(), onchange: move |e| mark_oos.set(e.checked()) }
                        "Mark room Out of Service (excluded from occupancy rate)"
                    }
                    div { class: "pms-row", style: "justify-content:flex-end;",
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_add.set(false), "Cancel" }
                        button { class: "pms-btn pms-btn-primary", r#type: "submit", "Submit Ticket" }
                    }
                }
            }
        }
    }
}

/// Inventory overview screen.
#[component]
pub fn InventoryView() -> Element {
    let ctx = use_context::<AppCtx>();
    let items = ctx.inventory.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "box", size: 28, color: "#0369a1" }
                div {
                    h1 { class: "pms-page-title", "Inventory" }
                    p { class: "pms-page-sub", "Amenities, linens and consumables stock levels." }
                }
            }
        }
        div { class: "pms-table-wrap",
            if items.is_empty() {
                div { class: "pms-empty", "No inventory items recorded yet." }
            } else {
                table { class: "pms-table",
                    thead { tr { th { "Name" } th { "Category" } th { "Qty" } th { "Min Alert" } th { "Unit Cost" } th { "State" } } }
                    tbody {
                        for it in items {
                            {
                                let low = it.current_qty <= it.min_stock_alert;
                                let cost = format_minor(it.unit_cost_minor, &it.currency_code, 2);
                                let cls = if low { "c-red" } else { "c-green" };
                                let lbl = if low { "Low Stock" } else { "OK" };
                                rsx! {
                                    tr { key: "{it.id}",
                                        td { strong { "{it.name}" } }
                                        td { "{it.category}" }
                                        td { "{it.current_qty} {it.unit}" }
                                        td { "{it.min_stock_alert}" }
                                        td { "{cost}" }
                                        td { span { class: "pms-badge {cls}", "{lbl}" } }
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

/// Expenses & End-of-Day Cash Closing screen.
#[component]
pub fn ExpensesView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let props = ctx.properties.read().clone();
    let expenses = ctx.expenses.read().clone();
    let default_prop = ctx
        .active_property_id
        .read()
        .clone()
        .or_else(|| props.first().map(|p| p.id.clone()))
        .unwrap_or_default();
    let today = Local::now().format("%Y-%m-%d").to_string();

    let mut prop_id = use_signal(move || default_prop);
    let mut category = use_signal(|| "Utilities".to_owned());
    let mut desc = use_signal(String::new);
    let mut method = use_signal(|| "cash".to_owned());
    let mut amount = use_signal(String::new);
    let mut exp_date = use_signal(|| today.clone());
    let mut eod_date = use_signal(|| today);
    let mut actual_cash = use_signal(|| "0.00".to_owned());

    let submit_exp = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let Some(minor) = parse_decimal_minor(&amount.read(), 2) else {
            ctx.notify("error", "Enter a valid amount (e.g. 50.00).");
            return;
        };
        let pid = prop_id.read().clone();
        let cat = category.read().clone();
        let d = desc.read().clone();
        let m = method.read().clone();
        let dt = exp_date.read().clone();
        match ctx
            .svc()
            .record_expense(&tok, &pid, &cat, &d, &m, minor, &dt)
        {
            Ok(ex) => {
                desc.set(String::new());
                amount.set(String::new());
                ctx.refresh();
                ctx.notify("success", format!("Expense {} recorded.", ex.expense_no));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_eod = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let Some(cash_minor) = parse_decimal_minor(&actual_cash.read(), 2) else {
            ctx.notify("error", "Enter a valid cash amount.");
            return;
        };
        let pid = prop_id.read().clone();
        let dt = eod_date.read().clone();
        match ctx.svc().run_eod_closing(&tok, &pid, &dt, cash_minor) {
            Ok(c) => {
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!("EOD closed for {}. Date locked.", c.business_date),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "coins", size: 28, color: "#b45309" }
                div {
                    h1 { class: "pms-page-title", "Expenses & End-of-Day Closing" }
                    p { class: "pms-page-sub", "Record operational expenses and close business dates to prevent retroactive edits." }
                }
            }
        }

        div { class: "pms-dash-row2", style: "grid-template-columns:1.3fr 1fr;",
            form { class: "pms-card", onsubmit: submit_exp,
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Record Expense" } }
                div { class: "pms-form-grid",
                    div { class: "pms-field", label { "Property" }
                        select { class: "pms-select", value: "{prop_id}", onchange: move |e| prop_id.set(e.value()),
                            for p in props { option { value: "{p.id}", "{p.name}" } }
                        }
                    }
                    div { class: "pms-field", label { "Category" } input { class: "pms-input", value: "{category}", oninput: move |e| category.set(e.value()) } }
                    div { class: "pms-field", label { "Description" } input { class: "pms-input", value: "{desc}", oninput: move |e| desc.set(e.value()), required: true } }
                    div { class: "pms-field", label { "Method" }
                        select { class: "pms-select", value: "{method}", onchange: move |e| method.set(e.value()),
                            option { value: "cash", "Cash" }
                            option { value: "bank_transfer", "Bank Transfer" }
                            option { value: "card", "Card" }
                        }
                    }
                    div { class: "pms-field", label { "Amount" } input { class: "pms-input", value: "{amount}", oninput: move |e| amount.set(e.value()), placeholder: "120.00", required: true } }
                    div { class: "pms-field", label { "Date" } input { class: "pms-input", r#type: "date", value: "{exp_date}", oninput: move |e| exp_date.set(e.value()), required: true } }
                }
                button { class: "pms-btn pms-btn-primary", r#type: "submit", style: "width:fit-content;", "+ Save Expense" }
            }

            form { class: "pms-card", onsubmit: submit_eod,
                div { class: "pms-card-head", h3 { class: "pms-card-title", "End-of-Day Cash Closing" } }
                p { class: "pms-page-sub", "Closing locks this date against voiding or backdating financial records." }
                div { class: "pms-field", label { "Business Date" } input { class: "pms-input", r#type: "date", value: "{eod_date}", oninput: move |e| eod_date.set(e.value()), required: true } }
                div { class: "pms-field", label { "Actual Cash in Drawer" } input { class: "pms-input", value: "{actual_cash}", oninput: move |e| actual_cash.set(e.value()), required: true } }
                button { class: "pms-btn pms-btn-danger", r#type: "submit", "Close Business Date" }
            }
        }

        div { class: "pms-table-wrap",
            if expenses.is_empty() {
                div { class: "pms-empty", "No expenses recorded yet." }
            } else {
                table { class: "pms-table",
                    thead { tr { th { "No." } th { "Date" } th { "Category" } th { "Description" } th { "Method" } th { "Amount" } } }
                    tbody {
                        for e in expenses {
                            {
                                let amt = format_minor(e.amount_minor, &e.currency_code, 2);
                                let meth_s = payment_method_label(&e.payment_method);
                                rsx! {
                                    tr { key: "{e.id}",
                                        td { class: "mono", "{e.expense_no}" }
                                        td { "{e.expense_date}" }
                                        td { "{e.category_name}" }
                                        td { "{e.description}" }
                                        td { "{meth_s}" }
                                        td { strong { "{amt}" } }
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

/// Encrypted Backup & Restore screen (Option B: password prompted every time, never stored).
#[component]
pub fn BackupView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let history = ctx.backup_history.read().clone();
    let default_dir = staycore_config::AppPaths::default_manual_backup_dir()
        .to_string_lossy()
        .into_owned();
    let mut backup_pw = use_signal(String::new);
    let mut dest_dir = use_signal(move || default_dir);
    let mut verify_path = use_signal(String::new);
    let mut verify_pw = use_signal(String::new);

    let run_backup = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let pw = backup_pw.read().clone();
        let dest = dest_dir.read().clone();
        let d_opt = if dest.trim().is_empty() {
            None
        } else {
            Some(dest.as_str())
        };
        match ctx.svc().run_encrypted_backup(&tok, "manual", d_opt, &pw) {
            Ok(res) => {
                backup_pw.set(String::new());
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Verified backup saved to {} ({} bytes)",
                        res.file_path, res.size_bytes
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let run_verify = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let vp = verify_path.read().clone();
        let pw = verify_pw.read().clone();
        match ctx.svc().verify_backup_file(&tok, &vp, &pw) {
            Ok(m) => {
                verify_pw.set(String::new());
                ctx.notify(
                    "success",
                    format!(
                        "Backup valid! Created: {} · Schema v{}",
                        m.created_at_utc, m.schema_version
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "backup", size: 28, color: "#1e40af" }
                div {
                    h1 { class: "pms-page-title", "Backup & Restore" }
                    p { class: "pms-page-sub", "Encrypted backup files (.scbak). Your backup password is required every time and never stored." }
                }
            }
        }
        div { class: "pms-dash-row2", style: "grid-template-columns:1fr 1fr;",
            form { class: "pms-card", onsubmit: run_backup,
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", "Create Encrypted Backup" }
                    button {
                        class: "pms-btn",
                        r#type: "button",
                        style: "height:26px; font-size:11px;",
                        onclick: move |_| {
                            let cur = dest_dir.read().clone();
                            crate::ui::open_folder_in_explorer(&cur);
                        },
                        "Open Folder"
                    }
                }
                div { class: "pms-field",
                    label { "Destination Folder" }
                    div { style: "display:flex; gap:6px; align-items:center;",
                        input {
                            class: "pms-input",
                            style: "flex:1; min-width:0;",
                            value: "{dest_dir}",
                            oninput: move |e| dest_dir.set(e.value()),
                            placeholder: "Documents\\StayCore\\Backup",
                        }
                        button {
                            class: "pms-btn",
                            r#type: "button",
                            onclick: move |_| {
                                let cur = dest_dir.read().clone();
                                let init = if cur.trim().is_empty() { None } else { Some(cur.as_str()) };
                                if let Some(chosen) = crate::ui::pick_folder_path(init, "Select StayCore Backup Destination Folder") {
                                    dest_dir.set(chosen);
                                }
                            },
                            "Browse..."
                        }
                    }
                }
                div { class: "pms-field",
                    label { "Backup Password (min 8 chars, never stored)" }
                    input { class: "pms-input", r#type: "password", value: "{backup_pw}", oninput: move |e| backup_pw.set(e.value()), required: true }
                }
                button { class: "pms-btn pms-btn-primary", r#type: "submit", "Create & Verify Backup" }
            }
            form { class: "pms-card", onsubmit: run_verify,
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Verify Existing Backup Archive" } }
                div { class: "pms-field",
                    label { "Backup File (.scbak)" }
                    div { style: "display:flex; gap:6px; align-items:center;",
                        input {
                            class: "pms-input",
                            style: "flex:1; min-width:0;",
                            value: "{verify_path}",
                            oninput: move |e| verify_path.set(e.value()),
                            placeholder: "Select a .scbak file...",
                            required: true,
                        }
                        button {
                            class: "pms-btn",
                            r#type: "button",
                            onclick: move |_| {
                                let cur_dir = dest_dir.read().clone();
                                let init = if cur_dir.trim().is_empty() { None } else { Some(cur_dir.as_str()) };
                                if let Some(chosen) = crate::ui::pick_backup_file_path(init) {
                                    verify_path.set(chosen);
                                }
                            },
                            "Browse..."
                        }
                    }
                }
                div { class: "pms-field",
                    label { "Backup Password" }
                    input { class: "pms-input", r#type: "password", value: "{verify_pw}", oninput: move |e| verify_pw.set(e.value()), required: true }
                }
                button { class: "pms-btn", r#type: "submit", "Verify Archive" }
            }
        }
        div { class: "pms-table-wrap",
            if history.is_empty() {
                div { class: "pms-empty", "No verified backups created yet." }
            } else {
                table { class: "pms-table",
                    thead { tr { th { "File" } th { "Type" } th { "Size (bytes)" } th { "Status" } th { "Created" } } }
                    tbody {
                        for b in history {
                            {
                                let btype_s = backup_type_label(&b.backup_type);
                                let (bs_cls, bs_lbl) = backup_status_pill(&b.status);
                                let created_s = b.created_at.get(0..16).map_or_else(|| b.created_at.clone(), |s| s.replace('T', " "));
                                rsx! {
                                    tr { key: "{b.id}",
                                        td { class: "mono", "{b.file_name}" }
                                        td { "{btype_s}" }
                                        td { "{b.size_bytes}" }
                                        td { span { class: "pms-badge {bs_cls}", "{bs_lbl}" } }
                                        td { "{created_s}" }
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

/// Activity & System Logs screen (plain, non-technical view by default).
#[component]
pub fn LogsView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut category = use_signal(|| "all".to_owned());
    let mut severity = use_signal(String::new);
    let mut search = use_signal(String::new);
    let mut show_technical = use_signal(|| false);
    let mut entries = use_signal(Vec::<LogEntry>::new);

    let mut load_logs = move || {
        let Some(tok) = ctx.token_opt() else { return };
        let c = category.read().clone();
        let sv = severity.read().clone();
        let q = search.read().clone();
        let sv_o = if sv.is_empty() {
            None
        } else {
            Some(sv.as_str())
        };
        let q_o = if q.trim().is_empty() {
            None
        } else {
            Some(q.as_str())
        };
        match ctx.svc().query_logs(&tok, Some(&c), sv_o, q_o, 250) {
            Ok(v) => entries.set(v),
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    use_effect(move || {
        load_logs();
    });

    let list = entries.read().clone();
    let tech_mode = *show_technical.read();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "log", size: 28, color: "#475569" }
                div {
                    h1 { class: "pms-page-title", "Activity & Logs" }
                    p { class: "pms-page-sub", "Easy-to-read record of sign-ins, bookings, billing, backups, and system activity." }
                }
            }
            div { class: "pms-head-controls",
                button {
                    class: "pms-btn",
                    onclick: move |_| {
                        let cur = *show_technical.read();
                        show_technical.set(!cur);
                    },
                    if tech_mode { "Simple View" } else { "Technical View" }
                }
                button { class: "pms-btn pms-btn-primary", onclick: move |_| load_logs(), "Refresh" }
            }
        }
        div { class: "pms-filterbar",
            span { class: "pms-filter-lbl", "Category :" }
            select {
                class: "pms-select",
                value: "{category}",
                onchange: move |e| {
                    category.set(e.value());
                    load_logs();
                },
                option { value: "all", "All" }
                option { value: "application", "General" }
                option { value: "authentication", "Sign In" }
                option { value: "reservation", "Booking" }
                option { value: "guest", "Guest" }
                option { value: "payment", "Billing" }
                option { value: "backup", "Backup" }
                option { value: "security", "Security" }
                option { value: "error", "Error" }
            }
            span { class: "pms-filter-lbl", "Level :" }
            select {
                class: "pms-select",
                value: "{severity}",
                onchange: move |e| {
                    severity.set(e.value());
                    load_logs();
                },
                option { value: "", "All" }
                option { value: "INFO", "Info" }
                option { value: "WARNING", "Warning" }
                option { value: "ERROR", "Error" }
            }
            input {
                class: "pms-input",
                style: "min-width:220px;",
                placeholder: "Search activity...",
                value: "{search}",
                oninput: move |e| {
                    search.set(e.value());
                    load_logs();
                }
            }
        }
        if tech_mode {
            div { class: "pms-log-box",
                if list.is_empty() {
                    div { class: "pms-empty", "No matching activity records found." }
                } else {
                    for (i, en) in list.iter().enumerate() {
                        div { key: "{i}", "[{en.file_name}] {en.line}" }
                    }
                }
            }
        } else {
            div { class: "pms-card", style: "padding:0; overflow:hidden;",
                div { class: "pms-table-wrap", style: "border:none; max-height:460px; overflow:auto;",
                    if list.is_empty() {
                        div { class: "pms-empty", "No matching activity records found." }
                    } else {
                        table { class: "pms-table",
                            thead {
                                tr {
                                    th { style: "width:140px;", "Date & Time" }
                                    th { style: "width:105px;", "Category" }
                                    th { style: "width:90px;", "Level" }
                                    th { "Description" }
                                }
                            }
                            tbody {
                                for (i, en) in list.iter().enumerate() {
                                    {
                                        let row = format_friendly_log(&en.file_name, &en.line);
                                        rsx! {
                                            tr { key: "{i}",
                                                td { class: "mono", style: "white-space:nowrap; color:#475569;", "{row.time}" }
                                                td { strong { "{row.category_label}" } }
                                                td { span { class: "pms-badge {row.level_cls}", "{row.level_label}" } }
                                                td { "{row.message}" }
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
}

/// User & RBAC Role Management screen.
#[component]
pub fn UsersView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut users = use_signal(Vec::new);
    let mut roles = use_signal(Vec::new);
    let mut uname = use_signal(String::new);
    let mut dname = use_signal(String::new);
    let mut pw = use_signal(String::new);
    let mut role_code = use_signal(|| "front_desk".to_owned());

    use_effect(move || {
        let Some(tok) = ctx.token_opt() else { return };
        if let Ok(u) = ctx.svc().list_users(&tok) {
            users.set(u);
        }
        if let Ok(r) = ctx.svc().list_roles(&tok) {
            roles.set(r);
        }
    });

    let submit = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let u = uname.read().clone();
        let d = dname.read().clone();
        let p = pw.read().clone();
        let rc = role_code.read().clone();
        match ctx.svc().create_user(&tok, &u, &d, &p, &rc, true, &[]) {
            Ok(_) => {
                uname.set(String::new());
                dname.set(String::new());
                pw.set(String::new());
                if let Ok(list) = ctx.svc().list_users(&tok) {
                    users.set(list);
                }
                ctx.notify("success", "Staff user created.");
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let u_list = users.read().clone();
    let r_list = roles.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "guests", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "User Management" }
                    p { class: "pms-page-sub", "Local staff accounts enforced with backend RBAC permissions (min 8-char passwords)." }
                }
            }
        }
        div { class: "pms-dash-row2", style: "grid-template-columns:1fr 1.4fr;",
            form { class: "pms-card", onsubmit: submit,
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Create Staff Account" } }
                div { class: "pms-field", label { "Username (min 4 chars)" } input { class: "pms-input", value: "{uname}", oninput: move |e| uname.set(e.value()), required: true } }
                div { class: "pms-field", label { "Display Name" } input { class: "pms-input", value: "{dname}", oninput: move |e| dname.set(e.value()), required: true } }
                div { class: "pms-field", label { "Password (min 8 chars)" } input { class: "pms-input", r#type: "password", value: "{pw}", oninput: move |e| pw.set(e.value()), required: true } }
                div { class: "pms-field", label { "Role" }
                    select { class: "pms-select", value: "{role_code}", onchange: move |e| role_code.set(e.value()),
                        for r in r_list { option { value: "{r.code}", "{r.name}" } }
                    }
                }
                button { class: "pms-btn pms-btn-primary", r#type: "submit", "+ Create User" }
            }
            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Active Users ({u_list.len()})" } }
                div { class: "pms-table-wrap",
                    if u_list.is_empty() {
                        div { class: "pms-empty", "Administrator permission required to view users." }
                    } else {
                        table { class: "pms-table",
                            thead { tr { th { "Username" } th { "Display Name" } th { "Roles" } th { "Status" } } }
                            tbody {
                                for u in u_list {
                                    {
                                        let roles_s = u
                                            .roles
                                            .iter()
                                            .map(|rc| role_label(rc))
                                            .collect::<Vec<_>>()
                                            .join(", ");
                                        let st = if u.is_active { "Active" } else { "Inactive" };
                                        rsx! {
                                            tr { key: "{u.id}",
                                                td { class: "mono", "{u.username}" }
                                                td { strong { "{u.display_name}" } }
                                                td { "{roles_s}" }
                                                td { span { class: "pms-badge c-green", "{st}" } }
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
}

/// System Settings & Multi-Property full profile management (Logo, Phone, Fax, Email, SSM/SST,
/// Check-out time, Invoice Prefixes & Terms).
#[component]
pub fn SettingsView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut show_prop_modal = use_signal(|| false);
    let mut editing_prop_id = use_signal(|| None::<String>);

    // Property form signals
    let mut p_code = use_signal(String::new);
    let mut p_name = use_signal(String::new);
    let mut p_type = use_signal(|| "hotel".to_owned());
    let mut p_cur = use_signal(|| "MYR".to_owned());
    let mut p_tz = use_signal(|| "Asia/Kuala_Lumpur".to_owned());
    let mut p_addr = use_signal(String::new);
    let mut p_city = use_signal(String::new);
    let mut p_state = use_signal(String::new);
    let mut p_postal = use_signal(String::new);
    let mut p_country = use_signal(|| "Malaysia".to_owned());
    let mut p_phone = use_signal(String::new);
    let mut p_fax = use_signal(String::new);
    let mut p_email = use_signal(String::new);
    let mut p_website = use_signal(String::new);
    let mut p_reg_no = use_signal(String::new);
    let mut p_tax_no = use_signal(String::new);
    let mut p_logo = use_signal(|| None::<String>);
    let mut p_ci_time = use_signal(|| "15:00".to_owned());
    let mut p_co_time = use_signal(|| "12:00".to_owned());
    let mut p_inv_pref = use_signal(|| "INV".to_owned());
    let mut p_rcp_pref = use_signal(|| "RCP".to_owned());
    let mut p_res_pref = use_signal(|| "RES".to_owned());
    let mut p_terms = use_signal(String::new);

    let props = ctx.properties.read().clone();
    let curs = ctx.currencies.read().clone();

    let mut open_new_prop = move || {
        editing_prop_id.set(None);
        p_code.set(String::new());
        p_name.set(String::new());
        p_type.set("hotel".to_owned());
        p_cur.set("MYR".to_owned());
        p_tz.set("Asia/Kuala_Lumpur".to_owned());
        p_addr.set(String::new());
        p_city.set(String::new());
        p_state.set(String::new());
        p_postal.set(String::new());
        p_country.set("Malaysia".to_owned());
        p_phone.set(String::new());
        p_fax.set(String::new());
        p_email.set(String::new());
        p_website.set(String::new());
        p_reg_no.set(String::new());
        p_tax_no.set(String::new());
        p_logo.set(None);
        p_ci_time.set("15:00".to_owned());
        p_co_time.set("12:00".to_owned());
        p_inv_pref.set("INV".to_owned());
        p_rcp_pref.set("RCP".to_owned());
        p_res_pref.set("RES".to_owned());
        p_terms.set(String::new());
        show_prop_modal.set(true);
    };

    let mut open_edit_prop = move |pr: PropertyDto| {
        editing_prop_id.set(Some(pr.id));
        p_code.set(pr.code);
        p_name.set(pr.name);
        p_type.set(pr.property_type);
        p_cur.set(pr.currency_code);
        p_tz.set(pr.timezone);
        p_addr.set(pr.address.unwrap_or_default());
        p_city.set(pr.city.unwrap_or_default());
        p_state.set(pr.state.unwrap_or_default());
        p_postal.set(pr.postal_code.unwrap_or_default());
        p_country.set(pr.country_code.unwrap_or_else(|| "Malaysia".to_owned()));
        p_phone.set(pr.phone.unwrap_or_default());
        p_fax.set(pr.fax.unwrap_or_default());
        p_email.set(pr.email_optional.unwrap_or_default());
        p_website.set(pr.website.unwrap_or_default());
        p_reg_no.set(pr.business_reg_no.unwrap_or_default());
        p_tax_no.set(pr.tax_reg_no.unwrap_or_default());
        p_logo.set(pr.logo_path);
        p_ci_time.set(pr.default_check_in_time);
        p_co_time.set(pr.default_check_out_time);
        p_inv_pref.set(pr.invoice_prefix);
        p_rcp_pref.set(pr.receipt_prefix);
        p_res_pref.set(pr.reservation_prefix);
        p_terms.set(pr.invoice_terms.unwrap_or_default());
        show_prop_modal.set(true);
    };

    let save_prop = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let input = PropertyInput {
            code: p_code.read().clone(),
            name: p_name.read().clone(),
            property_type: p_type.read().clone(),
            address: Some(p_addr.read().clone()),
            city: Some(p_city.read().clone()),
            state: Some(p_state.read().clone()),
            postal_code: Some(p_postal.read().clone()),
            country_code: Some(p_country.read().clone()),
            phone: Some(p_phone.read().clone()),
            fax: Some(p_fax.read().clone()),
            email_optional: Some(p_email.read().clone()),
            website: Some(p_website.read().clone()),
            business_reg_no: Some(p_reg_no.read().clone()),
            tax_reg_no: Some(p_tax_no.read().clone()),
            logo_path: p_logo.read().clone(),
            currency_code: p_cur.read().clone(),
            timezone: p_tz.read().clone(),
            default_check_in_time: p_ci_time.read().clone(),
            default_check_out_time: p_co_time.read().clone(),
            invoice_prefix: p_inv_pref.read().clone(),
            receipt_prefix: p_rcp_pref.read().clone(),
            reservation_prefix: p_res_pref.read().clone(),
            invoice_terms: Some(p_terms.read().clone()),
        };
        let edit_id = editing_prop_id.read().clone();
        let res = match edit_id {
            Some(pid) => ctx.svc().update_property(&tok, &pid, &input),
            None => ctx.svc().create_property_full(&tok, &input),
        };
        match res {
            Ok(pr) => {
                show_prop_modal.set(false);
                editing_prop_id.set(None);
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!(
                        "Property '{}' saved. Invoices & receipts will use these details.",
                        pr.name
                    ),
                );
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let is_editing = editing_prop_id.read().is_some();
    let logo_preview_url = ctx
        .svc()
        .load_property_logo_data_url(p_logo.read().as_deref());
    let modal_title = if is_editing {
        "Edit Property Profile & Letterhead"
    } else {
        "Add Property Profile & Letterhead"
    };
    let cur_val = p_cur.read().clone();
    let p_type_val = p_type.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "settings", size: 28, color: "#334155" }
                div {
                    h1 { class: "pms-page-title", "System Settings" }
                    p { class: "pms-page-sub", "Manage hotel/property profiles, logo, contact information, tax registration, and invoice terms." }
                }
            }
            button { class: "pms-btn pms-btn-primary", onclick: move |_| open_new_prop(), "+ Add Property" }
        }

        div { class: "pms-card",
            div { class: "pms-card-head", h3 { class: "pms-card-title", "Registered Properties ({props.len()})" } }
            div { class: "pms-table-wrap",
                if props.is_empty() {
                    div { class: "pms-empty", "No properties yet. Click '+ Add Property' to start." }
                } else {
                    table { class: "pms-table",
                        thead {
                            tr {
                                th { "Logo" }
                                th { "Code" }
                                th { "Property Name & Registration" }
                                th { "Type" }
                                th { "Phone / Fax / Email" }
                                th { "Currency" }
                                th { "Action" }
                            }
                        }
                        tbody {
                            for pr in props {
                                {
                                    let thumb = ctx.svc().load_property_logo_data_url(pr.logo_path.as_deref());
                                    let pr_edit = pr.clone();
                                    let reg_s = pr.business_reg_no.clone().unwrap_or_default();
                                    let tax_s = pr.tax_reg_no.clone().unwrap_or_default();
                                    let ph_s = pr.phone.clone().unwrap_or_else(|| "-".to_owned());
                                    let fx_s = pr.fax.clone().unwrap_or_default();
                                    let em_s = pr.email_optional.clone().unwrap_or_default();
                                    let pt_s = property_type_label(&pr.property_type);
                                    rsx! {
                                        tr { key: "{pr.id}",
                                            td {
                                                if let Some(url) = thumb {
                                                    img { src: "{url}", alt: "Logo", style: "width:34px; height:34px; object-fit:contain; border-radius:4px; border:1px solid #cbd5e1; background:#fff; padding:2px;" }
                                                } else {
                                                    div { style: "width:34px; height:34px; border-radius:4px; border:1px dashed #cbd5e1; display:grid; place-items:center; color:#94a3b8;",
                                                        PmsIcon { name: "hotel", size: 16, color: "#94a3b8" }
                                                    }
                                                }
                                            }
                                            td { class: "mono", "{pr.code}" }
                                            td {
                                                strong { "{pr.name}" }
                                                if !reg_s.is_empty() || !tax_s.is_empty() {
                                                    div { style: "font-size:11px; color:#52657f;",
                                                        if !reg_s.is_empty() { "Reg: {reg_s} " }
                                                        if !tax_s.is_empty() { "SST: {tax_s}" }
                                                    }
                                                }
                                            }
                                            td { "{pt_s}" }
                                            td { style: "font-size:11.5px;",
                                                div { "Tel: {ph_s}" }
                                                if !fx_s.is_empty() { div { "Fax: {fx_s}" } }
                                                if !em_s.is_empty() { div { "{em_s}" } }
                                            }
                                            td { strong { "{pr.currency_code}" } }
                                            td {
                                                button {
                                                    class: "pms-btn pms-btn-primary",
                                                    style: "height:26px; padding:0 10px; font-size:11.5px;",
                                                    onclick: move |_| open_edit_prop(pr_edit.clone()),
                                                    "Edit"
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

        if *show_prop_modal.read() {
            div { class: "pms-dialog-backdrop",
                form { class: "pms-dialog", style: "max-width:720px; width:95vw;", onsubmit: save_prop,
                    div { class: "pms-card-head",
                        h3 { class: "pms-card-title",
                            PmsIcon { name: "hotel", size: 16, color: "#1a56db" }
                            "{modal_title}"
                        }
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_prop_modal.set(false), "Close" }
                    }

                    // Hotel Logo Upload & Preview
                    div { class: "pms-card", style: "background:#f8fafd; padding:10px 12px;",
                        div { class: "pms-row", style: "gap:14px; align-items:center;",
                            if let Some(url) = logo_preview_url {
                                img { src: "{url}", alt: "Hotel Logo", style: "width:68px; height:68px; object-fit:contain; border-radius:6px; border:1px solid #cbd5e1; background:#fff; padding:4px;" }
                            } else {
                                div { style: "width:68px; height:68px; border-radius:6px; border:1.5px dashed #94a3b8; display:grid; place-items:center; background:#fff;",
                                    PmsIcon { name: "hotel", size: 28, color: "#94a3b8" }
                                }
                            }
                            div { style: "display:flex; flex-direction:column; gap:5px; flex:1;",
                                strong { style: "font-size:12.5px;", "Hotel / Property Logo (appears on Invoices & Receipts)" }
                                span { style: "font-size:11px; color:#64748b;", "PNG, JPG, WEBP, or SVG · Max 2 MB · Stored offline in Attachments\\PropertyLogos\\" }
                                div { class: "pms-row", style: "gap:6px;",
                                    button {
                                        class: "pms-btn pms-btn-primary",
                                        r#type: "button",
                                        onclick: move |_| {
                                            let Some(tok) = ctx.token_opt() else { return };
                                            if let Some(src) = crate::ui::pick_logo_image_path() {
                                                match ctx.svc().save_property_logo(&tok, &src) {
                                                    Ok(fname) => {
                                                        p_logo.set(Some(fname));
                                                        ctx.notify("success", "Logo loaded. Click 'Save Property' to apply.");
                                                    }
                                                    Err(e) => ctx.notify("error", e.to_string()),
                                                }
                                            }
                                        },
                                        "Browse Logo..."
                                    }
                                    if p_logo.read().is_some() {
                                        button {
                                            class: "pms-btn pms-btn-danger",
                                            r#type: "button",
                                            onclick: move |_| p_logo.set(None),
                                            "Remove Logo"
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Identity & Currency
                    div { style: "font-size:11px; font-weight:800; color:#1a56db; text-transform:uppercase; letter-spacing:0.04em;", "Identity & Currency" }
                    div { class: "pms-form-grid", style: "grid-template-columns:minmax(0, 0.85fr) minmax(0, 1.8fr) minmax(0, 0.95fr) minmax(0, 1.25fr);",
                        div { class: "pms-field", label { "Short Code *" } input { class: "pms-input mono", value: "{p_code}", oninput: move |e| p_code.set(e.value()), placeholder: "KL1", required: true } }
                        div { class: "pms-field", label { "Property / Hotel Name *" } input { class: "pms-input", value: "{p_name}", oninput: move |e| p_name.set(e.value()), placeholder: "StayCore Hotel Kuala Lumpur", required: true } }
                        div { class: "pms-field", label { "Type" }
                            select { class: "pms-select", value: "{p_type_val}", onchange: move |e| p_type.set(e.value()),
                                option { value: "hotel", "Hotel" }
                                option { value: "homestay", "Homestay" }
                                option { value: "guesthouse", "Guesthouse" }
                                option { value: "resort", "Resort" }
                                option { value: "motel", "Motel" }
                                option { value: "hostel", "Hostel" }
                                option { value: "other", "Other" }
                            }
                        }
                        div { class: "pms-field", label { "Currency" }
                            select { class: "pms-select", value: "{cur_val}", onchange: move |e| p_cur.set(e.value()),
                                for c in curs { option { value: "{c.code}", selected: c.code == cur_val, "{c.code} — {c.name}" } }
                            }
                        }
                    }

                    // Full Address
                    div { style: "font-size:11px; font-weight:800; color:#1a56db; text-transform:uppercase; letter-spacing:0.04em;", "Full Address" }
                    div { class: "pms-field", label { "Street Address" } input { class: "pms-input", value: "{p_addr}", oninput: move |e| p_addr.set(e.value()), placeholder: "No. 12, Jalan Sultan Ismail" } }
                    div { class: "pms-form-grid", style: "grid-template-columns:minmax(0, 1.2fr) minmax(0, 1.2fr) minmax(0, 0.8fr) minmax(0, 1fr);",
                        div { class: "pms-field", label { "City" } input { class: "pms-input", value: "{p_city}", oninput: move |e| p_city.set(e.value()), placeholder: "Kuala Lumpur" } }
                        div { class: "pms-field", label { "State / Province" } input { class: "pms-input", value: "{p_state}", oninput: move |e| p_state.set(e.value()), placeholder: "W.P. Kuala Lumpur" } }
                        div { class: "pms-field", label { "Postal Code" } input { class: "pms-input mono", value: "{p_postal}", oninput: move |e| p_postal.set(e.value()), placeholder: "50250" } }
                        div { class: "pms-field", label { "Country" } input { class: "pms-input", value: "{p_country}", oninput: move |e| p_country.set(e.value()), placeholder: "Malaysia" } }
                    }

                    // Contact Info
                    div { style: "font-size:11px; font-weight:800; color:#1a56db; text-transform:uppercase; letter-spacing:0.04em;", "Contact Information" }
                    div { class: "pms-form-grid", style: "grid-template-columns:1fr 1fr;",
                        div { class: "pms-field", label { "Phone Number" } input { class: "pms-input", value: "{p_phone}", oninput: move |e| p_phone.set(e.value()), placeholder: "+60 3-1234 5678" } }
                        div { class: "pms-field", label { "Fax Number" } input { class: "pms-input", value: "{p_fax}", oninput: move |e| p_fax.set(e.value()), placeholder: "+60 3-1234 5679" } }
                        div { class: "pms-field", label { "Email Address (letterhead only)" } input { class: "pms-input", r#type: "email", value: "{p_email}", oninput: move |e| p_email.set(e.value()), placeholder: "info@yourhotel.com" } }
                        div { class: "pms-field", label { "Website" } input { class: "pms-input", value: "{p_website}", oninput: move |e| p_website.set(e.value()), placeholder: "www.yourhotel.com" } }
                    }

                    // Registration, Tax & Operations
                    div { style: "font-size:11px; font-weight:800; color:#1a56db; text-transform:uppercase; letter-spacing:0.04em;", "Registration, Tax & Policies" }
                    div { class: "pms-form-grid", style: "grid-template-columns:repeat(3, minmax(0, 1fr));",
                        div { class: "pms-field", label { "Company / SSM Reg. No." } input { class: "pms-input mono", value: "{p_reg_no}", oninput: move |e| p_reg_no.set(e.value()), placeholder: "202601012345 (123456-A)" } }
                        div { class: "pms-field", label { "Tax / SST Reg. No." } input { class: "pms-input mono", value: "{p_tax_no}", oninput: move |e| p_tax_no.set(e.value()), placeholder: "W10-2601-12345678" } }
                        div { class: "pms-field", label { "Timezone" } input { class: "pms-input mono", value: "{p_tz}", oninput: move |e| p_tz.set(e.value()), placeholder: "Asia/Kuala_Lumpur" } }
                    }
                    div { class: "pms-field",
                        label { "Set Check-out Time" }
                        div { class: "pms-row", style: "gap:8px; align-items:center;",
                            input { class: "pms-input mono", style: "width:150px;", r#type: "time", value: "{p_co_time}", oninput: move |e| p_co_time.set(e.value()) }
                            for (val, lbl) in [("11:00", "11:00 AM"), ("12:00", "12:00 PM"), ("13:00", "1:00 PM"), ("14:00", "2:00 PM"), ("15:00", "3:00 PM")] {
                                button {
                                    class: "pms-chip",
                                    r#type: "button",
                                    onclick: move |_| p_co_time.set(val.to_owned()),
                                    "{lbl}"
                                }
                            }
                        }
                        span { style: "font-size:11px; color:#64748b; margin-top:2px;", "Flexible check-in — guests may check in anytime." }
                    }
                    div { class: "pms-form-grid", style: "grid-template-columns:repeat(3, minmax(0, 1fr));",
                        div { class: "pms-field", label { "Invoice Prefix" } input { class: "pms-input mono", value: "{p_inv_pref}", oninput: move |e| p_inv_pref.set(e.value()), placeholder: "INV" } }
                        div { class: "pms-field", label { "Receipt Prefix" } input { class: "pms-input mono", value: "{p_rcp_pref}", oninput: move |e| p_rcp_pref.set(e.value()), placeholder: "RCP" } }
                        div { class: "pms-field", label { "Reservation Prefix" } input { class: "pms-input mono", value: "{p_res_pref}", oninput: move |e| p_res_pref.set(e.value()), placeholder: "RES" } }
                    }
                    div { class: "pms-field",
                        label { "Invoice / Receipt Footer Terms & Notes" }
                        textarea {
                            class: "pms-input",
                            style: "height:62px; padding:7px 9px; resize:vertical;",
                            placeholder: "e.g. Payment is due upon check-in. Please retain this invoice as official proof of payment.",
                            value: "{p_terms}",
                            oninput: move |e| p_terms.set(e.value()),
                        }
                    }

                    div { class: "pms-row", style: "justify-content:flex-end; padding-top:4px;",
                        button { class: "pms-btn", r#type: "button", onclick: move |_| show_prop_modal.set(false), "Cancel" }
                        button { class: "pms-btn pms-btn-primary pms-btn-lg", r#type: "submit", "Save Property" }
                    }
                }
            }
        }
    }
}
