//! Reports Center & Print/Documents Center — 100% SQLite-backed, offline-only.
//! Provides:
//! - `ReportsView`: 7 live operational & financial reports, date-range presets, KPI tiles,
//!   table or formatted A4 preview, Print Now, Save PDF, Export CSV, Export Excel (.xlsx).
//! - `DocumentsView`: Invoices, Official Payment Receipts, Quick Reports, and Saved Files browser.

use crate::icons::PmsIcon;
use crate::state::AppCtx;
use crate::ui::{
    format_minor, open_folder_in_explorer, open_local_file_with_os, payment_method_label,
    payment_record_pill, trigger_iframe_print, PaymentBadge,
};
use dioxus::prelude::*;
use staycore_app::dto::{ReportDataDto, SavedDocumentDto};
use staycore_app::StayCoreApp;
use staycore_report::PaperSize;

const REPORT_CARDS: &[(&str, &str, &str, &str)] = &[
    (
        "daily_operations",
        "Daily Summary",
        "Rooms, occupancy, arrivals & revenue",
        "dashboard",
    ),
    (
        "revenue_invoices",
        "Revenue & Invoices",
        "Issued invoices, tax & balances",
        "billing",
    ),
    (
        "payments_collection",
        "Payments Collection",
        "Cash, card, bank & e-wallet totals",
        "coins",
    ),
    (
        "reservations_list",
        "Reservations",
        "Stays, nights & booking value",
        "calendar",
    ),
    (
        "expenses_summary",
        "Expenses",
        "Operating costs & top category",
        "box",
    ),
    (
        "outstanding_balances",
        "Unpaid Balances",
        "Open unpaid & partial invoices",
        "log",
    ),
    (
        "tax_summary",
        "Tax & SST",
        "Tax & service charge totals",
        "tag",
    ),
];

fn parse_paper(raw: &str) -> PaperSize {
    match raw {
        "a5" => PaperSize::A5,
        "letter" => PaperSize::Letter,
        "t80" => PaperSize::Thermal80mm,
        "t58" => PaperSize::Thermal58mm,
        _ => PaperSize::A4,
    }
}

fn format_file_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        let mb = bytes / 1_048_576;
        let frac = ((bytes % 1_048_576) * 10) / 1_048_576;
        format!("{mb}.{frac} MB")
    } else if bytes >= 1024 {
        let kb = bytes / 1024;
        format!("{kb} KB")
    } else {
        format!("{bytes} B")
    }
}

fn kpi_tone_class(tone: &str) -> &'static str {
    match tone {
        "green" => "c-green",
        "yellow" => "c-yellow",
        "red" => "c-red",
        "purple" => "c-purple",
        _ => "c-blue",
    }
}

fn preset_dates(preset: &str) -> (String, String) {
    let today_s = StayCoreApp::today_local();
    let today = chrono::NaiveDate::parse_from_str(&today_s, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    match preset {
        "today" => (today_s.clone(), today_s),
        "last30" => {
            let start = today - chrono::Duration::days(29);
            (start.format("%Y-%m-%d").to_string(), today_s)
        }
        "year" => {
            let start = format!("{}-01-01", &today_s[0..4]);
            (start, today_s)
        }
        _ => {
            let start = format!("{}-01", &today_s[0..7]);
            (start, today_s)
        }
    }
}

fn category_label(cat: &str) -> &'static str {
    match cat {
        "invoices" => "Invoices",
        "receipts" => "Receipts",
        "reports" => "Reports",
        _ => "Other",
    }
}

fn doc_type_badge_class(doc_type: &str) -> &'static str {
    match doc_type {
        "PDF" => "c-red",
        "Excel" => "c-green",
        "CSV" => "c-blue",
        _ => "c-purple",
    }
}

