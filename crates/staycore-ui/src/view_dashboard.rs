//! Screenshot 3: Executive Dashboard — 100% live data from SQLite (zero mock rows).

use crate::icons::PmsIcon;
use crate::state::{AppCtx, Page};
use crate::ui::{format_bp_whole, format_minor, friendly_activity_summary, room_pill};
use chrono::{Datelike, Duration, Local};
use dioxus::prelude::*;

/// Executive PMS Dashboard matching Screenshot 3.
#[component]
pub fn DashboardView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let Some(dash) = ctx.dashboard.read().clone() else {
        return rsx! { div { class: "pms-empty", "Loading dashboard..." } };
    };
    let properties = ctx.properties.read().clone();
    let rooms = ctx.rooms.read().clone();
    let reservations = ctx.reservations.read().clone();
    let invoices = ctx.invoices.read().clone();
    let maint = ctx.maint_reqs.read().clone();
    let activities = ctx.activities.read().clone();
    let active_prop = ctx.active_property_id.read().clone().unwrap_or_default();

    let now_local = Local::now();
    let date_label = now_local.format("%A, %d %B %Y   %I:%M %p").to_string();
    let today_iso = now_local.format("%Y-%m-%d").to_string();
    let year_prefix = today_iso.get(0..4).unwrap_or("2026");

    let cur = dash.currency_code.clone();
    let total = dash.total_rooms.max(0);
    let occ_pct_int = (dash.occupancy_bp / 100).clamp(0, 100);
    let pct_of = |n: i64| -> i64 {
        if total > 0 {
            (n * 100) / total
        } else {
            0
        }
    };

    // SVG Donut Ring math (integer circumference ≈ 314 for r=50; ZERO floats!)
    let occ_arc = (occ_pct_int * 314) / 100;
    let avail_arc = (pct_of(dash.available_rooms) * 314) / 100;
    let res_arc = (pct_of(dash.reserved_rooms) * 314) / 100;
    let clean_arc = (pct_of(dash.cleaning_rooms) * 314) / 100;

    let cancelled_today = reservations
        .iter()
        .filter(|r| r.status == "cancelled" && r.check_in_date == today_iso)
        .count();
    let noshow_today = reservations
        .iter()
        .filter(|r| r.status == "no_show" && r.check_in_date == today_iso)
        .count();
    let inhouse_count = reservations
        .iter()
        .filter(|r| r.segment_status == "checked_in")
        .count();
    let rev_year_minor: i64 = invoices
        .iter()
        .filter(|i| i.status == "issued" && i.issue_date.starts_with(year_prefix))
        .map(|i| i.total_minor)
        .sum();

    // Last 7 days occupancy trend computed from real SQLite reservations
    let trend_days: Vec<(String, i64)> = (0..7)
        .map(|offset| {
            let d = now_local.date_naive() - Duration::days(6 - offset);
            let iso = d.format("%Y-%m-%d").to_string();
            let lbl = d.format("%d %b").to_string();
            let booked = reservations
                .iter()
                .filter(|r| {
                    r.segment_status != "cancelled"
                        && r.segment_status != "no_show"
                        && r.check_in_date <= iso
                        && r.check_out_date > iso
                })
                .count() as i64;
            let pct = if total > 0 {
                ((booked * 100) / total).min(100)
            } else {
                0
            };
            (lbl, pct)
        })
        .collect();
    let trend_pts: String = trend_days
        .iter()
        .enumerate()
        .map(|(i, (_, pct))| {
            let x = 28 + (i as i64) * 52;
            let y = 112 - ((pct * 92) / 100);
            format!("{x},{y}")
        })
        .collect::<Vec<_>>()
        .join(" ");
    let area_pts = format!("28,112 {trend_pts} 340,112");

    // Live operational notifications
    let mut notifs: Vec<(&'static str, String)> = Vec::new();
    let open_maint = maint
        .iter()
        .filter(|m| m.status != "completed" && m.status != "cancelled")
        .count();
    if open_maint > 0 {
        notifs.push((
            "c-red",
            format!("{open_maint} maintenance request(s) require attention."),
        ));
    }
    if dash.outstanding_balance_minor > 0 {
        notifs.push((
            "c-yellow",
            format!(
                "Outstanding payment: {}",
                format_minor(dash.outstanding_balance_minor, &cur, 2)
            ),
        ));
    }
    if dash.check_outs_today > 0 {
        notifs.push((
            "c-blue",
            format!("{} check-out(s) scheduled today.", dash.check_outs_today),
        ));
    }
    if dash.backup_overdue {
        notifs.push((
            "c-blue",
            "Daily encrypted backup not yet created today.".to_owned(),
        ));
    }

    // Group room tiles (up to 10 visible for floor status card)
    let room_tiles: Vec<_> = rooms.iter().take(10).cloned().collect();
    let _ = now_local.year();

    rsx! {
        // Header Row
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "dashboard", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "Dashboard" }
                    p { class: "pms-page-sub", "Overview of hotel operations, occupancy, reservations and revenue." }
                }
            }
            div { class: "pms-head-controls",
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
                        for pr in properties {
                            option { value: "{pr.id}", "{pr.name}" }
                        }
                    }
                }
                div { class: "pms-date-pill",
                    PmsIcon { name: "calendar", size: 14, color: "#1a56db" }
                    span { "{date_label}" }
                }
            }
        }

        // Row 1: 6 Pastel KPI Tiles
        div { class: "pms-kpi-6",
            div { class: "pms-kpi-tile c-blue",
                PmsIcon { name: "bed", size: 26, color: "#1d4ed8" }
                div { div { class: "pms-kpi-lbl", "Total Rooms" } div { class: "pms-kpi-val", "{dash.total_rooms}" } }
            }
            div { class: "pms-kpi-tile c-green",
                PmsIcon { name: "bed", size: 26, color: "#15803d" }
                div { div { class: "pms-kpi-lbl", "Occupied" } div { class: "pms-kpi-val", "{dash.occupied_rooms}" } }
            }
            div { class: "pms-kpi-tile c-sky",
                PmsIcon { name: "checkin", size: 26, color: "#0369a1" }
                div { div { class: "pms-kpi-lbl", "Check-in Today" } div { class: "pms-kpi-val", "{dash.check_ins_today}" } }
            }
            div { class: "pms-kpi-tile c-peach",
                PmsIcon { name: "checkout", size: 26, color: "#c2410c" }
                div { div { class: "pms-kpi-lbl", "Check-out Today" } div { class: "pms-kpi-val", "{dash.check_outs_today}" } }
            }
            div { class: "pms-kpi-tile c-purple",
                PmsIcon { name: "calendar", size: 26, color: "#6d28d9" }
                div { div { class: "pms-kpi-lbl", "Upcoming" } div { class: "pms-kpi-val", "{dash.upcoming_reservations}" } }
            }
            div { class: "pms-kpi-tile c-blue",
                PmsIcon { name: "coins", size: 26, color: "#4338ca" }
                div { div { class: "pms-kpi-lbl", "Today's Revenue" } div { class: "pms-kpi-val", style: "font-size:16px;", "{format_minor(dash.revenue_today_minor, &cur, 2)}" } }
            }
        }

        // Row 2: Occupancy Donut | Room Status Overview | Today at a Glance | Quick Actions
        div { class: "pms-dash-row2",
            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Room Occupancy" } }
                div { style: "display:flex; align-items:center; gap:12px;",
                    svg { width: "126", height: "126", view_box: "0 0 126 126",
                        circle { cx: "63", cy: "63", r: "50", fill: "none", stroke: "#e5edf7", stroke_width: "14" }
                        circle { cx: "63", cy: "63", r: "50", fill: "none", stroke: "#16a34a", stroke_width: "14", stroke_dasharray: "{occ_arc} 314", transform: "rotate(-90 63 63)" }
                        circle { cx: "63", cy: "63", r: "50", fill: "none", stroke: "#2563eb", stroke_width: "14", stroke_dasharray: "{avail_arc} 314", stroke_dashoffset: "-{occ_arc}", transform: "rotate(-90 63 63)" }
                        circle { cx: "63", cy: "63", r: "50", fill: "none", stroke: "#f59e0b", stroke_width: "14", stroke_dasharray: "{res_arc} 314", stroke_dashoffset: "-{occ_arc + avail_arc}", transform: "rotate(-90 63 63)" }
                        circle { cx: "63", cy: "63", r: "50", fill: "none", stroke: "#eab308", stroke_width: "14", stroke_dasharray: "{clean_arc} 314", stroke_dashoffset: "-{occ_arc + avail_arc + res_arc}", transform: "rotate(-90 63 63)" }
                        text { x: "63", y: "60", text_anchor: "middle", font_size: "22", font_weight: "800", fill: "#0f172a", "{format_bp_whole(dash.occupancy_bp)}" }
                        text { x: "63", y: "77", text_anchor: "middle", font_size: "11", fill: "#475569", "Occupied" }
                    }
                    div { style: "flex:1; display:flex; flex-direction:column; gap:5px; font-size:12px;",
                        div { class: "pms-kv", span { "● Occupied" } strong { "{dash.occupied_rooms} ({pct_of(dash.occupied_rooms)}%)" } }
                        div { class: "pms-kv", span { "● Available" } strong { "{dash.available_rooms} ({pct_of(dash.available_rooms)}%)" } }
                        div { class: "pms-kv", span { "● Reserved" } strong { "{dash.reserved_rooms} ({pct_of(dash.reserved_rooms)}%)" } }
                        div { class: "pms-kv", span { "● Cleaning" } strong { "{dash.cleaning_rooms} ({pct_of(dash.cleaning_rooms)}%)" } }
                        div { class: "pms-kv", span { "● Maintenance" } strong { "{dash.maintenance_rooms} ({pct_of(dash.maintenance_rooms)}%)" } }
                    }
                }
                div { style: "text-align:center; font-size:11.5px; font-weight:700; color:#334155;", "Total Rooms : {dash.total_rooms}" }
            }

            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Room Status Overview" } }
                div { class: "pms-mini-tiles4",
                    div { class: "pms-mini-tile c-green",
                        PmsIcon { name: "bed", size: 18, color: "#15803d" }
                        strong { style: "font-size:18px;", "{dash.occupied_rooms}" }
                        span { "Occupied" }
                    }
                    div { class: "pms-mini-tile c-blue",
                        PmsIcon { name: "bed", size: 18, color: "#1d4ed8" }
                        strong { style: "font-size:18px;", "{dash.available_rooms}" }
                        span { "Available" }
                    }
                    div { class: "pms-mini-tile c-yellow",
                        PmsIcon { name: "broom", size: 18, color: "#b45309" }
                        strong { style: "font-size:18px;", "{dash.cleaning_rooms}" }
                        span { "Cleaning" }
                    }
                    div { class: "pms-mini-tile c-red",
                        PmsIcon { name: "wrench", size: 18, color: "#b91c1c" }
                        strong { style: "font-size:18px;", "{dash.maintenance_rooms}" }
                        span { "Maintenance" }
                    }
                }
            }

            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Today at a Glance" } }
                div { class: "pms-kv", span { "Check-in" } strong { "{dash.check_ins_today} today" } }
                div { class: "pms-kv", span { "Check-out" } strong { "{dash.check_outs_today} today" } }
                div { class: "pms-kv", span { "In-house Guests" } strong { "{inhouse_count} active" } }
                div { class: "pms-kv", span { "Upcoming Arrivals" } strong { "{dash.upcoming_reservations} bookings" } }
                div { class: "pms-kv", span { "Cancellations" } strong { "{cancelled_today} bookings" } }
                div { class: "pms-kv", span { "No-show" } strong { "{noshow_today} bookings" } }
            }

            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", "Quick Actions" } }
                div { class: "pms-qa-stack",
                    button { class: "pms-qa-btn c-green", onclick: move |_| { ctx.show_new_booking_modal.set(true); ctx.open_page(Page::Calendar); }, PmsIcon { name: "calendar", size: 14, color: "#15803d" } "New Reservation" }
                    button { class: "pms-qa-btn c-blue", onclick: move |_| ctx.open_page(Page::FrontDesk), PmsIcon { name: "checkin", size: 14, color: "#1d4ed8" } "Check-in" }
                    button { class: "pms-qa-btn c-peach", onclick: move |_| ctx.open_page(Page::FrontDesk), PmsIcon { name: "checkout", size: 14, color: "#c2410c" } "Check-out" }
                    button { class: "pms-qa-btn c-purple", onclick: move |_| ctx.open_page(Page::Billing), PmsIcon { name: "billing", size: 14, color: "#6d28d9" } "Create Invoice" }
                    button { class: "pms-qa-btn c-sky", onclick: move |_| ctx.open_page(Page::Reports), PmsIcon { name: "print", size: 14, color: "#0369a1" } "Print Report" }
                }
            }
        }

        // Row 3: Occupancy Trend | Revenue Overview | Recent Activities
        div { class: "pms-dash-row3",
            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", PmsIcon { name: "reports", size: 14, color: "#1a56db" } "Occupancy Trend (Last 7 Days)" } }
                svg { width: "100%", height: "136", view_box: "0 0 368 136",
                    line { x1: "28", y1: "20", x2: "340", y2: "20", stroke: "#e2e8f0" }
                    line { x1: "28", y1: "66", x2: "340", y2: "66", stroke: "#e2e8f0" }
                    line { x1: "28", y1: "112", x2: "340", y2: "112", stroke: "#cbd5e1" }
                    polygon { points: "{area_pts}", fill: "rgba(37, 99, 235, 0.16)" }
                    polyline { points: "{trend_pts}", fill: "none", stroke: "#2563eb", stroke_width: "2.5" }
                    for (i, (lbl, pct)) in trend_days.iter().enumerate() {
                        {
                            let x = 28 + (i as i64) * 52;
                            let y = 112 - ((pct * 92) / 100);
                            rsx! {
                                circle { cx: "{x}", cy: "{y}", r: "3.5", fill: "#2563eb" }
                                text { x: "{x}", y: "128", text_anchor: "middle", font_size: "9.5", fill: "#475569", "{lbl}" }
                            }
                        }
                    }
                }
            }

            div { class: "pms-card",
                div { class: "pms-card-head", h3 { class: "pms-card-title", PmsIcon { name: "coins", size: 14, color: "#1a56db" } "Revenue Overview" } }
                div { style: "display:grid; grid-template-columns:repeat(3,1fr); gap:8px; text-align:center; padding-top:16px;",
                    div {
                        div { style: "font-size:11px; color:#64748b; font-weight:600;", "Today" }
                        div { style: "font-size:15px; font-weight:800; margin-top:4px;", "{format_minor(dash.revenue_today_minor, &cur, 2)}" }
                    }
                    div {
                        div { style: "font-size:11px; color:#64748b; font-weight:600;", "This Month" }
                        div { style: "font-size:15px; font-weight:800; margin-top:4px;", "{format_minor(dash.revenue_month_minor, &cur, 2)}" }
                    }
                    div {
                        div { style: "font-size:11px; color:#64748b; font-weight:600;", "This Year" }
                        div { style: "font-size:15px; font-weight:800; margin-top:4px;", "{format_minor(rev_year_minor, &cur, 2)}" }
                    }
                }
                div { style: "margin-top:auto; padding-top:10px; border-top:1px solid #eef2f7; font-size:11px; color:#475569; display:flex; justify-content:space-between;",
                    span { "Net Cash Received (Month): " strong { "{format_minor(dash.payments_received_month_minor, &cur, 2)}" } }
                    span { "Outstanding: " strong { "{format_minor(dash.outstanding_balance_minor, &cur, 2)}" } }
                }
            }

            div { class: "pms-card",
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", "Recent Activities" }
                    button { class: "pms-link-btn", onclick: move |_| ctx.open_page(Page::Logs), "View All" }
                }
                if activities.is_empty() {
                    div { class: "pms-empty", style: "padding:10px;", "No activity recorded yet." }
                } else {
                    for ev in activities.iter().take(5) {
                        {
                            let ts = ev.created_at.get(11..16).unwrap_or("--:--");
                            let clean_msg = friendly_activity_summary(&ev.summary);
                            rsx! {
                                div { style: "display:flex; gap:8px; font-size:11.5px; border-bottom:1px solid #f1f5f9; padding-bottom:4px;",
                                    span { class: "mono", style: "color:#64748b; flex-shrink:0;", "{ts}" }
                                    span { "{clean_msg}" }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Row 4: Room Floor Status | Notifications
        div { class: "pms-dash-row4",
            div { class: "pms-card",
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", PmsIcon { name: "bed", size: 14, color: "#1a56db" } "Room Floor Status" }
                    button { class: "pms-link-btn", onclick: move |_| ctx.open_page(Page::Rooms), "Manage Rooms" }
                }
                if room_tiles.is_empty() {
                    div { class: "pms-empty", style: "padding:12px;", "No rooms yet. Click Manage Rooms to add rooms." }
                } else {
                    div { class: "pms-floor-grid",
                        for rm in room_tiles {
                            {
                                let (cls, lbl) = room_pill(&rm.operational_status);
                                rsx! {
                                    button {
                                        class: "pms-floor-tile {cls}",
                                        onclick: move |_| ctx.open_page(Page::Rooms),
                                        strong { "{rm.room_number}" }
                                        span { "{lbl}" }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            div { class: "pms-card",
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", "Notifications " span { class: "pms-badge c-red", "{notifs.len()}" } }
                    button { class: "pms-link-btn", onclick: move |_| ctx.open_page(Page::Backup), "View" }
                }
                if notifs.is_empty() {
                    div { class: "pms-empty", style: "padding:12px;", "Everything looks good." }
                } else {
                    for (cls, msg) in notifs.into_iter().take(4) {
                        div { class: "pms-alert {cls}", style: "padding:5px 8px; font-size:11.5px;", "{msg}" }
                    }
                }
            }
        }
    }
}
