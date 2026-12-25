//! Screenshot 2: Complete Room Management — Room List (CRUD + Pagination + Delete Confirm),
//! Room Types (Full CRUD), Room Plan (Floor Grouping + Floor CRUD + Assignment),
//! and Room Status (Live Operational & Housekeeping Control Board + History Modal).

use crate::icons::PmsIcon;
use crate::state::{AppCtx, Page};
use crate::ui::{format_minor, parse_decimal_minor, room_pill, BookingBadge, RoomBadge};
use dioxus::prelude::*;
use staycore_app::dto::{FloorDto, RoomDetailsInput, RoomDto, RoomTypeDto};

fn smoking_label(s: &str) -> &'static str {
    match s {
        "smoking" => "Smoking Allowed",
        "outdoor_only" => "Balcony / Outdoor",
        _ => "Non-Smoking",
    }
}

const STATUS_OPTS: [&str; 6] = [
    "available",
    "occupied",
    "reserved",
    "cleaning",
    "maintenance",
    "out_of_service",
];

const HK_OPTS: [&str; 5] = [
    "clean",
    "dirty",
    "cleaning_in_progress",
    "inspection",
    "ready",
];

fn hk_label(state: &str) -> &'static str {
    match state {
        "clean" => "Clean",
        "dirty" => "Dirty",
        "cleaning_in_progress" => "Cleaning",
        "inspection" => "Inspection",
        "ready" => "Ready",
        _ => "Clean",
    }
}

fn hk_pill_cls(state: &str) -> &'static str {
    match state {
        "clean" | "ready" => "c-green",
        "dirty" => "c-red",
        "cleaning_in_progress" => "c-yellow",
        "inspection" => "c-purple",
        _ => "c-gray",
    }
}