/// Multi-report operational & financial analytics center (`Reports`).
#[component]
pub fn ReportsView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let today_s = StayCoreApp::today_local();
    let month_start = format!("{}-01", &today_s[0..7]);

    let mut report_type = use_signal(|| "daily_operations".to_owned());
    let mut start_date = use_signal(move || month_start);
    let mut end_date = use_signal(move || today_s);
    let mut paper = use_signal(|| "a4".to_owned());
    let mut view_mode = use_signal(|| "preview".to_owned());
    let mut report_data = use_signal(|| None::<ReportDataDto>);

    let properties = ctx.properties.read().clone();
    let active_pid = ctx.active_property_id.read().clone();

    let mut load_report = move |rt_override: Option<String>,
                                s_override: Option<String>,
                                e_override: Option<String>,
                                p_override: Option<String>| {
        let Some(tok) = ctx.token_opt() else { return };
        let pid = ctx.active_property_id.read().clone();
        let rt = rt_override.unwrap_or_else(|| report_type.read().clone());
        let sd = s_override.unwrap_or_else(|| start_date.read().clone());
        let ed = e_override.unwrap_or_else(|| end_date.read().clone());
        let ps = parse_paper(&p_override.unwrap_or_else(|| paper.read().clone()));
        match ctx
            .svc()
            .generate_report_data(&tok, &rt, pid.as_deref(), &sd, &ed, ps)
        {
            Ok(data) => report_data.set(Some(data)),
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    // Initial load when opening the Reports screen.
    if report_data.read().is_none() && ctx.token_opt().is_some() {
        load_report(None, None, None, None);
    }

    let mut do_export = move |fmt: &'static str| {
        let Some(tok) = ctx.token_opt() else { return };
        let pid = ctx.active_property_id.read().clone();
        let rt = report_type.read().clone();
        let sd = start_date.read().clone();
        let ed = end_date.read().clone();
        let ps = parse_paper(&paper.read());
        match ctx
            .svc()
            .export_report(&tok, &rt, pid.as_deref(), &sd, &ed, fmt, ps)
        {
            Ok(path) => ctx.notify("success", format!("Saved to {path}")),
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    let cur_rt = report_type.read().clone();
    let cur_sd = start_date.read().clone();
    let cur_ed = end_date.read().clone();
    let cur_paper = paper.read().clone();
    let cur_mode = view_mode.read().clone();
    let data_opt = report_data.read().clone();
    let prop_sel = active_pid.unwrap_or_default();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "reports", size: 28, color: "#1e3a8a" }
                div {
                    h1 { class: "pms-page-title", "Reports" }
                    p { class: "pms-page-sub", "View, print, and export operational summaries, revenue, payments, bookings, expenses, balances, and tax reports." }
                }
            }
            div { class: "pms-head-controls",
                button {
                    class: "pms-btn",
                    onclick: move |_| {
                        let dir = ctx.svc().documents_dir_path("reports");
                        open_folder_in_explorer(&dir);
                    },
                    "Open Reports Folder"
                }
                button {
                    class: "pms-btn pms-btn-primary",
                    onclick: move |_| {
                        load_report(None, None, None, None);
                        trigger_iframe_print("staycore-report-frame");
                    },
                    "Print Now"
                }
            }
        }

        // 7 selectable report cards
        div { class: "pms-rpt-grid",
            for (code, label, desc, icon_name) in REPORT_CARDS {
                {
                    let code_s = (*code).to_owned();
                    let is_active = cur_rt == *code;
                    let cls = if is_active { "pms-rpt-card active" } else { "pms-rpt-card" };
                    let icon_col = if is_active { "#1d4ed8" } else { "#475569" };
                    rsx! {
                        button {
                            key: "{code}",
                            class: "{cls}",
                            onclick: move |_| {
                                report_type.set(code_s.clone());
                                load_report(Some(code_s.clone()), None, None, None);
                            },
                            div { class: "pms-rpt-card-top",
                                PmsIcon { name: icon_name, size: 17, color: icon_col }
                                strong { "{label}" }
                            }
                            span { class: "pms-rpt-card-sub", "{desc}" }
                        }
                    }
                }
            }
        }

        // Filter & Export Toolbar
        div { class: "pms-card", style: "gap:10px;",
            div { class: "pms-filterbar",
                select {
                    class: "pms-select",
                    value: "{prop_sel}",
                    onchange: move |e| {
                        let v = e.value();
                        if v.is_empty() {
                            ctx.active_property_id.set(None);
                        } else {
                            ctx.active_property_id.set(Some(v));
                        }
                        ctx.refresh();
                        load_report(None, None, None, None);
                    },
                    option { value: "", "All Properties" }
                    for p in properties {
                        option { value: "{p.id}", "{p.name}" }
                    }
                }
                span { style: "font-size:11.5px;font-weight:600;color:#475569;", "From" }
                input {
                    class: "pms-input",
                    r#type: "date",
                    value: "{cur_sd}",
                    onchange: move |e| {
                        let v = e.value();
                        start_date.set(v.clone());
                        load_report(None, Some(v), None, None);
                    }
                }
                span { style: "font-size:11.5px;font-weight:600;color:#475569;", "To" }
                input {
                    class: "pms-input",
                    r#type: "date",
                    value: "{cur_ed}",
                    onchange: move |e| {
                        let v = e.value();
                        end_date.set(v.clone());
                        load_report(None, None, Some(v), None);
                    }
                }
                div { class: "pms-row", style: "gap:4px;",
                    button {
                        class: "pms-chip",
                        onclick: move |_| {
                            let (s, e) = preset_dates("today");
                            start_date.set(s.clone());
                            end_date.set(e.clone());
                            load_report(None, Some(s), Some(e), None);
                        },
                        "Today"
                    }
                    button {
                        class: "pms-chip",
                        onclick: move |_| {
                            let (s, e) = preset_dates("month");
                            start_date.set(s.clone());
                            end_date.set(e.clone());
                            load_report(None, Some(s), Some(e), None);
                        },
                        "This Month"
                    }
                    button {
                        class: "pms-chip",
                        onclick: move |_| {
                            let (s, e) = preset_dates("last30");
                            start_date.set(s.clone());
                            end_date.set(e.clone());
                            load_report(None, Some(s), Some(e), None);
                        },
                        "Last 30 Days"
                    }
                    button {
                        class: "pms-chip",
                        onclick: move |_| {
                            let (s, e) = preset_dates("year");
                            start_date.set(s.clone());
                            end_date.set(e.clone());
                            load_report(None, Some(s), Some(e), None);
                        },
                        "This Year"
                    }
                }
            }
            div { class: "pms-row", style: "justify-content:space-between;",
                div { class: "pms-row", style: "gap:6px;",
                    select {
                        class: "pms-select",
                        value: "{cur_paper}",
                        onchange: move |e| {
                            let v = e.value();
                            paper.set(v.clone());
                            load_report(None, None, None, Some(v));
                        },
                        option { value: "a4", "Paper: A4" }
                        option { value: "a5", "Paper: A5" }
                        option { value: "letter", "Paper: Letter" }
                    }
                    button {
                        class: if cur_mode == "preview" { "pms-btn pms-btn-primary" } else { "pms-btn" },
                        onclick: move |_| view_mode.set("preview".to_owned()),
                        "Formatted Preview"
                    }
                    button {
                        class: if cur_mode == "table" { "pms-btn pms-btn-primary" } else { "pms-btn" },
                        onclick: move |_| view_mode.set("table".to_owned()),
                        "Data Table"
                    }
                    button {
                        class: "pms-btn",
                        onclick: move |_| load_report(None, None, None, None),
                        "Refresh"
                    }
                }
                div { class: "pms-row", style: "gap:6px;",
                    button { class: "pms-btn pms-btn-green", onclick: move |_| do_export("pdf"), "Save PDF" }
                    button { class: "pms-btn", onclick: move |_| do_export("csv"), "Export CSV" }
                    button { class: "pms-btn", onclick: move |_| do_export("xlsx"), "Export Excel (.xlsx)" }
                }
            }
        }

        if let Some(data) = data_opt {
            // Live KPI summary row
            if !data.kpis.is_empty() {
                div { class: "pms-rpt-kpis",
                    for k in data.kpis.clone() {
                        {
                            let cls = kpi_tone_class(&k.tone);
                            rsx! {
                                div { class: "pms-rpt-kpi {cls}",
                                    span { class: "pms-rpt-kpi-lbl", "{k.label}" }
                                    strong { class: "pms-rpt-kpi-val mono", "{k.value}" }
                                }
                            }
                        }
                    }
                }
            }

            if cur_mode == "preview" {
                iframe {
                    id: "staycore-report-frame",
                    class: "pms-preview-frame",
                    style: "min-height: 540px;",
                    srcdoc: "{data.html}"
                }
            } else {
                div { class: "pms-card", style: "gap:8px;",
                    div { class: "pms-card-head",
                        div {
                            h3 { class: "pms-card-title", "{data.title}" }
                            span { style: "font-size:11.5px;color:#64748b;", "{data.property_label} · {data.start_date} to {data.end_date}" }
                        }
                        span { class: "pms-badge c-blue", "{data.rows.len()} record(s)" }
                    }
                    div { class: "pms-table-wrap",
                        if data.rows.is_empty() {
                            div { class: "pms-empty", "No records found for the selected period." }
                        } else {
                            table { class: "pms-table",
                                thead {
                                    tr {
                                        for (ci, h) in data.headers.iter().enumerate() {
                                            {
                                                let align = if data.right_align_cols.contains(&ci) { "text-align:right;" } else { "" };
                                                rsx! { th { style: "{align}", "{h}" } }
                                            }
                                        }
                                    }
                                }
                                tbody {
                                    for row in data.rows.clone() {
                                        tr {
                                            for (ci, cell) in row.iter().enumerate() {
                                                {
                                                    let is_r = data.right_align_cols.contains(&ci);
                                                    let align = if is_r { "text-align:right;" } else { "" };
                                                    let cls = if is_r { "mono" } else { "" };
                                                    rsx! { td { class: "{cls}", style: "{align}", "{cell}" } }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { style: "font-size:11px;color:#64748b;", "{data.note}" }
                }
                // Hidden iframe kept ready if user presses Print Now while in Data Table view.
                iframe {
                    id: "staycore-report-frame",
                    style: "display:none;",
                    srcdoc: "{data.html}"
                }
            }
        }
    }
}

/// Active document preview state for `DocumentsView` modal.
#[derive(Clone, Debug)]
struct DocPreviewState {
    title: String,
    kind: String, // "invoice" | "receipt" | "report"
    target_id: String,
    html: String,
}

/// Print & Documents Center (`Print & Documents`).
#[component]
pub fn DocumentsView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut subtab = use_signal(|| "invoices".to_owned());
    let mut paper = use_signal(|| "a4".to_owned());
    let mut search = use_signal(String::new);
    let mut file_cat = use_signal(|| "all".to_owned());
    let mut saved_files = use_signal(Vec::<SavedDocumentDto>::new);
    let mut files_loaded = use_signal(|| false);
    let mut preview = use_signal(|| None::<DocPreviewState>);

    let invoices = ctx.invoices.read().clone();
    let payments = ctx.payments.read().clone();
    let active_pid = ctx.active_property_id.read().clone();
    let cur_tab = subtab.read().clone();
    let cur_paper = paper.read().clone();
    let cur_q = search.read().trim().to_ascii_lowercase();
    let cur_cat = file_cat.read().clone();

    let mut reload_files = move || {
        let Some(tok) = ctx.token_opt() else { return };
        match ctx.svc().list_saved_documents(&tok) {
            Ok(list) => {
                saved_files.set(list);
                files_loaded.set(true);
            }
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    if cur_tab == "files" && !*files_loaded.read() && ctx.token_opt().is_some() {
        reload_files();
    }

    // Build invoice number lookup for receipts table
    let inv_no_by_id: std::collections::HashMap<String, String> = invoices
        .iter()
        .map(|i| (i.id.clone(), i.invoice_no.clone()))
        .collect();
    let inv_guest_by_id: std::collections::HashMap<String, String> = invoices
        .iter()
        .map(|i| (i.id.clone(), i.guest_name.clone()))
        .collect();

    let filtered_invoices: Vec<_> = invoices
        .iter()
        .filter(|i| {
            if cur_q.is_empty() {
                true
            } else {
                i.invoice_no.to_ascii_lowercase().contains(&cur_q)
                    || i.guest_name.to_ascii_lowercase().contains(&cur_q)
                    || i.issue_date.contains(&cur_q)
            }
        })
        .cloned()
        .collect();

    let filtered_payments: Vec<_> = payments
        .iter()
        .filter(|p| {
            if cur_q.is_empty() {
                true
            } else {
                let ino = p
                    .invoice_id
                    .as_ref()
                    .and_then(|id| inv_no_by_id.get(id))
                    .map_or("", String::as_str)
                    .to_ascii_lowercase();
                let gname = p
                    .invoice_id
                    .as_ref()
                    .and_then(|id| inv_guest_by_id.get(id))
                    .map_or("", String::as_str)
                    .to_ascii_lowercase();
                p.receipt_no.to_ascii_lowercase().contains(&cur_q)
                    || ino.contains(&cur_q)
                    || gname.contains(&cur_q)
                    || p.payment_date.contains(&cur_q)
            }
        })
        .cloned()
        .collect();

    let all_files = saved_files.read().clone();
    let filtered_files: Vec<_> = all_files
        .into_iter()
        .filter(|f| {
            let cat_ok = cur_cat == "all" || f.category == cur_cat;
            let q_ok = cur_q.is_empty()
                || f.file_name.to_ascii_lowercase().contains(&cur_q)
                || f.doc_type.to_ascii_lowercase().contains(&cur_q);
            cat_ok && q_ok
        })
        .collect();

    let mut open_invoice_preview = move |inv_id: String| {
        let Some(tok) = ctx.token_opt() else { return };
        let ps = parse_paper(&paper.read());
        match ctx.svc().generate_invoice_preview(&tok, &inv_id, ps) {
            Ok(doc) => preview.set(Some(DocPreviewState {
                title: format!("Invoice {}", doc.title),
                kind: "invoice".to_owned(),
                target_id: inv_id,
                html: doc.html,
            })),
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    let mut save_invoice_pdf_now = move |inv_id: String| {
        let Some(tok) = ctx.token_opt() else { return };
        let ps = parse_paper(&paper.read());
        match ctx.svc().save_invoice_pdf(&tok, &inv_id, ps) {
            Ok(path) => {
                ctx.notify("success", format!("Invoice PDF saved to {path}"));
                files_loaded.set(false);
            }
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    let mut open_receipt_preview = move |pay_id: String| {
        let Some(tok) = ctx.token_opt() else { return };
        let ps = parse_paper(&paper.read());
        match ctx.svc().generate_receipt_preview(&tok, &pay_id, ps) {
            Ok(doc) => preview.set(Some(DocPreviewState {
                title: format!("Receipt {}", doc.title),
                kind: "receipt".to_owned(),
                target_id: pay_id,
                html: doc.html,
            })),
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    let mut save_receipt_pdf_now = move |pay_id: String| {
        let Some(tok) = ctx.token_opt() else { return };
        let ps = parse_paper(&paper.read());
        match ctx.svc().save_receipt_pdf(&tok, &pay_id, ps) {
            Ok(path) => {
                ctx.notify("success", format!("Receipt PDF saved to {path}"));
                files_loaded.set(false);
            }
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    let mut quick_report_preview = move |rt: &'static str| {
        let Some(tok) = ctx.token_opt() else { return };
        let (sd, ed) = preset_dates("month");
        let pid = ctx.active_property_id.read().clone();
        let ps = parse_paper(&paper.read());
        match ctx
            .svc()
            .generate_report_data(&tok, rt, pid.as_deref(), &sd, &ed, ps)
        {
            Ok(data) => preview.set(Some(DocPreviewState {
                title: data.title,
                kind: "report".to_owned(),
                target_id: rt.to_owned(),
                html: data.html,
            })),
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    let mut quick_report_pdf = move |rt: &'static str| {
        let Some(tok) = ctx.token_opt() else { return };
        let (sd, ed) = preset_dates("month");
        let pid = ctx.active_property_id.read().clone();
        let ps = parse_paper(&paper.read());
        match ctx
            .svc()
            .export_report(&tok, rt, pid.as_deref(), &sd, &ed, "pdf", ps)
        {
            Ok(path) => {
                ctx.notify("success", format!("Report PDF saved to {path}"));
                files_loaded.set(false);
            }
            Err(err) => ctx.notify("error", err.to_string()),
        }
    };

    let cur_preview = preview.read().clone();

    rsx! {
        div { class: "pms-page-head",
            div { class: "pms-page-title-wrap",
                PmsIcon { name: "print", size: 28, color: "#1e3a8a" }
                div {
                    h1 { class: "pms-page-title", "Print & Documents" }
                    p { class: "pms-page-sub", "Preview, print, and save official hotel invoices, payment receipts, quick reports, and exported files." }
                }
            }
            div { class: "pms-head-controls",
                select {
                    class: "pms-select",
                    value: "{cur_paper}",
                    onchange: move |e| paper.set(e.value()),
                    option { value: "a4", "A4 Portrait" }
                    option { value: "a5", "A5 Half-Sheet" }
                    option { value: "letter", "US Letter" }
                    option { value: "t80", "Thermal 80mm" }
                    option { value: "t58", "Thermal 58mm" }
                }
                button {
                    class: "pms-btn",
                    onclick: move |_| {
                        let dir = ctx.svc().documents_dir_path("root");
                        open_folder_in_explorer(&dir);
                    },
                    "Open Documents Folder"
                }
            }
        }

        // Sub-tabs
        div { class: "pms-subtabs",
            button {
                class: if cur_tab == "invoices" { "pms-subtab active" } else { "pms-subtab" },
                onclick: move |_| subtab.set("invoices".to_owned()),
                "Invoices ({invoices.len()})"
            }
            button {
                class: if cur_tab == "receipts" { "pms-subtab active" } else { "pms-subtab" },
                onclick: move |_| subtab.set("receipts".to_owned()),
                "Official Receipts ({payments.len()})"
            }
            button {
                class: if cur_tab == "reports" { "pms-subtab active" } else { "pms-subtab" },
                onclick: move |_| subtab.set("reports".to_owned()),
                "Quick Reports"
            }
            button {
                class: if cur_tab == "files" { "pms-subtab active" } else { "pms-subtab" },
                onclick: move |_| {
                    subtab.set("files".to_owned());
                    reload_files();
                },
                "Saved Files"
            }
        }

        // Invoices Sub-tab
        if cur_tab == "invoices" {
            div { class: "pms-card", style: "gap:10px;",
                div { class: "pms-filterbar",
                    input {
                        class: "pms-input",
                        style: "min-width:260px;",
                        placeholder: "Search invoice no., guest name, or date...",
                        value: "{search}",
                        oninput: move |e| search.set(e.value()),
                    }
                    button {
                        class: "pms-btn",
                        onclick: move |_| {
                            let dir = ctx.svc().documents_dir_path("invoices");
                            open_folder_in_explorer(&dir);
                        },
                        "Open Invoices Folder"
                    }
                }
                div { class: "pms-table-wrap",
                    if filtered_invoices.is_empty() {
                        div { class: "pms-empty", "No matching invoices found." }
                    } else {
                        table { class: "pms-table",
                            thead {
                                tr {
                                    th { "Invoice No." }
                                    th { "Issue Date" }
                                    th { "Guest" }
                                    th { style: "text-align:right;", "Total" }
                                    th { style: "text-align:right;", "Paid" }
                                    th { style: "text-align:right;", "Balance" }
                                    th { "Status" }
                                    th { style: "width:230px;", "Actions" }
                                }
                            }
                            tbody {
                                for inv in filtered_invoices {
                                    {
                                        let id_prev = inv.id.clone();
                                        let id_pdf = inv.id.clone();
                                        let tot_s = format_minor(inv.total_minor, &inv.currency_code, 2);
                                        let paid_s = format_minor(inv.gross_paid_minor - inv.refunded_minor, &inv.currency_code, 2);
                                        let bal_s = format_minor(inv.outstanding_minor, &inv.currency_code, 2);
                                        let pst = inv.payment_status.clone();
                                        rsx! {
                                            tr { key: "{inv.id}",
                                                td { class: "mono", strong { "{inv.invoice_no}" } }
                                                td { "{inv.issue_date}" }
                                                td { "{inv.guest_name}" }
                                                td { class: "mono", style: "text-align:right;", "{tot_s}" }
                                                td { class: "mono", style: "text-align:right;", "{paid_s}" }
                                                td { class: "mono", style: "text-align:right;", "{bal_s}" }
                                                td { PaymentBadge { status: pst } }
                                                td {
                                                    div { class: "pms-row", style: "gap:5px;flex-wrap:nowrap;",
                                                        button {
                                                            class: "pms-btn pms-btn-primary",
                                                            style: "height:26px;padding:0 9px;font-size:11px;",
                                                            onclick: move |_| open_invoice_preview(id_prev.clone()),
                                                            "Preview & Print"
                                                        }
                                                        button {
                                                            class: "pms-btn pms-btn-green",
                                                            style: "height:26px;padding:0 9px;font-size:11px;",
                                                            onclick: move |_| save_invoice_pdf_now(id_pdf.clone()),
                                                            "Save PDF"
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

        // Official Receipts Sub-tab
        if cur_tab == "receipts" {
            div { class: "pms-card", style: "gap:10px;",
                div { class: "pms-filterbar",
                    input {
                        class: "pms-input",
                        style: "min-width:260px;",
                        placeholder: "Search receipt no., invoice no., guest, or date...",
                        value: "{search}",
                        oninput: move |e| search.set(e.value()),
                    }
                    button {
                        class: "pms-btn",
                        onclick: move |_| {
                            let dir = ctx.svc().documents_dir_path("receipts");
                            open_folder_in_explorer(&dir);
                        },
                        "Open Receipts Folder"
                    }
                }
                div { class: "pms-table-wrap",
                    if filtered_payments.is_empty() {
                        div { class: "pms-empty", "No matching payment receipts found." }
                    } else {
                        table { class: "pms-table",
                            thead {
                                tr {
                                    th { "Receipt No." }
                                    th { "Date" }
                                    th { "Invoice" }
                                    th { "Guest" }
                                    th { "Method" }
                                    th { style: "text-align:right;", "Amount" }
                                    th { "Status" }
                                    th { style: "width:230px;", "Actions" }
                                }
                            }
                            tbody {
                                for p in filtered_payments {
                                    {
                                        let id_prev = p.id.clone();
                                        let id_pdf = p.id.clone();
                                        let inv_lbl = p.invoice_id.as_ref().and_then(|id| inv_no_by_id.get(id)).cloned().unwrap_or_else(|| "-".to_owned());
                                        let guest_lbl = p.invoice_id.as_ref().and_then(|id| inv_guest_by_id.get(id)).cloned().unwrap_or_else(|| "-".to_owned());
                                        let meth_lbl = payment_method_label(&p.payment_method);
                                        let amt_s = format_minor(p.base_amount_minor, &p.base_currency_code, 2);
                                        let (st_cls, st_lbl) = payment_record_pill(&p.status);
                                        rsx! {
                                            tr { key: "{p.id}",
                                                td { class: "mono", strong { "{p.receipt_no}" } }
                                                td { "{p.payment_date}" }
                                                td { class: "mono", "{inv_lbl}" }
                                                td { "{guest_lbl}" }
                                                td { "{meth_lbl}" }
                                                td { class: "mono", style: "text-align:right;", strong { "{amt_s}" } }
                                                td { span { class: "pms-badge {st_cls}", "{st_lbl}" } }
                                                td {
                                                    div { class: "pms-row", style: "gap:5px;flex-wrap:nowrap;",
                                                        button {
                                                            class: "pms-btn pms-btn-primary",
                                                            style: "height:26px;padding:0 9px;font-size:11px;",
                                                            onclick: move |_| open_receipt_preview(id_prev.clone()),
                                                            "Preview & Print"
                                                        }
                                                        button {
                                                            class: "pms-btn pms-btn-green",
                                                            style: "height:26px;padding:0 9px;font-size:11px;",
                                                            onclick: move |_| save_receipt_pdf_now(id_pdf.clone()),
                                                            "Save PDF"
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

        // Quick Reports Sub-tab
        if cur_tab == "reports" {
            div { class: "pms-doc-quick-grid",
                for (code, title, desc, icon_name) in [
                    ("daily_operations", "Daily Operational Report", "Today's room availability, occupancy rate, arrivals, departures, and monthly totals.", "dashboard"),
                    ("revenue_invoices", "Revenue Statement (This Month)", "All issued invoices this month with subtotal, discount, tax, paid, and balance.", "billing"),
                    ("payments_collection", "Payments Collection (This Month)", "Summary of cash, card, bank transfer, and e-wallet payments received this month.", "coins"),
                    ("outstanding_balances", "Unpaid Invoices Statement", "Complete list of open unpaid and partially paid invoices requiring follow-up.", "log"),
                ] {
                    div { class: "pms-card", style: "gap:10px;",
                        div { class: "pms-row", style: "gap:10px;align-items:flex-start;",
                            PmsIcon { name: icon_name, size: 22, color: "#1d4ed8" }
                            div {
                                h3 { class: "pms-card-title", "{title}" }
                                p { style: "margin:4px 0 0;font-size:12px;color:#475569;", "{desc}" }
                            }
                        }
                        div { class: "pms-row", style: "gap:8px;",
                            button {
                                class: "pms-btn pms-btn-primary",
                                onclick: move |_| quick_report_preview(code),
                                "Preview & Print"
                            }
                            button {
                                class: "pms-btn pms-btn-green",
                                onclick: move |_| quick_report_pdf(code),
                                "Save PDF"
                            }
                        }
                    }
                }
            }
            if active_pid.is_none() {
                p { style: "margin:0;font-size:11.5px;color:#64748b;", "Showing data for All Properties. Switch property in the Reports screen or top dashboard filter to print a single hotel's letterhead." }
            }
        }

        // Saved Files Sub-tab
        if cur_tab == "files" {
            div { class: "pms-card", style: "gap:10px;",
                div { class: "pms-filterbar", style: "justify-content:space-between;",
                    div { class: "pms-row", style: "gap:6px;",
                        for (code, lbl) in [("all", "All"), ("invoices", "Invoices"), ("receipts", "Receipts"), ("reports", "Reports")] {
                            {
                                let code_s = code.to_owned();
                                let cls = if cur_cat == code { "pms-btn pms-btn-primary" } else { "pms-btn" };
                                rsx! {
                                    button {
                                        class: "{cls}",
                                        style: "height:28px;padding:0 11px;font-size:11.5px;",
                                        onclick: move |_| file_cat.set(code_s.clone()),
                                        "{lbl}"
                                    }
                                }
                            }
                        }
                        input {
                            class: "pms-input",
                            style: "min-width:210px;",
                            placeholder: "Filter file name...",
                            value: "{search}",
                            oninput: move |e| search.set(e.value()),
                        }
                    }
                    button { class: "pms-btn", onclick: move |_| reload_files(), "Refresh List" }
                }
                div { class: "pms-table-wrap",
                    if filtered_files.is_empty() {
                        div { class: "pms-empty", "No saved documents found yet. Use 'Save PDF', 'Export CSV', or 'Export Excel' to create archived files." }
                    } else {
                        table { class: "pms-table",
                            thead {
                                tr {
                                    th { "File Name" }
                                    th { "Folder" }
                                    th { "Format" }
                                    th { style: "text-align:right;", "Size" }
                                    th { "Modified" }
                                    th { style: "width:160px;", "Actions" }
                                }
                            }
                            tbody {
                                for f in filtered_files {
                                    {
                                        let open_path = f.file_path.clone();
                                        let cat_for_dir = f.category.clone();
                                        let cat_lbl = category_label(&f.category);
                                        let badge_cls = doc_type_badge_class(&f.doc_type);
                                        let size_s = format_file_size(f.size_bytes);
                                        rsx! {
                                            tr { key: "{f.file_path}",
                                                td { class: "mono", strong { "{f.file_name}" } }
                                                td { "{cat_lbl}" }
                                                td { span { class: "pms-badge {badge_cls}", "{f.doc_type}" } }
                                                td { class: "mono", style: "text-align:right;", "{size_s}" }
                                                td { class: "mono", "{f.modified_at}" }
                                                td {
                                                    div { class: "pms-row", style: "gap:5px;flex-wrap:nowrap;",
                                                        button {
                                                            class: "pms-btn pms-btn-primary",
                                                            style: "height:26px;padding:0 10px;font-size:11px;",
                                                            onclick: move |_| open_local_file_with_os(&open_path),
                                                            "Open"
                                                        }
                                                        button {
                                                            class: "pms-btn",
                                                            style: "height:26px;padding:0 9px;font-size:11px;",
                                                            onclick: move |_| {
                                                                let dir = ctx.svc().documents_dir_path(&cat_for_dir);
                                                                open_folder_in_explorer(&dir);
                                                            },
                                                            "Folder"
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

        // Document Preview Modal
        if let Some(prev) = cur_preview {
            {
                let p_kind = prev.kind.clone();
                let p_id = prev.target_id.clone();
                rsx! {
                    div { class: "pms-dialog-backdrop",
                        div { class: "pms-dialog", style: "max-width: 920px; width: 95vw;",
                            div { class: "pms-card-head",
                                h3 { class: "pms-card-title", "{prev.title}" }
                                div { class: "pms-row", style: "gap:6px;",
                                    button {
                                        class: "pms-btn pms-btn-primary",
                                        onclick: move |_| trigger_iframe_print("staycore-doc-modal-frame"),
                                        "Print Now"
                                    }
                                    button {
                                        class: "pms-btn pms-btn-green",
                                        onclick: move |_| {
                                            match p_kind.as_str() {
                                                "invoice" => save_invoice_pdf_now(p_id.clone()),
                                                "receipt" => save_receipt_pdf_now(p_id.clone()),
                                                _ => {
                                                    let rt_static: &'static str = match p_id.as_str() {
                                                        "revenue_invoices" => "revenue_invoices",
                                                        "payments_collection" => "payments_collection",
                                                        "outstanding_balances" => "outstanding_balances",
                                                        _ => "daily_operations",
                                                    };
                                                    quick_report_pdf(rt_static);
                                                }
                                            }
                                        },
                                        "Save PDF"
                                    }
                                    button {
                                        class: "pms-btn",
                                        onclick: move |_| preview.set(None),
                                        "Close"
                                    }
                                }
                            }
                            iframe {
                                id: "staycore-doc-modal-frame",
                                class: "pms-preview-frame",
                                style: "min-height: 540px;",
                                srcdoc: "{prev.html}"
                            }
                        }
                    }
                }
            }
        }
    }
}
