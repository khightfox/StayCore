//! Enhanced Reservation Calendar — polished 7-column Monthly Grid + List view + sleek right summary panel.

use crate::icons::PmsIcon;
use crate::state::AppCtx;
use crate::ui::{format_minor, res_pill, BookingBadge};
use chrono::{Datelike, Duration, Local, NaiveDate};
use dioxus::prelude::*;
use staycore_app::dto::ReservationDto;

fn days_in_month(year: i32, month: u32) -> u32 {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map_or(30, |d| d.day())
}

fn month_title(year: i32, month: u32) -> String {
    let names = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    format!(
        "{} {year}",
        names
            .get(month.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("Month")
    )
}

fn pretty_selected_date(iso: &str) -> String {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d")
        .map_or_else(|_| iso.to_owned(), |d| d.format("%a, %d %b %Y").to_string())
}

/// Monthly / List Reservation Calendar with occupancy indicators & modern PMS styling.
#[component]
pub fn CalendarView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let now = Local::now().date_naive();
    let today_iso = now.format("%Y-%m-%d").to_string();
    let mut cur_year = use_signal(move || now.year());
    let mut cur_month = use_signal(move || now.month());
    let mut selected_date = use_signal(move || today_iso.clone());
    let mut filter_type = use_signal(String::new);
    let mut filter_room = use_signal(String::new);
    let mut filter_status = use_signal(String::new);
    let mut search = use_signal(String::new);
    let mut view_sel = use_signal(|| "monthly".to_owned());
    let mut detail_res = use_signal(|| None::<ReservationDto>);

    let properties = ctx.properties.read().clone();
    let room_types = ctx.room_types.read().clone();
    let rooms = ctx.rooms.read().clone();
    let reservations = ctx.reservations.read().clone();
    let active_prop = ctx.active_property_id.read().clone().unwrap_or_default();

    let y = *cur_year.read();
    let m = *cur_month.read();
    let sel_iso = selected_date.read().clone();
    let ft = filter_type.read().clone();
    let fr = filter_room.read().clone();
    let fst = filter_status.read().clone();
    let q = search.read().to_ascii_lowercase();
    let cur_view = view_sel.read().clone();
    let now_iso = now.format("%Y-%m-%d").to_string();

    let filtered_res: Vec<_> = reservations
        .iter()
        .filter(|r| {
            let room_type_ok = ft.is_empty()
                || rooms
                    .iter()
                    .any(|rm| rm.id == r.room_id && rm.room_type_id == ft);
            let room_ok = fr.is_empty() || r.room_id == fr;
            let st_ok = fst.is_empty() || r.status == fst;
            let q_ok = q.is_empty()
                || r.guest_name.to_ascii_lowercase().contains(&q)
                || r.reservation_no.to_ascii_lowercase().contains(&q)
                || r.room_number.to_ascii_lowercase().contains(&q);
            room_type_ok && room_ok && st_ok && q_ok
        })
        .cloned()
        .collect();

    // Build 35 or 42 calendar cells starting on Sunday
    let first = NaiveDate::from_ymd_opt(y, m, 1).unwrap_or(now);
    let leading = first.weekday().num_days_from_sunday() as i64;
    let total_days = days_in_month(y, m) as i64;
    let grid_count = if leading + total_days > 35 { 42 } else { 35 };
    let grid_start = first - Duration::days(leading);
    let cells: Vec<(String, u32, bool, bool)> = (0..grid_count)
        .map(|i| {
            let d = grid_start + Duration::days(i);
            let wd = d.weekday().num_days_from_sunday();
            (
                d.format("%Y-%m-%d").to_string(),
                d.day(),
                d.month() == m,
                wd == 0 || wd == 6,
            )
        })
        .collect();

    let day_bookings: Vec<_> = filtered_res
        .iter()
        .filter(|r| r.check_in_date <= sel_iso && r.check_out_date > sel_iso)
        .cloned()
        .collect();
    let sel_checkins = filtered_res
        .iter()
        .filter(|r| r.check_in_date == sel_iso)
        .count();
    let sel_checkouts = filtered_res
        .iter()
        .filter(|r| r.check_out_date == sel_iso)
        .count();
    let sel_inhouse = day_bookings
        .iter()
        .filter(|r| r.segment_status == "checked_in")
        .count();
    let room_total = rooms.len() as i64;
    let sel_occ_pct = if room_total > 0 {
        ((day_bookings.len() as i64) * 100) / room_total
    } else {
        0
    }
    .clamp(0, 100);
    let sel_bar_cls = if sel_occ_pct >= 80 {
        "pms-cal-occ-fill high"
    } else {
        "pms-cal-occ-fill"
    };
    let sel_date_pretty = pretty_selected_date(&sel_iso);

    let mut step_month = move |delta: i32| {
        let mut yy = *cur_year.read();
        let mut mm = *cur_month.read() as i32 + delta;
        if mm < 1 {
            mm = 12;
            yy -= 1;
        } else if mm > 12 {
            mm = 1;
            yy += 1;
        }
        cur_year.set(yy);
        cur_month.set(mm as u32);
    };

    let go_today = move |_| {
        let t = Local::now().date_naive();
        cur_year.set(t.year());
        cur_month.set(t.month());
        selected_date.set(t.format("%Y-%m-%d").to_string());
    };

    let clear_filters = move |_| {
        filter_type.set(String::new());
        filter_room.set(String::new());
        filter_status.set(String::new());
        search.set(String::new());
    };
    let has_filters = !ft.is_empty() || !fr.is_empty() || !fst.is_empty() || !q.is_empty();
    let show_sidebar = *ctx.cal_show_sidebar.read();
    let show_summary = *ctx.cal_show_summary.read();
    let show_bookings = *ctx.cal_show_bookings.read();
    let show_legend = *ctx.cal_show_legend.read();
    let split_style = if show_sidebar {
        "grid-template-columns: minmax(0, 1fr) 296px;"
    } else {
        "grid-template-columns: minmax(0, 1fr);"
    };

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "calendar", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "Reservation Calendar" }
                    p { class: "pms-page-sub", "Monthly booking overview, check-in/out tracking, and daily room occupancy." }
                }
            }
            div { class: "pms-head-controls",
                div { class: "pms-prop-pill",
                    span { "Property :" }
                    select {
                        class: "pms-select",
                        style: "min-width:185px;",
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
                div { class: "pms-cal-seg",
                    button {
                        class: if cur_view == "monthly" { "active" } else { "" },
                        onclick: move |_| view_sel.set("monthly".to_owned()),
                        "Monthly"
                    }
                    button {
                        class: if cur_view == "list" { "active" } else { "" },
                        onclick: move |_| view_sel.set("list".to_owned()),
                        "List"
                    }
                }
                div { class: "pms-row", style: "gap:5px;",
                    button { class: "pms-btn", style: "height:29px; padding:0 9px;", onclick: move |_| step_month(-1), "‹" }
                    span { style: "min-width:128px; text-align:center; font-weight:800; font-size:14px; color:#0f2544;", "{month_title(y, m)}" }
                    button { class: "pms-btn", style: "height:29px; padding:0 9px;", onclick: move |_| step_month(1), "›" }
                    button { class: "pms-btn", style: "height:29px; padding:0 10px; font-size:11.5px;", onclick: go_today, "Today" }
                }
            }
        }

        div { class: "pms-filterbar",
            span { class: "pms-filter-lbl", "Room Type :" }
            select { class: "pms-select", value: "{ft}", onchange: move |e| filter_type.set(e.value()),
                option { value: "", "All Room Types" }
                for rt in room_types { option { value: "{rt.id}", "{rt.name}" } }
            }
            span { class: "pms-filter-lbl", "Room :" }
            select { class: "pms-select", value: "{fr}", onchange: move |e| filter_room.set(e.value()),
                option { value: "", "All Rooms" }
                for rm in rooms.clone() { option { value: "{rm.id}", "Room {rm.room_number}" } }
            }
            span { class: "pms-filter-lbl", "Status :" }
            select { class: "pms-select", value: "{fst}", onchange: move |e| filter_status.set(e.value()),
                option { value: "", "All Status" }
                option { value: "confirmed", "Confirmed" }
                option { value: "checked_in", "Checked-in" }
                option { value: "completed", "Checked-out" }
                option { value: "pending", "Pending" }
                option { value: "cancelled", "Cancelled" }
                option { value: "no_show", "No-show" }
            }
            input {
                class: "pms-input",
                style: "flex:1; min-width:180px;",
                placeholder: "Search guest name, room, or booking no...",
                value: "{search}",
                oninput: move |e| search.set(e.value()),
            }
            if has_filters {
                button { class: "pms-btn", style: "height:28px; padding:0 10px; font-size:11px;", onclick: clear_filters, "Clear" }
            }
            if !show_sidebar {
                button {
                    class: "pms-btn pms-btn-primary",
                    style: "height:28px; padding:0 10px; font-size:11px;",
                    onclick: move |_| ctx.cal_show_sidebar.set(true),
                    "Show Side Panel"
                }
            }
        }

        div { class: "pms-split-right", style: "{split_style}",
            if cur_view == "monthly" {
                div { class: "pms-cal-wrap",
                    div { class: "pms-cal-grid",
                        for (idx, h) in ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"].iter().enumerate() {
                            div { class: if idx == 0 || idx == 6 { "pms-cal-head pms-cal-wknd" } else { "pms-cal-head" }, "{h}" }
                        }
                        for (iso, day_num, in_month, is_wknd) in cells {
                            {
                                let day_res: Vec<_> = filtered_res
                                    .iter()
                                    .filter(|r| r.check_in_date <= iso && r.check_out_date > iso)
                                    .cloned()
                                    .collect();
                                let count = day_res.len();
                                let is_sel = iso == sel_iso;
                                let is_today = iso == now_iso;
                                let iso_click = iso.clone();

                                let mut cell_cls = String::from("pms-cal-cell");
                                if !in_month {
                                    cell_cls.push_str(" muted");
                                } else if is_wknd {
                                    cell_cls.push_str(" wknd");
                                }
                                if is_today {
                                    cell_cls.push_str(" today");
                                }
                                if is_sel {
                                    cell_cls.push_str(" selected");
                                }

                                let mut num_cls = String::from("pms-cal-num");
                                if is_today {
                                    num_cls.push_str(" today-num");
                                } else if is_wknd && in_month {
                                    num_cls.push_str(" wknd");
                                }

                                let occ_pct = if room_total > 0 {
                                    ((count as i64) * 100) / room_total
                                } else {
                                    0
                                }
                                .clamp(0, 100);
                                let cnt_cls = if occ_pct >= 90 {
                                    "pms-cal-cnt full"
                                } else if occ_pct >= 60 {
                                    "pms-cal-cnt busy"
                                } else {
                                    "pms-cal-cnt"
                                };
                                let fill_cls = if occ_pct >= 80 {
                                    "pms-cal-occ-fill high"
                                } else {
                                    "pms-cal-occ-fill"
                                };
                                let fill_style = format!("width:{occ_pct}%;");
                                let more_lbl = format!("+{} more", count.saturating_sub(3));

                                rsx! {
                                    button {
                                        class: "{cell_cls}",
                                        onclick: move |_| selected_date.set(iso_click.clone()),
                                        div { class: "pms-cal-top",
                                            div { style: "display:flex; align-items:center; gap:5px;",
                                                span { class: "{num_cls}", "{day_num}" }
                                                if is_today {
                                                    span { class: "pms-cal-today-tag", "Today" }
                                                }
                                            }
                                            if count > 0 {
                                                span { class: "{cnt_cls}", "{count}" }
                                            }
                                        }
                                        for b in day_res.iter().take(3) {
                                            {
                                                let (pcls, _) = res_pill(&b.status);
                                                let short_name = b.guest_name.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
                                                let is_arrival = b.check_in_date == iso;
                                                let arr_mark = if is_arrival { "▸ " } else { "" };
                                                rsx! {
                                                    div { class: "pms-cal-pill {pcls}",
                                                        span { class: "pms-cal-rm", "{arr_mark}{b.room_number}" }
                                                        span { class: "pms-cal-guest", "{short_name}" }
                                                    }
                                                }
                                            }
                                        }
                                        if count > 3 {
                                            span { class: "pms-cal-more", "{more_lbl}" }
                                        }
                                        if count > 0 {
                                            div { class: "pms-cal-occ-bar",
                                                div { class: "{fill_cls}", style: "{fill_style}" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                div { class: "pms-card", style: "padding:0; overflow:hidden;",
                    div { class: "pms-table-wrap", style: "border:none;",
                        table { class: "pms-table",
                            thead { tr { th { "No." } th { "Guest" } th { "Room" } th { "Check-in" } th { "Check-out" } th { style: "text-align:right;", "Amount" } th { style: "text-align:center;", "Status" } } }
                            tbody {
                                for r in filtered_res.clone() {
                                    {
                                        let rc = r.clone();
                                        let amt = format_minor(r.total_room_charge_minor, &r.currency_code, 2);
                                        rsx! {
                                            tr { onclick: move |_| detail_res.set(Some(rc.clone())),
                                                td { class: "mono", strong { "{r.reservation_no}" } }
                                                td { strong { "{r.guest_name}" } }
                                                td { class: "mono", "{r.room_number}" }
                                                td { class: "mono", "{r.check_in_date}" }
                                                td { class: "mono", "{r.check_out_date}" }
                                                td { class: "mono", style: "text-align:right;", "{amt}" }
                                                td { style: "text-align:center;", BookingBadge { status: r.status.clone() } }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Right Summary Sidebar (collapsible dropdown cards + close X button)
            if show_sidebar {
                div { style: "display:flex; flex-direction:column; gap:8px;",
                    div { class: "pms-cal-panel-head",
                        strong { "Date Summary Panel" }
                        button {
                            class: "pms-cal-close-x",
                            r#type: "button",
                            title: "Close side panel (re-open from Window menu)",
                            onclick: move |_| ctx.cal_show_sidebar.set(false),
                            "×"
                        }
                    }

                    // Card 1: Selected Date Summary (dropdown)
                    div { class: "pms-card", style: "padding:8px 10px;",
                        button {
                            class: "pms-cal-collapse-btn",
                            r#type: "button",
                            onclick: move |_| {
                                let cur = *ctx.cal_show_summary.read();
                                ctx.cal_show_summary.set(!cur);
                            },
                            div { style: "display:flex; align-items:center; gap:6px; min-width:0;",
                                span { class: "pms-cal-caret", if show_summary { "▾" } else { "▸" } }
                                strong { class: "pms-card-title", style: "font-size:12.5px;", "{sel_date_pretty}" }
                            }
                            span { class: "pms-badge c-blue", "{sel_occ_pct}% Full" }
                        }
                        if show_summary {
                            div { class: "pms-cal-occ-bar", style: "height:6px; margin-top:2px;",
                                div { class: "{sel_bar_cls}", style: "width:{sel_occ_pct}%;" }
                            }
                            div { class: "pms-cal-stat4",
                                div { class: "pms-cal-stat-box",
                                    span { "Bookings" }
                                    strong { "{day_bookings.len()} / {room_total}" }
                                }
                                div { class: "pms-cal-stat-box",
                                    span { "In-house" }
                                    strong { style: "color:#1d4ed8;", "{sel_inhouse}" }
                                }
                                div { class: "pms-cal-stat-box",
                                    span { "Check-in" }
                                    strong { style: "color:#15803d;", "{sel_checkins}" }
                                }
                                div { class: "pms-cal-stat-box",
                                    span { "Check-out" }
                                    strong { style: "color:#c2410c;", "{sel_checkouts}" }
                                }
                            }
                        }
                    }

                    // Card 2: Bookings on Date (dropdown)
                    div { class: "pms-card", style: "padding:8px 10px;",
                        button {
                            class: "pms-cal-collapse-btn",
                            r#type: "button",
                            onclick: move |_| {
                                let cur = *ctx.cal_show_bookings.read();
                                ctx.cal_show_bookings.set(!cur);
                            },
                            div { style: "display:flex; align-items:center; gap:6px;",
                                span { class: "pms-cal-caret", if show_bookings { "▾" } else { "▸" } }
                                strong { class: "pms-card-title", style: "font-size:12.5px;", "Bookings on Date" }
                            }
                            span { class: "pms-badge c-sky", "{day_bookings.len()}" }
                        }
                        if show_bookings {
                            if day_bookings.is_empty() {
                                div { class: "pms-empty", style: "padding:12px 8px;", "No bookings on this date." }
                            } else {
                                div { style: "display:flex; flex-direction:column; gap:6px; max-height:245px; overflow-y:auto; padding-right:2px;",
                                    for db in day_bookings.clone() {
                                        {
                                            let dbc = db.clone();
                                            let (pcls, _) = res_pill(&db.status);
                                            let dates_lbl = format!("{} → {}", &db.check_in_date[5..], &db.check_out_date[5..]);
                                            rsx! {
                                                button {
                                                    class: "pms-cal-bk-card {pcls}",
                                                    onclick: move |_| detail_res.set(Some(dbc.clone())),
                                                    div { class: "pms-cal-bk-top",
                                                        strong { style: "font-size:12px; color:#0f2544;", "Room {db.room_number}" }
                                                        BookingBadge { status: db.status.clone() }
                                                    }
                                                    div { style: "font-size:11.5px; font-weight:600; color:#1e293b;", "{db.guest_name}" }
                                                    div { class: "pms-cal-bk-sub",
                                                        span { class: "mono", "{db.reservation_no}" }
                                                        span { class: "mono", "{dates_lbl}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Card 3: Status Legend (dropdown)
                    div { class: "pms-card", style: "padding:8px 10px;",
                        button {
                            class: "pms-cal-collapse-btn",
                            r#type: "button",
                            onclick: move |_| {
                                let cur = *ctx.cal_show_legend.read();
                                ctx.cal_show_legend.set(!cur);
                            },
                            div { style: "display:flex; align-items:center; gap:6px;",
                                span { class: "pms-cal-caret", if show_legend { "▾" } else { "▸" } }
                                strong { class: "pms-card-title", style: "font-size:12.5px;", "Status Legend" }
                            }
                        }
                        if show_legend {
                            div { class: "pms-cal-legend-grid",
                                for st in ["confirmed", "checked_in", "completed", "pending", "cancelled", "no_show"] {
                                    {
                                        let (cls, lbl) = res_pill(st);
                                        rsx! {
                                            span { class: "pms-badge {cls}",
                                                span { class: "pms-cal-legend-dot" }
                                                "{lbl}"
                                            }
                                        }
                                    }
                                }
                            }
                            div { style: "font-size:10.5px; color:#64748b; margin-top:2px;", "▸ marks check-in arrival day" }
                        }
                    }

                    div { style: "display:grid; grid-template-columns:1fr; gap:7px;",
                        button { class: "pms-btn pms-btn-primary pms-btn-lg", onclick: move |_| ctx.show_new_booking_modal.set(true), "+ New Reservation" }
                    }
                }
            }
        }

        if let Some(sel) = detail_res.read().clone() {
            {
                let seg_ci = sel.segment_id.clone();
                let seg_co = sel.segment_id.clone();
                let res_inv = sel.id.clone();
                let res_cn = sel.id.clone();
                let tot_s = format_minor(sel.total_room_charge_minor, &sel.currency_code, 2);
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog",
                            div { class: "pms-card-head",
                                h2 { class: "pms-card-title", style: "font-size:15px;", "{sel.reservation_no} — {sel.guest_name}" }
                                BookingBadge { status: sel.status.clone() }
                            }
                            div { class: "pms-kv", span { "Room" } strong { "Room {sel.room_number} ({sel.room_type_name})" } }
                            div { class: "pms-kv", span { "Dates" } strong { class: "mono", "{sel.check_in_date} → {sel.check_out_date}" } }
                            div { class: "pms-kv", span { "Total Room Price" } strong { class: "mono", "{tot_s}" } }
                            div { class: "pms-row", style: "margin-top:6px;",
                                if sel.segment_status == "active" {
                                    button { class: "pms-btn pms-btn-green", onclick: move |_| { if let Some(tok) = ctx.token_opt() { match ctx.svc().check_in(&tok, &seg_ci, None) { Ok(()) => { detail_res.set(None); ctx.refresh(); ctx.notify("success", "Guest checked in."); } Err(e) => ctx.notify("error", e.to_string()), } } }, "Check-in" }
                                }
                                if sel.segment_status == "checked_in" {
                                    button { class: "pms-btn pms-btn-primary", onclick: move |_| { if let Some(tok) = ctx.token_opt() { match ctx.svc().check_out(&tok, &seg_co) { Ok(()) => { detail_res.set(None); ctx.refresh(); ctx.notify("success", "Guest checked out."); } Err(e) => ctx.notify("error", e.to_string()), } } }, "Check-out" }
                                }
                                button { class: "pms-btn", onclick: move |_| { if let Some(tok) = ctx.token_opt() { match ctx.svc().create_invoice_from_reservation(&tok, &res_inv, 0, None, 0) { Ok(_) => { detail_res.set(None); ctx.refresh(); ctx.notify("success", "Invoice created."); } Err(e) => ctx.notify("error", e.to_string()), } } }, "Create Invoice" }
                                if sel.segment_status == "active" {
                                    button { class: "pms-btn pms-btn-danger", onclick: move |_| { if let Some(tok) = ctx.token_opt() { match ctx.svc().cancel_reservation(&tok, &res_cn, "Cancelled") { Ok(()) => { detail_res.set(None); ctx.refresh(); ctx.notify("success", "Reservation cancelled."); } Err(e) => ctx.notify("error", e.to_string()), } } }, "Cancel" }
                                }
                                button { class: "pms-btn", style: "margin-left:auto;", onclick: move |_| detail_res.set(None), "Close" }
                            }
                        }
                    }
                }
            }
        }
    }
}