/// Room Management matching Screenshot 2 with all 4 sidebar functions complete.
#[component]
pub fn RoomsView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut subtab = use_signal(|| "list".to_owned());

    // Filters
    let mut filter_floor = use_signal(String::new);
    let mut filter_type = use_signal(String::new);
    let mut filter_status = use_signal(String::new);
    let mut search = use_signal(String::new);
    let mut selected_id = use_signal(String::new);
    let mut page_num = use_signal(|| 1usize);
    let mut per_page = use_signal(|| 10usize);

    // Room Add Modal
    let mut show_add_room = use_signal(|| false);
    let mut add_prop_id = use_signal(String::new);
    let mut add_no = use_signal(String::new);
    let mut add_type_id = use_signal(String::new);
    let mut add_floor_id = use_signal(String::new);
    let mut add_rate = use_signal(String::new);
    let mut add_display = use_signal(String::new);

    // Room Edit Modal
    let mut editing_room = use_signal(|| None::<RoomDto>);
    let mut edit_no = use_signal(String::new);
    let mut edit_display = use_signal(String::new);
    let mut edit_type_id = use_signal(String::new);
    let mut edit_floor_id = use_signal(String::new);
    let mut edit_rate = use_signal(String::new);
    let mut edit_capacity = use_signal(String::new);
    let mut edit_bed_type = use_signal(String::new);
    let mut edit_bed_count = use_signal(|| "1".to_owned());
    let mut edit_size_sqm = use_signal(String::new);
    let mut edit_smoking = use_signal(|| "non_smoking".to_owned());
    let mut edit_view = use_signal(String::new);
    let mut edit_amenities = use_signal(String::new);
    let mut edit_desc = use_signal(String::new);

    // Room Delete Confirm Modal & Room History Modal
    let mut delete_target = use_signal(|| None::<RoomDto>);
    let mut history_target = use_signal(|| None::<RoomDto>);

    // Room Type CRUD Modal
    let mut show_rt_modal = use_signal(|| false);
    let mut editing_rt_id = use_signal(|| None::<String>);
    let mut rt_prop_id = use_signal(String::new);
    let mut rt_code = use_signal(String::new);
    let mut rt_name = use_signal(String::new);
    let mut rt_desc = use_signal(String::new);
    let mut rt_adults = use_signal(|| "2".to_owned());
    let mut rt_children = use_signal(|| "1".to_owned());
    let mut rt_rate = use_signal(|| "180.00".to_owned());
    let mut delete_rt_target = use_signal(|| None::<RoomTypeDto>);

    // Floor Management Modal (Room Plan)
    let mut show_floor_modal = use_signal(|| false);
    let mut fl_prop_id = use_signal(String::new);
    let mut fl_number = use_signal(|| "1".to_owned());
    let mut fl_label = use_signal(|| "Level 1".to_owned());
    let mut delete_fl_target = use_signal(|| None::<FloorDto>);

    // Sync subtab when user clicks Room List / Room Types / Room Plan (Floor) / Room Status in sidebar
    use_effect(move || {
        let sub = ctx.sub_tab.read().clone();
        if matches!(sub.as_str(), "list" | "types" | "plan" | "status") {
            subtab.set(sub);
        }
    });

    let properties = ctx.properties.read().clone();
    let floors = ctx.floors.read().clone();
    let room_types = ctx.room_types.read().clone();
    let rooms = ctx.rooms.read().clone();
    let reservations = ctx.reservations.read().clone();
    let active_prop = ctx.active_property_id.read().clone().unwrap_or_default();

    let cur_sub = subtab.read().clone();
    let ff = filter_floor.read().clone();
    let ft = filter_type.read().clone();
    let fs = filter_status.read().clone();
    let q = search.read().to_ascii_lowercase();

    let filtered: Vec<_> = rooms
        .iter()
        .filter(|rm| {
            let floor_ok = if ff.is_empty() {
                true
            } else if ff == "__none__" {
                rm.floor_id.is_none()
            } else {
                rm.floor_id.as_deref() == Some(ff.as_str())
            };
            floor_ok
                && (ft.is_empty() || rm.room_type_id == ft)
                && (fs.is_empty() || rm.operational_status == fs)
                && (q.is_empty()
                    || rm.room_number.to_ascii_lowercase().contains(&q)
                    || rm.room_type_name.to_ascii_lowercase().contains(&q)
                    || rm
                        .display_name
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&q)
                    || rm
                        .floor_label
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&q))
        })
        .cloned()
        .collect();

    let pp = (*per_page.read()).max(1);
    let total_pages = (filtered.len().max(1)).div_ceil(pp);
    let cur_page = (*page_num.read()).clamp(1, total_pages);
    let start_idx = (cur_page - 1) * pp;
    let end_idx = (start_idx + pp).min(filtered.len());
    let page_rows: Vec<_> = filtered.iter().skip(start_idx).take(pp).cloned().collect();

    let sel_room = filtered
        .iter()
        .find(|r| r.id == *selected_id.read())
        .or_else(|| page_rows.first())
        .or_else(|| rooms.first())
        .cloned();

    // Live Summary Counts (6 pastel tiles)
    let cnt_total = rooms.len();
    let cnt_occ = rooms
        .iter()
        .filter(|r| r.operational_status == "occupied")
        .count();
    let cnt_avail = rooms
        .iter()
        .filter(|r| r.operational_status == "available")
        .count();
    let cnt_res = rooms
        .iter()
        .filter(|r| r.operational_status == "reserved")
        .count();
    let cnt_clean = rooms
        .iter()
        .filter(|r| r.operational_status == "cleaning")
        .count();
    let cnt_maint = rooms
        .iter()
        .filter(|r| {
            r.operational_status == "maintenance" || r.operational_status == "out_of_service"
        })
        .count();

    let default_prop = if !active_prop.is_empty() {
        active_prop.clone()
    } else {
        properties.first().map(|p| p.id.clone()).unwrap_or_default()
    };

    // Action openers
    let dp_add_open = default_prop.clone();
    let rts_add_open = room_types.clone();
    let mut open_add_room = move || {
        let pid = dp_add_open.clone();
        add_prop_id.set(pid.clone());
        let first_rt = rts_add_open
            .iter()
            .find(|rt| pid.is_empty() || rt.property_id == pid)
            .map(|rt| rt.id.clone())
            .unwrap_or_default();
        add_type_id.set(first_rt);
        add_floor_id.set(String::new());
        add_no.set(String::new());
        add_display.set(String::new());
        add_rate.set(String::new());
        show_add_room.set(true);
    };

    let mut open_edit_room = move |rm: RoomDto| {
        edit_no.set(rm.room_number.clone());
        edit_display.set(rm.display_name.clone().unwrap_or_default());
        edit_type_id.set(rm.room_type_id.clone());
        edit_floor_id.set(rm.floor_id.clone().unwrap_or_default());
        edit_rate.set(format_minor(rm.effective_rate_minor, "", 2).replace(',', ""));
        edit_capacity.set(rm.capacity_override.map(|v| v.to_string()).unwrap_or_default());
        edit_bed_type.set(rm.bed_type.clone().unwrap_or_default());
        edit_bed_count.set(rm.bed_count.max(1).to_string());
        edit_size_sqm.set(rm.room_size_sqm.map(|v| v.to_string()).unwrap_or_default());
        edit_smoking.set(rm.smoking_policy.clone());
        edit_view.set(rm.view_type.clone().unwrap_or_default());
        edit_amenities.set(rm.amenities.clone().unwrap_or_default());
        edit_desc.set(rm.description.clone().unwrap_or_default());
        editing_room.set(Some(rm));
    };

    let dp_rt_open = default_prop.clone();
    let mut open_new_rt = move || {
        editing_rt_id.set(None);
        rt_prop_id.set(dp_rt_open.clone());
        rt_code.set(String::new());
        rt_name.set(String::new());
        rt_desc.set(String::new());
        rt_adults.set("2".to_owned());
        rt_children.set("1".to_owned());
        rt_rate.set("180.00".to_owned());
        show_rt_modal.set(true);
    };

    let mut open_edit_rt = move |rt: RoomTypeDto| {
        editing_rt_id.set(Some(rt.id));
        rt_prop_id.set(rt.property_id);
        rt_code.set(rt.code);
        rt_name.set(rt.name);
        rt_desc.set(rt.description.unwrap_or_default());
        rt_adults.set(rt.max_adults.to_string());
        rt_children.set(rt.max_children.to_string());
        rt_rate.set(format_minor(rt.base_rate_minor, "", 2));
        show_rt_modal.set(true);
    };

    let dp_fl_open = default_prop.clone();
    let fls_len_next = (floors.len() + 1) as i64;
    let mut open_add_floor = move || {
        fl_prop_id.set(dp_fl_open.clone());
        fl_number.set(fls_len_next.to_string());
        fl_label.set(format!("Level {fls_len_next}"));
        show_floor_modal.set(true);
    };

    // Submit handlers
    let submit_add_room = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let pid = add_prop_id.read().clone();
        if pid.is_empty() {
            ctx.notify("error", "Please select a property first.");
            return;
        }
        let rtid = add_type_id.read().clone();
        if rtid.is_empty() {
            ctx.notify("error", "Create a Room Type first in the 'Room Types' tab.");
            return;
        }
        let rate_raw = add_rate.read().clone();
        let override_minor = if rate_raw.trim().is_empty() {
            None
        } else {
            match parse_decimal_minor(&rate_raw, 2) {
                Some(v) => Some(v),
                None => {
                    ctx.notify("error", "Enter a valid rate override (e.g. 220.00).");
                    return;
                }
            }
        };
        let rno = add_no.read().clone();
        let dn = add_display.read().clone();
        let dn_opt = if dn.trim().is_empty() {
            None
        } else {
            Some(dn.trim())
        };
        let fl_sel = add_floor_id.read().clone();
        match ctx
            .svc()
            .create_room(&tok, &pid, &rtid, &rno, dn_opt, override_minor)
        {
            Ok(rm) => {
                if !fl_sel.is_empty() {
                    let _ = ctx.svc().assign_room_floor(&tok, &rm.id, Some(&fl_sel));
                }
                show_add_room.set(false);
                selected_id.set(rm.id);
                ctx.refresh();
                ctx.notify("success", format!("Room {} added.", rm.room_number));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let submit_edit_room = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let Some(rm) = editing_room.read().clone() else {
            return;
        };
        let rate_raw = edit_rate.read().clone();
        let ov = if rate_raw.trim().is_empty() {
            None
        } else {
            match parse_decimal_minor(&rate_raw, 2) {
                Some(v) => Some(v),
                None => {
                    ctx.notify("error", "Enter a valid rate (e.g. 220.00).");
                    return;
                }
            }
        };
        let cap_raw = edit_capacity.read().clone();
        let cap_ov = if cap_raw.trim().is_empty() {
            None
        } else {
            match cap_raw.trim().parse::<i64>() {
                Ok(v) if v >= 1 => Some(v),
                _ => {
                    ctx.notify("error", "Max guests must be a number of 1 or more.");
                    return;
                }
            }
        };
        let size_raw = edit_size_sqm.read().clone();
        let size_sqm = if size_raw.trim().is_empty() {
            None
        } else {
            match size_raw.trim().parse::<i64>() {
                Ok(v) if v >= 1 => Some(v),
                _ => {
                    ctx.notify("error", "Room size must be a positive number (m²).");
                    return;
                }
            }
        };
        let to_opt = |s: &str| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_owned())
            }
        };
        let input = RoomDetailsInput {
            room_type_id: edit_type_id.read().clone(),
            room_number: edit_no.read().clone(),
            display_name: to_opt(&edit_display.read()),
            floor_id: to_opt(&edit_floor_id.read()),
            base_rate_override_minor: ov,
            capacity_override: cap_ov,
            bed_type: to_opt(&edit_bed_type.read()),
            bed_count: edit_bed_count.read().trim().parse::<i64>().unwrap_or(1).max(1),
            room_size_sqm: size_sqm,
            smoking_policy: edit_smoking.read().clone(),
            view_type: to_opt(&edit_view.read()),
            amenities: to_opt(&edit_amenities.read()),
            description: to_opt(&edit_desc.read()),
        };
        match ctx.svc().update_room_details(&tok, &rm.id, input) {
            Ok(u) => {
                editing_room.set(None);
                ctx.refresh();
                ctx.notify("success", format!("Room {} updated.", u.room_number));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let confirm_delete_room = move |_| {
        let (Some(tok), Some(rm)) = (ctx.token_opt(), delete_target.read().clone()) else {
            return;
        };
        match ctx.svc().deactivate_room(&tok, &rm.id) {
            Ok(()) => {
                delete_target.set(None);
                ctx.refresh();
                ctx.notify("success", format!("Room {} removed.", rm.room_number));
            }
            Err(e) => {
                delete_target.set(None);
                ctx.notify("error", e.to_string());
            }
        }
    };

    let submit_rt = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let pid = rt_prop_id.read().clone();
        let code_v = rt_code.read().clone();
        let name_v = rt_name.read().clone();
        let desc_v = rt_desc.read().clone();
        let desc_opt = if desc_v.trim().is_empty() {
            None
        } else {
            Some(desc_v.as_str())
        };
        let adults_v = rt_adults.read().trim().parse::<i64>().unwrap_or(0);
        let children_v = rt_children.read().trim().parse::<i64>().unwrap_or(0);
        let rate_raw = rt_rate.read().clone();
        let Some(rate_minor) = parse_decimal_minor(&rate_raw, 2) else {
            ctx.notify("error", "Enter a valid base rate (e.g. 180.00).");
            return;
        };
        let eid = editing_rt_id.read().clone();
        let res = match eid {
            Some(id) => ctx.svc().update_room_type(
                &tok, &id, &code_v, &name_v, desc_opt, adults_v, children_v, rate_minor,
            ),
            None => {
                if pid.is_empty() {
                    ctx.notify("error", "Select a property first.");
                    return;
                }
                ctx.svc().create_room_type_full(
                    &tok, &pid, &code_v, &name_v, desc_opt, adults_v, children_v, rate_minor,
                )
            }
        };
        match res {
            Ok(rt) => {
                show_rt_modal.set(false);
                editing_rt_id.set(None);
                ctx.refresh();
                ctx.notify("success", format!("Room type '{}' saved.", rt.name));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let confirm_delete_rt = move |_| {
        let (Some(tok), Some(rt)) = (ctx.token_opt(), delete_rt_target.read().clone()) else {
            return;
        };
        match ctx.svc().deactivate_room_type(&tok, &rt.id) {
            Ok(()) => {
                delete_rt_target.set(None);
                ctx.refresh();
                ctx.notify("success", format!("Room type '{}' removed.", rt.name));
            }
            Err(e) => {
                delete_rt_target.set(None);
                ctx.notify("error", e.to_string());
            }
        }
    };

    let submit_floor = move |ev: Event<FormData>| {
        ev.prevent_default();
        let Some(tok) = ctx.token_opt() else { return };
        let pid = fl_prop_id.read().clone();
        if pid.is_empty() {
            ctx.notify("error", "Select a property first.");
            return;
        }
        let num = fl_number.read().trim().parse::<i64>().unwrap_or(1);
        let lbl = fl_label.read().clone();
        match ctx.svc().create_floor(&tok, &pid, num, &lbl) {
            Ok(fl) => {
                show_floor_modal.set(false);
                ctx.refresh();
                ctx.notify("success", format!("Floor '{}' added.", fl.label));
            }
            Err(e) => ctx.notify("error", e.to_string()),
        }
    };

    let confirm_delete_floor = move |_| {
        let (Some(tok), Some(fl)) = (ctx.token_opt(), delete_fl_target.read().clone()) else {
            return;
        };
        match ctx.svc().delete_floor(&tok, &fl.id) {
            Ok(()) => {
                delete_fl_target.set(None);
                ctx.refresh();
                ctx.notify(
                    "success",
                    format!("Floor '{}' removed (rooms unassigned).", fl.label),
                );
            }
            Err(e) => {
                delete_fl_target.set(None);
                ctx.notify("error", e.to_string());
            }
        }
    };

    let sel_for_top_edit = sel_room.clone();
    let sel_for_top_del = sel_room.clone();
    let properties_add = properties.clone();
    let properties_rt = properties.clone();
    let properties_fl = properties.clone();
    let rt_list_view = room_types.clone();
    let rt_for_add = room_types.clone();
    let rt_for_edit = room_types.clone();
    let fl_for_add = floors.clone();
    let fl_for_edit = floors.clone();
    let fl_for_filter = floors.clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "bed", size: 28, color: "#1a56db" }
                div {
                    h1 { class: "pms-page-title", "Room Management" }
                    p { class: "pms-page-sub", "Manage rooms, room types, floor plans, operational status and housekeeping." }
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
                        filter_floor.set(String::new());
                        filter_type.set(String::new());
                        page_num.set(1);
                        ctx.refresh();
                    },
                    option { value: "", "All Properties" }
                    for pr in properties { option { value: "{pr.id}", "{pr.name}" } }
                }
            }
        }

        // Sub-tabs + Context-Aware Top Action Buttons
        div { class: "pms-subtabs-row",
            div { class: "pms-subtabs",
                for (k, lbl) in [
                    ("list", "Room List"),
                    ("types", "Room Types"),
                    ("plan", "Room Plan (Floor)"),
                    ("status", "Room Status"),
                ] {
                    button {
                        class: if cur_sub == k { "pms-subtab active" } else { "pms-subtab" },
                        onclick: move |_| {
                            subtab.set(k.to_owned());
                            ctx.sub_tab.set(k.to_owned());
                        },
                        "{lbl}"
                    }
                }
            }
            div { class: "pms-row",
                if cur_sub == "types" {
                    button { class: "pms-btn pms-btn-primary", onclick: move |_| open_new_rt(), "+ Add Room Type" }
                } else if cur_sub == "plan" {
                    button { class: "pms-btn pms-btn-primary", onclick: move |_| open_add_floor(), "+ Add Floor" }
                    button { class: "pms-btn", onclick: move |_| open_add_room(), "+ Add Room" }
                } else {
                    button { class: "pms-btn pms-btn-primary", onclick: move |_| open_add_room(), "+ Add Room" }
                    button {
                        class: "pms-btn",
                        disabled: sel_for_top_edit.is_none(),
                        onclick: move |_| {
                            if let Some(rm) = sel_for_top_edit.clone() {
                                open_edit_room(rm);
                            }
                        },
                        "Edit"
                    }
                    button {
                        class: "pms-btn pms-btn-danger",
                        disabled: sel_for_top_del.is_none(),
                        onclick: move |_| {
                            if let Some(rm) = sel_for_top_del.clone() {
                                delete_target.set(Some(rm));
                            }
                        },
                        "Delete"
                    }
                }
            }
        }

        div { class: "pms-split-right",
            div { style: "display:flex; flex-direction:column; gap:10px; min-width:0;",
                // Filter Bar (shown for Room List, Room Plan, Room Status)
                if cur_sub != "types" {
                    div { class: "pms-filterbar",
                        span { class: "pms-filter-lbl", "Floor :" }
                        select { class: "pms-select", value: "{ff}", onchange: move |e| { filter_floor.set(e.value()); page_num.set(1); },
                            option { value: "", "All Floors" }
                            for fl in fl_for_filter {
                                option { value: "{fl.id}", "{fl.label}" }
                            }
                            option { value: "__none__", "Unassigned" }
                        }
                        span { class: "pms-filter-lbl", "Room Type :" }
                        select { class: "pms-select", value: "{ft}", onchange: move |e| { filter_type.set(e.value()); page_num.set(1); },
                            option { value: "", "All Room Types" }
                            for rt in room_types.clone() { option { value: "{rt.id}", "{rt.name}" } }
                        }
                        span { class: "pms-filter-lbl", "Status :" }
                        select { class: "pms-select", value: "{fs}", onchange: move |e| { filter_status.set(e.value()); page_num.set(1); },
                            option { value: "", "All Status" }
                            for st in STATUS_OPTS {
                                {
                                    let (_, lbl) = room_pill(st);
                                    rsx! { option { value: "{st}", "{lbl}" } }
                                }
                            }
                        }
                        input {
                            class: "pms-input",
                            style: "flex:1; min-width:160px;",
                            placeholder: "Search room number, name, floor...",
                            value: "{search}",
                            oninput: move |e| { search.set(e.value()); page_num.set(1); },
                        }
                    }
                }

                // ====== TAB 2: ROOM TYPES (FULL CRUD) ======
                if cur_sub == "types" {
                    div { class: "pms-card",
                        div { class: "pms-card-head",
                            h3 { class: "pms-card-title",
                                PmsIcon { name: "tag", size: 15, color: "#6d28d9" }
                                "Room Types ({rt_list_view.len()})"
                            }
                            span { style: "font-size:11px; color:#64748b;", "Use '+ Add Room Type' above to add new categories" }
                        }
                        div { class: "pms-table-wrap",
                            if rt_list_view.is_empty() {
                                div { class: "pms-empty", "No room types configured yet. Click '+ New Room Type' to start." }
                            } else {
                                table { class: "pms-table",
                                    thead {
                                        tr {
                                            th { "Code" }
                                            th { "Room Type" }
                                            th { "Capacity" }
                                            th { "Base Rate" }
                                            th { "Rooms" }
                                            th { "Description" }
                                            th { "Actions" }
                                        }
                                    }
                                    tbody {
                                        for rt in rt_list_view {
                                            {
                                                let rate_s = format_minor(rt.base_rate_minor, "RM", 2);
                                                let cap_s = format!("{}A / {}C", rt.max_adults, rt.max_children);
                                                let desc_s = rt.description.clone().unwrap_or_else(|| "-".to_owned());
                                                let rt_ed = rt.clone();
                                                let rt_del = rt.clone();
                                                let prop_nm = properties_rt
                                                    .iter()
                                                    .find(|p| p.id == rt.property_id)
                                                    .map_or_else(|| "-".to_owned(), |p| p.code.clone());
                                                rsx! {
                                                    tr { key: "{rt.id}",
                                                        td { class: "mono", strong { "{rt.code}" } }
                                                        td {
                                                            strong { "{rt.name}" }
                                                            div { style: "font-size:10.5px; color:#64748b;", "{prop_nm}" }
                                                        }
                                                        td { "{cap_s}" }
                                                        td { class: "mono", strong { "{rate_s}" } }
                                                        td { span { class: "pms-badge c-blue", "{rt.rooms_count}" } }
                                                        td { style: "font-size:11.5px; color:#475569;", "{desc_s}" }
                                                        td {
                                                            div { class: "pms-row", style: "gap:4px;",
                                                                button {
                                                                    class: "pms-btn",
                                                                    style: "height:25px; padding:0 8px; font-size:11px;",
                                                                    onclick: move |_| open_edit_rt(rt_ed.clone()),
                                                                    "Edit"
                                                                }
                                                                button {
                                                                    class: "pms-btn pms-btn-danger",
                                                                    style: "height:25px; padding:0 8px; font-size:11px;",
                                                                    onclick: move |_| delete_rt_target.set(Some(rt_del.clone())),
                                                                    "Delete"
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

                // ====== TAB 3: ROOM PLAN (FLOOR GROUPED) ======
                } else if cur_sub == "plan" {
                    div { style: "display:flex; flex-direction:column; gap:10px;",
                        if floors.is_empty() {
                            div { class: "pms-alert c-blue",
                                span { "Tip: Click '+ Add Floor' above to create floors (e.g. Level 1, Level 2), then select any room and click Edit to assign it." }
                            }
                        }
                        for fl in floors.iter() {
                            {
                                let fl_rooms: Vec<_> = filtered
                                    .iter()
                                    .filter(|rm| rm.floor_id.as_deref() == Some(fl.id.as_str()))
                                    .cloned()
                                    .collect();
                                let fl_del = fl.clone();
                                let fl_title = format!("{} ({} room(s))", fl.label, fl_rooms.len());
                                rsx! {
                                    div { key: "{fl.id}", class: "pms-card",
                                        div { class: "pms-card-head",
                                            h3 { class: "pms-card-title",
                                                PmsIcon { name: "hotel", size: 15, color: "#0f766e" }
                                                "{fl_title}"
                                            }
                                            button {
                                                class: "pms-btn pms-btn-danger",
                                                style: "height:24px; padding:0 8px; font-size:11px;",
                                                onclick: move |_| delete_fl_target.set(Some(fl_del.clone())),
                                                "Remove Floor"
                                            }
                                        }
                                        if fl_rooms.is_empty() {
                                            div { class: "pms-empty", style: "padding:12px;", "No rooms assigned to this floor yet. Select a room and click 'Edit Details' to assign." }
                                        } else {
                                            div { class: "pms-floor-grid",
                                                for rm in fl_rooms {
                                                    {
                                                        let (cls, lbl) = room_pill(&rm.operational_status);
                                                        let rid = rm.id.clone();
                                                        let is_sel = sel_room.as_ref().is_some_and(|s| s.id == rm.id);
                                                        let border_extra = if is_sel { "outline:2px solid #1a56db; outline-offset:-1px;" } else { "" };
                                                        let guest_s = reservations
                                                            .iter()
                                                            .find(|r| r.room_id == rm.id && r.segment_status == "checked_in")
                                                            .map(|r| r.guest_name.clone())
                                                            .unwrap_or_else(|| rm.room_type_name.clone());
                                                        rsx! {
                                                            button {
                                                                class: "pms-floor-tile {cls}",
                                                                style: "{border_extra}",
                                                                onclick: move |_| selected_id.set(rid.clone()),
                                                                strong { "Room {rm.room_number}" }
                                                                div { style: "font-size:10px; opacity:0.9;", "{guest_s}" }
                                                                span { style: "font-size:10px; font-weight:700;", "{lbl}" }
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

                        // Unassigned floor section
                        {
                            let unassigned: Vec<_> = filtered
                                .iter()
                                .filter(|rm| rm.floor_id.is_none())
                                .cloned()
                                .collect();
                            rsx! {
                                if !unassigned.is_empty() {
                                    div { class: "pms-card",
                                        div { class: "pms-card-head",
                                            h3 { class: "pms-card-title",
                                                PmsIcon { name: "bed", size: 15, color: "#475569" }
                                                "Unassigned Rooms ({unassigned.len()})"
                                            }
                                            span { style: "font-size:11px; color:#64748b;", "Click a room → Edit Details to assign a floor" }
                                        }
                                        div { class: "pms-floor-grid",
                                            for rm in unassigned {
                                                {
                                                    let (cls, lbl) = room_pill(&rm.operational_status);
                                                    let rid = rm.id.clone();
                                                    let is_sel = sel_room.as_ref().is_some_and(|s| s.id == rm.id);
                                                    let border_extra = if is_sel { "outline:2px solid #1a56db; outline-offset:-1px;" } else { "" };
                                                    let guest_s = reservations
                                                        .iter()
                                                        .find(|r| r.room_id == rm.id && r.segment_status == "checked_in")
                                                        .map(|r| r.guest_name.clone())
                                                        .unwrap_or_else(|| rm.room_type_name.clone());
                                                    rsx! {
                                                        button {
                                                            class: "pms-floor-tile {cls}",
                                                            style: "{border_extra}",
                                                            onclick: move |_| selected_id.set(rid.clone()),
                                                            strong { "Room {rm.room_number}" }
                                                            div { style: "font-size:10px; opacity:0.9;", "{guest_s}" }
                                                            span { style: "font-size:10px; font-weight:700;", "{lbl}" }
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

                // ====== TAB 4: ROOM STATUS (LIVE OPERATIONAL + HOUSEKEEPING BOARD) ======
                } else if cur_sub == "status" {
                    div { style: "display:flex; flex-direction:column; gap:10px;",
                        // Quick Status Filter Pills with live counts
                        div { class: "pms-row", style: "gap:6px;",
                            button {
                                class: if fs.is_empty() { "pms-subtab active" } else { "pms-subtab" },
                                onclick: move |_| filter_status.set(String::new()),
                                "All ({cnt_total})"
                            }
                            for st in STATUS_OPTS {
                                {
                                    let (_, lbl) = room_pill(st);
                                    let c = rooms.iter().filter(|r| r.operational_status == st).count();
                                    let pill_lbl = format!("{lbl} ({c})");
                                    rsx! {
                                        button {
                                            class: if fs == st { "pms-subtab active" } else { "pms-subtab" },
                                            onclick: move |_| filter_status.set(st.to_owned()),
                                            "{pill_lbl}"
                                        }
                                    }
                                }
                            }
                        }

                        div { class: "pms-table-wrap",
                            table { class: "pms-table",
                                thead {
                                    tr {
                                        th { "Room" }
                                        th { "Floor" }
                                        th { "Type" }
                                        th { "Operational Status" }
                                        th { "Housekeeping" }
                                        th { "Quick Actions" }
                                    }
                                }
                                tbody {
                                    if filtered.is_empty() {
                                        tr { td { colspan: "6", class: "pms-empty", "No rooms match this status filter." } }
                                    } else {
                                        for rm in filtered.clone() {
                                            {
                                                let rid_sel = rm.id.clone();
                                                let rid_op = rm.id.clone();
                                                let rid_hk = rm.id.clone();
                                                let rid_ready = rm.id.clone();
                                                let op_val = rm.operational_status.clone();
                                                let hk_val = rm.housekeeping_state.clone();
                                                let hk_cls = hk_pill_cls(&hk_val);
                                                let hk_lbl = hk_label(&hk_val);
                                                let fl_lbl = rm.floor_label.clone().unwrap_or_else(|| "-".to_owned());
                                                let is_sel = sel_room.as_ref().is_some_and(|s| s.id == rm.id);
                                                rsx! {
                                                    tr {
                                                        key: "{rm.id}",
                                                        class: if is_sel { "selected" } else { "" },
                                                        onclick: move |_| selected_id.set(rid_sel.clone()),
                                                        td { class: "mono", strong { "{rm.room_number}" } }
                                                        td { "{fl_lbl}" }
                                                        td { "{rm.room_type_name}" }
                                                        td {
                                                            select {
                                                                class: "pms-select",
                                                                style: "height:26px;",
                                                                value: "{op_val}",
                                                                onchange: move |e| {
                                                                    if let Some(tok) = ctx.token_opt() {
                                                                        match ctx.svc().update_room_status(&tok, &rid_op, &e.value()) {
                                                                            Ok(()) => { ctx.refresh(); ctx.notify("success", "Operational status updated."); }
                                                                            Err(err) => ctx.notify("error", err.to_string()),
                                                                        }
                                                                    }
                                                                },
                                                                for s in STATUS_OPTS {
                                                                    {
                                                                        let (_, lbl) = room_pill(s);
                                                                        rsx! { option { value: "{s}", "{lbl}" } }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        td {
                                                            div { class: "pms-row", style: "gap:5px;",
                                                                span { class: "pms-badge {hk_cls}", "{hk_lbl}" }
                                                                select {
                                                                    class: "pms-select",
                                                                    style: "height:26px;",
                                                                    value: "{hk_val}",
                                                                    onchange: move |e| {
                                                                        if let Some(tok) = ctx.token_opt() {
                                                                            match ctx.svc().update_room_housekeeping_state(&tok, &rid_hk, &e.value()) {
                                                                                Ok(()) => { ctx.refresh(); ctx.notify("success", "Housekeeping state updated."); }
                                                                                Err(err) => ctx.notify("error", err.to_string()),
                                                                            }
                                                                        }
                                                                    },
                                                                    for hs in HK_OPTS {
                                                                        option { value: "{hs}", "{hk_label(hs)}" }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                        td {
                                                            div { class: "pms-row", style: "gap:4px;",
                                                                button {
                                                                    class: "pms-btn pms-btn-green",
                                                                    style: "height:24px; padding:0 8px; font-size:11px;",
                                                                    onclick: move |e| {
                                                                        e.stop_propagation();
                                                                        if let Some(tok) = ctx.token_opt() {
                                                                            let r1 = ctx.svc().update_room_status(&tok, &rid_ready, "available");
                                                                            let r2 = ctx.svc().update_room_housekeeping_state(&tok, &rid_ready, "ready");
                                                                            if r1.is_ok() && r2.is_ok() {
                                                                                ctx.refresh();
                                                                                ctx.notify("success", "Room marked Available & Ready.");
                                                                            } else {
                                                                                ctx.notify("error", "Failed to update room status.");
                                                                            }
                                                                        }
                                                                    },
                                                                    "Mark Ready"
                                                                }
                                                                button {
                                                                    class: "pms-btn",
                                                                    style: "height:24px; padding:0 8px; font-size:11px;",
                                                                    onclick: move |e| {
                                                                        e.stop_propagation();
                                                                        ctx.open_page(Page::Maintenance);
                                                                    },
                                                                    "Maint."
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

                // ====== TAB 1: ROOM LIST (PAGINATED TABLE) ======
                } else {
                    div { class: "pms-table-wrap",
                        table { class: "pms-table",
                            thead {
                                tr {
                                    th { "No." }
                                    th { "Room No." }
                                    th { "Floor" }
                                    th { "Room Type" }
                                    th { "Rate" }
                                    th { "Status" }
                                    th { "Current Guest / Reservation" }
                                }
                            }
                            tbody {
                                if page_rows.is_empty() {
                                    tr { td { colspan: "7", class: "pms-empty", "No rooms yet. Click '+ Add Room' to add your first room." } }
                                } else {
                                    for (i, rm) in page_rows.iter().enumerate() {
                                        {
                                            let rid = rm.id.clone();
                                            let is_sel = sel_room.as_ref().is_some_and(|s| s.id == rm.id);
                                            let fl_lbl = rm.floor_label.clone().unwrap_or_else(|| "-".to_owned());
                                            let guest_info = reservations
                                                .iter()
                                                .find(|r| r.room_id == rm.id && (r.segment_status == "checked_in" || r.segment_status == "active"))
                                                .map(|r| format!("{} ({})", r.guest_name, r.check_out_date))
                                                .unwrap_or_else(|| "-".to_owned());
                                            let rate_s = format_minor(rm.effective_rate_minor, "RM", 2);
                                            rsx! {
                                                tr { class: if is_sel { "selected" } else { "" }, onclick: move |_| selected_id.set(rid.clone()),
                                                    td { "{start_idx + i + 1}" }
                                                    td { class: "mono", strong { "{rm.room_number}" } }
                                                    td { "{fl_lbl}" }
                                                    td { "{rm.room_type_name}" }
                                                    td { class: "mono", "{rate_s}" }
                                                    td { RoomBadge { status: rm.operational_status.clone() } }
                                                    td { "{guest_info}" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "pms-pager",
                        {
                            let showing_start = if filtered.is_empty() { 0 } else { start_idx + 1 };
                            let showing_lbl = format!("Showing {showing_start} – {end_idx} of {} rooms", filtered.len());
                            rsx! { span { "{showing_lbl}" } }
                        }
                        div { class: "pms-row", style: "gap:4px;",
                            button { class: "pms-page-btn", onclick: move |_| page_num.set(1), "«" }
                            button { class: "pms-page-btn", onclick: move |_| page_num.set(cur_page.saturating_sub(1).max(1)), "‹" }
                            for p in 1..=total_pages {
                                button { class: if p == cur_page { "pms-page-btn active" } else { "pms-page-btn" }, onclick: move |_| page_num.set(p), "{p}" }
                            }
                            button { class: "pms-page-btn", onclick: move |_| page_num.set((cur_page + 1).min(total_pages)), "›" }
                            button { class: "pms-page-btn", onclick: move |_| page_num.set(total_pages), "»" }
                        }
                        div { class: "pms-row", style: "gap:6px;",
                            span { "Rows per page :" }
                            select { class: "pms-select", style: "height:26px;", value: "{pp}", onchange: move |e| { per_page.set(e.value().parse().unwrap_or(10)); page_num.set(1); },
                                option { value: "10", "10" }
                                option { value: "25", "25" }
                                option { value: "50", "50" }
                            }
                        }
                    }
                }
            }

            // Right Summary + Room Details Panel (exact Screenshot 2 layout!)
            div { style: "display:flex; flex-direction:column; gap:10px; min-width:0;",
                div { class: "pms-card",
                    div { class: "pms-card-head", h3 { class: "pms-card-title", PmsIcon { name: "bed", size: 14, color: "#1a56db" } "Room Summary" } }
                    div { class: "pms-summary-6",
                        div { class: "pms-summary-tile c-blue", strong { "{cnt_total}" } span { "Total Rooms" } }
                        div { class: "pms-summary-tile c-green", strong { "{cnt_occ}" } span { "Occupied" } }
                        div { class: "pms-summary-tile c-sky", strong { "{cnt_avail}" } span { "Available" } }
                        div { class: "pms-summary-tile c-purple", strong { "{cnt_res}" } span { "Reserved" } }
                        div { class: "pms-summary-tile c-yellow", strong { "{cnt_clean}" } span { "Cleaning" } }
                        div { class: "pms-summary-tile c-red", strong { "{cnt_maint}" } span { "Maintenance" } }
                    }
                }

                div { class: "pms-card",
                    div { class: "pms-card-head", h3 { class: "pms-card-title", PmsIcon { name: "hotel", size: 14, color: "#1a56db" } "Room Details" } }
                    if let Some(rm) = sel_room {
                        {
                            let rm_ed = rm.clone();
                            let rm_hist = rm.clone();
                            let rm_st = rm.id.clone();
                            let st_val = rm.operational_status.clone();
                            let fl_lbl = rm.floor_label.clone().unwrap_or_else(|| "Unassigned".to_owned());
                            let hk_lbl = hk_label(&rm.housekeeping_state);
                            let rate_s = format_minor(rm.effective_rate_minor, "RM", 2);
                            rsx! {
                                div { class: "pms-room-preview", PmsIcon { name: "bed", size: 42, color: "#1d4ed8" } }
                                div { style: "display:flex; align-items:center; justify-content:space-between; gap:6px;",
                                    strong { style: "font-size:15px;", "Room {rm.room_number}" }
                                    RoomBadge { status: st_val.clone() }
                                }
                                div { class: "pms-kv", span { "Floor" } strong { "{fl_lbl}" } }
                                div { class: "pms-kv", span { "Room Type" } strong { "{rm.room_type_name}" } }
                                div { class: "pms-kv", span { "Property" } strong { "{rm.property_name}" } }
                                div { class: "pms-kv", span { "Housekeeping" } strong { "{hk_lbl}" } }
                                if let Some(ref bt) = rm.bed_type {
                                    div { class: "pms-kv", span { "Bed Type" } strong { "{bt} ({rm.bed_count})" } }
                                }
                                if let Some(ref vw) = rm.view_type {
                                    div { class: "pms-kv", span { "View" } strong { "{vw}" } }
                                }
                                if let Some(sqm) = rm.room_size_sqm {
                                    div { class: "pms-kv", span { "Size" } strong { "{sqm} m²" } }
                                }
                                div { class: "pms-kv", span { "Smoking" } strong { "{smoking_label(&rm.smoking_policy)}" } }
                                div { class: "pms-kv", span { "Rate" } strong { class: "mono", "{rate_s} / night" } }
                                div { class: "pms-field",
                                    label { "Quick Status Change" }
                                    select {
                                        class: "pms-select",
                                        value: "{st_val}",
                                        onchange: move |e| {
                                            if let Some(tok) = ctx.token_opt() {
                                                match ctx.svc().update_room_status(&tok, &rm_st, &e.value()) {
                                                    Ok(()) => { ctx.refresh(); ctx.notify("success", "Room status updated."); }
                                                    Err(err) => ctx.notify("error", err.to_string()),
                                                }
                                            }
                                        },
                                        for s in STATUS_OPTS {
                                            {
                                                let (_, lbl) = room_pill(s);
                                                rsx! { option { value: "{s}", "{lbl}" } }
                                            }
                                        }
                                    }
                                }
                                div { class: "pms-qa-grid-3",
                                    button {
                                        class: "pms-qa-tile pms-qa-tile-sm",
                                        onclick: move |_| open_edit_room(rm_ed.clone()),
                                        "Edit"
                                    }
                                    button {
                                        class: "pms-qa-tile pms-qa-tile-sm",
                                        onclick: move |_| history_target.set(Some(rm_hist.clone())),
                                        "History"
                                    }
                                    button {
                                        class: "pms-qa-tile pms-qa-tile-sm",
                                        onclick: move |_| ctx.open_page(Page::Maintenance),
                                        "Maint."
                                    }
                                }
                            }
                        }
                    } else {
                        div { class: "pms-empty", "Select a room to view details." }
                    }
                }
            }
        }

        // ====== MODAL: ADD ROOM ======
        if *show_add_room.read() {
            {
                let cur_p = add_prop_id.read().clone();
                let cur_rt = add_type_id.read().clone();
                let cur_fl = add_floor_id.read().clone();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", onsubmit: submit_add_room,
                            div { class: "pms-card-head",
                                h2 { class: "pms-card-title", style: "font-size:15px;", "Add Room" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_add_room.set(false), "Close" }
                            }
                            div { class: "pms-field", label { "Property" }
                                select { class: "pms-select", value: "{cur_p}", onchange: move |e| {
                                    let pval = e.value();
                                    add_prop_id.set(pval.clone());
                                    let first_rt = ctx.room_types.read().iter().find(|rt| rt.property_id == pval).map(|rt| rt.id.clone()).unwrap_or_default();
                                    add_type_id.set(first_rt);
                                    add_floor_id.set(String::new());
                                },
                                    for p in properties_add.iter() { option { value: "{p.id}", "{p.name}" } }
                                }
                            }
                            div { class: "pms-form-grid",
                                div { class: "pms-field", label { "Room Number *" } input { class: "pms-input mono", placeholder: "101", value: "{add_no}", oninput: move |e| add_no.set(e.value()), required: true } }
                                div { class: "pms-field", label { "Display Name (optional)" } input { class: "pms-input", placeholder: "Deluxe Sea View", value: "{add_display}", oninput: move |e| add_display.set(e.value()) } }
                            }
                            div { class: "pms-form-grid",
                                div { class: "pms-field", label { "Room Type *" }
                                    select { class: "pms-select", value: "{cur_rt}", onchange: move |e| add_type_id.set(e.value()), required: true,
                                        for rt in rt_for_add.iter().filter(|rt| cur_p.is_empty() || rt.property_id == cur_p) {
                                            option { value: "{rt.id}", "{rt.name}" }
                                        }
                                    }
                                }
                                div { class: "pms-field", label { "Floor (optional)" }
                                    select { class: "pms-select", value: "{cur_fl}", onchange: move |e| add_floor_id.set(e.value()),
                                        option { value: "", "Unassigned" }
                                        for fl in fl_for_add.iter().filter(|fl| cur_p.is_empty() || fl.property_id == cur_p) {
                                            option { value: "{fl.id}", "{fl.label}" }
                                        }
                                    }
                                }
                            }
                            div { class: "pms-field", label { "Rate Override (RM, leave blank to use Room Type rate)" } input { class: "pms-input mono", placeholder: "Optional e.g. 220.00", value: "{add_rate}", oninput: move |e| add_rate.set(e.value()) } }
                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_add_room.set(false), "Cancel" }
                                button { class: "pms-btn pms-btn-primary", r#type: "submit", "Save Room" }
                            }
                        }
                    }
                }
            }
        }

        // ====== MODAL: EDIT ROOM ======
        if let Some(erm) = editing_room.read().clone() {
            {
                let cur_fl = edit_floor_id.read().clone();
                let cur_bt = edit_bed_type.read().clone();
                let cur_smk = edit_smoking.read().clone();
                let cur_vw = edit_view.read().clone();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", style: "max-width:620px; width:95vw;", onsubmit: submit_edit_room,
                            div { class: "pms-card-head",
                                h2 { class: "pms-card-title", style: "font-size:15px;", "Edit Room {erm.room_number}" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| editing_room.set(None), "Close" }
                            }

                            div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em;", "Basic Information" }
                            div { class: "pms-form-grid", style: "grid-template-columns:repeat(2, minmax(0, 1fr));",
                                div { class: "pms-field", label { "Room Number *" } input { class: "pms-input mono", value: "{edit_no}", oninput: move |e| edit_no.set(e.value()), required: true } }
                                div { class: "pms-field", label { "Display Name" } input { class: "pms-input", value: "{edit_display}", oninput: move |e| edit_display.set(e.value()), placeholder: "e.g. Pool Villa 01" } }
                                div { class: "pms-field", label { "Room Type" }
                                    select { class: "pms-select", value: "{edit_type_id}", onchange: move |e| edit_type_id.set(e.value()),
                                        for rt in rt_for_edit.iter().filter(|rt| rt.property_id == erm.property_id) {
                                            option { value: "{rt.id}", "{rt.name}" }
                                        }
                                    }
                                }
                                div { class: "pms-field", label { "Floor" }
                                    select { class: "pms-select", value: "{cur_fl}", onchange: move |e| edit_floor_id.set(e.value()),
                                        option { value: "", "Unassigned" }
                                        for fl in fl_for_edit.iter().filter(|fl| fl.property_id == erm.property_id) {
                                            option { value: "{fl.id}", "{fl.label}" }
                                        }
                                    }
                                }
                                div { class: "pms-field", label { "Rate per Night (RM)" } input { class: "pms-input mono", value: "{edit_rate}", oninput: move |e| edit_rate.set(e.value()) } }
                                div { class: "pms-field", label { "Max Guests (Optional)" } input { class: "pms-input mono", r#type: "number", min: "1", value: "{edit_capacity}", oninput: move |e| edit_capacity.set(e.value()), placeholder: "Use room type default" } }
                            }

                            div { style: "font-size:11px; font-weight:800; color:#1d4ed8; text-transform:uppercase; letter-spacing:.04em; margin-top:2px;", "Bed & Room Details" }
                            div { class: "pms-form-grid", style: "grid-template-columns:1.5fr 0.7fr 0.8fr;",
                                div { class: "pms-field", label { "Bed Type" }
                                    select { class: "pms-select", value: "{cur_bt}", onchange: move |e| edit_bed_type.set(e.value()),
                                        option { value: "", "Not specified" }
                                        option { value: "Single Bed", "Single Bed" }
                                        option { value: "Twin (2 Single)", "Twin (2 Single)" }
                                        option { value: "Queen Bed", "Queen Bed" }
                                        option { value: "King Bed", "King Bed" }
                                        option { value: "Super King Bed", "Super King Bed" }
                                        option { value: "Bunk Bed", "Bunk Bed" }
                                        option { value: "1 King + 1 Single", "1 King + 1 Single" }
                                        option { value: "1 Queen + 2 Single", "1 Queen + 2 Single" }
                                        option { value: "2 Queen Beds", "2 Queen Beds" }
                                        option { value: "2 King Beds", "2 King Beds" }
                                        option { value: "Family Mix", "Family Mix" }
                                        option { value: "Dormitory", "Dormitory" }
                                    }
                                }
                                div { class: "pms-field", label { "No. of Beds" } input { class: "pms-input mono", r#type: "number", min: "1", value: "{edit_bed_count}", oninput: move |e| edit_bed_count.set(e.value()) } }
                                div { class: "pms-field", label { "Size (m²)" } input { class: "pms-input mono", r#type: "number", min: "1", value: "{edit_size_sqm}", oninput: move |e| edit_size_sqm.set(e.value()), placeholder: "e.g. 32" } }
                            }
                            div { class: "pms-form-grid", style: "grid-template-columns:repeat(2, minmax(0, 1fr));",
                                div { class: "pms-field", label { "Room View" }
                                    select { class: "pms-select", value: "{cur_vw}", onchange: move |e| edit_view.set(e.value()),
                                        option { value: "", "Not specified" }
                                        option { value: "City View", "City View" }
                                        option { value: "Sea View", "Sea View" }
                                        option { value: "Pool View", "Pool View" }
                                        option { value: "Garden View", "Garden View" }
                                        option { value: "Mountain View", "Mountain View" }
                                        option { value: "Courtyard View", "Courtyard View" }
                                        option { value: "No Window", "No Window" }
                                    }
                                }
                                div { class: "pms-field", label { "Smoking Policy" }
                                    select { class: "pms-select", value: "{cur_smk}", onchange: move |e| edit_smoking.set(e.value()),
                                        option { value: "non_smoking", "Non-Smoking" }
                                        option { value: "smoking", "Smoking Allowed" }
                                        option { value: "outdoor_only", "Balcony / Outdoor Only" }
                                    }
                                }
                            }

                            div { class: "pms-field",
                                label { "Amenities & Features" }
                                input { class: "pms-input", value: "{edit_amenities}", oninput: move |e| edit_amenities.set(e.value()), placeholder: "e.g. Wi-Fi, Air-Cond, TV, Mini Fridge, Balcony" }
                            }
                            div { class: "pms-row", style: "gap:5px;",
                                for item in ["Wi-Fi", "Air-Cond", "TV", "Hot Shower", "Bathtub", "Mini Fridge", "Balcony", "Kettle", "Hair Dryer", "Iron", "Safe Box", "Private Pool", "Kitchenette"] {
                                    {
                                        let item_s = item.to_owned();
                                        rsx! {
                                            button {
                                                class: "pms-chip",
                                                r#type: "button",
                                                onclick: move |_| {
                                                    let cur = edit_amenities.read().clone();
                                                    if cur.trim().is_empty() {
                                                        edit_amenities.set(item_s.clone());
                                                    } else if !cur.to_ascii_lowercase().contains(&item_s.to_ascii_lowercase()) {
                                                        edit_amenities.set(format!("{cur}, {item_s}"));
                                                    }
                                                },
                                                "+ {item}"
                                            }
                                        }
                                    }
                                }
                            }
                            div { class: "pms-field",
                                label { "Room Notes / Description" }
                                input { class: "pms-input", value: "{edit_desc}", oninput: move |e| edit_desc.set(e.value()), placeholder: "Optional notes (e.g. connecting door, wheelchair access)" }
                            }

                            div { class: "pms-row", style: "justify-content:flex-end; margin-top:4px;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| editing_room.set(None), "Cancel" }
                                button { class: "pms-btn pms-btn-primary", r#type: "submit", "Save Changes" }
                            }
                        }
                    }
                }
            }
        }

        // ====== MODAL: DELETE ROOM CONFIRM ======
        if let Some(rm) = delete_target.read().clone() {
            div { class: "pms-dialog-backdrop",
                div { class: "pms-dialog",
                    h3 { class: "pms-card-title", "Delete Room {rm.room_number}?" }
                    div { class: "pms-alert c-red",
                        "Room {rm.room_number} will be deactivated. Deletion is blocked automatically if active or checked-in reservations exist."
                    }
                    div { class: "pms-row", style: "justify-content:flex-end;",
                        button { class: "pms-btn", onclick: move |_| delete_target.set(None), "Cancel" }
                        button { class: "pms-btn pms-btn-danger", onclick: confirm_delete_room, "Confirm Delete" }
                    }
                }
            }
        }

        // ====== MODAL: ROOM BOOKING HISTORY ======
        if let Some(rm) = history_target.read().clone() {
            {
                let room_hist: Vec<_> = reservations
                    .iter()
                    .filter(|r| r.room_id == rm.id)
                    .cloned()
                    .collect();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog", style: "max-width:640px;",
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title", "Booking History — Room {rm.room_number}" }
                                button { class: "pms-btn", onclick: move |_| history_target.set(None), "Close" }
                            }
                            if room_hist.is_empty() {
                                div { class: "pms-empty", "No reservations recorded for this room yet." }
                            } else {
                                div { class: "pms-table-wrap",
                                    table { class: "pms-table",
                                        thead { tr { th { "Reservation" } th { "Guest" } th { "Check-in" } th { "Check-out" } th { "Status" } } }
                                        tbody {
                                            for h in room_hist {
                                                tr { key: "{h.segment_id}",
                                                    td { class: "mono", "{h.reservation_no}" }
                                                    td { strong { "{h.guest_name}" } }
                                                    td { class: "mono", "{h.check_in_date}" }
                                                    td { class: "mono", "{h.check_out_date}" }
                                                    td { BookingBadge { status: h.status } }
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

        // ====== MODAL: ADD / EDIT ROOM TYPE ======
        if *show_rt_modal.read() {
            {
                let is_ed = editing_rt_id.read().is_some();
                let title = if is_ed { "Edit Room Type" } else { "New Room Type" };
                let cur_p = rt_prop_id.read().clone();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", onsubmit: submit_rt,
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title", "{title}" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_rt_modal.set(false), "Close" }
                            }
                            if !is_ed {
                                div { class: "pms-field", label { "Property" }
                                    select { class: "pms-select", value: "{cur_p}", onchange: move |e| rt_prop_id.set(e.value()),
                                        for p in properties_rt.iter() { option { value: "{p.id}", "{p.name}" } }
                                    }
                                }
                            }
                            div { class: "pms-form-grid",
                                div { class: "pms-field", label { "Code *" } input { class: "pms-input mono", placeholder: "DLX", value: "{rt_code}", oninput: move |e| rt_code.set(e.value()), required: true } }
                                div { class: "pms-field", label { "Room Type Name *" } input { class: "pms-input", placeholder: "Deluxe King", value: "{rt_name}", oninput: move |e| rt_name.set(e.value()), required: true } }
                            }
                            div { class: "pms-form-grid",
                                div { class: "pms-field", label { "Max Adults" } input { class: "pms-input mono", r#type: "number", min: "1", value: "{rt_adults}", oninput: move |e| rt_adults.set(e.value()), required: true } }
                                div { class: "pms-field", label { "Max Children" } input { class: "pms-input mono", r#type: "number", min: "0", value: "{rt_children}", oninput: move |e| rt_children.set(e.value()), required: true } }
                                div { class: "pms-field", label { "Base Rate (RM)" } input { class: "pms-input mono", placeholder: "180.00", value: "{rt_rate}", oninput: move |e| rt_rate.set(e.value()), required: true } }
                            }
                            div { class: "pms-field", label { "Description / Bed Type" } input { class: "pms-input", placeholder: "e.g. 1 King Bed, WiFi, Balcony", value: "{rt_desc}", oninput: move |e| rt_desc.set(e.value()) } }
                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_rt_modal.set(false), "Cancel" }
                                button { class: "pms-btn pms-btn-primary", r#type: "submit", "Save Room Type" }
                            }
                        }
                    }
                }
            }
        }

        // ====== MODAL: DELETE ROOM TYPE CONFIRM ======
        if let Some(rt) = delete_rt_target.read().clone() {
            div { class: "pms-dialog-backdrop",
                div { class: "pms-dialog",
                    h3 { class: "pms-card-title", "Delete Room Type '{rt.name}'?" }
                    div { class: "pms-alert c-red",
                        "Deletion is blocked automatically if active rooms still use this room type."
                    }
                    div { class: "pms-row", style: "justify-content:flex-end;",
                        button { class: "pms-btn", onclick: move |_| delete_rt_target.set(None), "Cancel" }
                        button { class: "pms-btn pms-btn-danger", onclick: confirm_delete_rt, "Confirm Delete" }
                    }
                }
            }
        }

        // ====== MODAL: ADD FLOOR ======
        if *show_floor_modal.read() {
            {
                let cur_p = fl_prop_id.read().clone();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        form { class: "pms-dialog", onsubmit: submit_floor,
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title", "Add Floor" }
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_floor_modal.set(false), "Close" }
                            }
                            div { class: "pms-field", label { "Property" }
                                select { class: "pms-select", value: "{cur_p}", onchange: move |e| fl_prop_id.set(e.value()),
                                    for p in properties_fl.iter() { option { value: "{p.id}", "{p.name}" } }
                                }
                            }
                            div { class: "pms-form-grid",
                                div { class: "pms-field", label { "Floor Number (0=Ground, 1=L1...)" } input { class: "pms-input mono", r#type: "number", value: "{fl_number}", oninput: move |e| fl_number.set(e.value()), required: true } }
                                div { class: "pms-field", label { "Floor Label" } input { class: "pms-input", placeholder: "Level 1", value: "{fl_label}", oninput: move |e| fl_label.set(e.value()), required: true } }
                            }
                            div { class: "pms-row", style: "justify-content:flex-end;",
                                button { class: "pms-btn", r#type: "button", onclick: move |_| show_floor_modal.set(false), "Cancel" }
                                button { class: "pms-btn pms-btn-primary", r#type: "submit", "Save Floor" }
                            }
                        }
                    }
                }
            }
        }

        // ====== MODAL: DELETE FLOOR CONFIRM ======
        if let Some(fl) = delete_fl_target.read().clone() {
            div { class: "pms-dialog-backdrop",
                div { class: "pms-dialog",
                    h3 { class: "pms-card-title", "Remove Floor '{fl.label}'?" }
                    div { class: "pms-alert c-yellow",
                        "Rooms on this floor will not be deleted — they will move to 'Unassigned'."
                    }
                    div { class: "pms-row", style: "justify-content:flex-end;",
                        button { class: "pms-btn", onclick: move |_| delete_fl_target.set(None), "Cancel" }
                        button { class: "pms-btn pms-btn-danger", onclick: confirm_delete_floor, "Remove Floor" }
                    }
                }
            }
        }
    }
}
