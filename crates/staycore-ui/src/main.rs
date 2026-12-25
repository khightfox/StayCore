//! StayCore v1.0.0 — Pure-Rust Offline Desktop PMS (Dioxus 0.7).
//! Faithfully implements the classic Windows Desktop PMS layout from the 4 reference screenshots:
//! Menu Bar -> Icon Ribbon -> Blue-Branded Tree Sidebar -> Document Tabs -> Status Bar.

#![windows_subsystem = "windows"]

mod icons;
mod state;
mod ui;
mod view_billing;
mod view_calendar;
mod view_dashboard;
mod view_other;
mod view_reports;
mod view_rooms;
mod views_auth;

use dioxus::prelude::*;
use dioxus_desktop::{Config, LogicalPosition, LogicalSize, WindowBuilder};
use icons::PmsIcon;
use state::{AppCtx, Page};
use staycore_app::{StayCoreApp, APP_NAME};
use std::sync::Arc;
use ui::Alert;
use view_billing::BillingView;
use view_calendar::CalendarView;
use view_dashboard::DashboardView;
use view_other::{
    BackupView, ExpensesView, FrontDeskView, GuestsView, HousekeepingView, InventoryView, LogsView,
    MaintenanceView, NewReservationModal, PricingView, ReservationsView, SettingsView, UsersView,
};
use view_reports::{DocumentsView, ReportsView};
use view_rooms::RoomsView;
use views_auth::{InitialSetupView, LoginView, RecoveryCodesView};

const DESKTOP_PMS_CSS: &str = include_str!("../assets/desktop_pms.css");
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon_128.png");
/// Embedded base64 PNG data URL for the official StayCore app icon.
pub const APP_ICON_DATA_URL: &str =
    concat!("data:image/png;base64,", include_str!("../assets/icon_128.b64"));
const DONATE_QR_DATA_URL: &str =
    concat!("data:image/jpeg;base64,", include_str!("../assets/donate_qr.b64"));

const OFFLINE_CSP_META: &str = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'self' dioxus: http://dioxus.index.html https://dioxus.index.html asset: data: blob:; img-src 'self' data: blob: http://dioxus.index.html https://dioxus.index.html; style-src 'self' 'unsafe-inline' http://dioxus.index.html https://dioxus.index.html; script-src 'self' 'unsafe-inline' 'unsafe-eval' dioxus: http://dioxus.index.html https://dioxus.index.html; connect-src 'self' dioxus: http://dioxus.index.html https://dioxus.index.html ws://127.0.0.1:*; frame-src 'self' about: data: blob:; object-src 'none'; base-uri 'self'; form-action 'self';\">";

// Hardens the desktop webview: blocks right-click Inspect, DevTools shortcuts, view-source,
// reload shortcuts, and arbitrary file drag-and-drop.
const SECURITY_LOCKDOWN_JS: &str = r#"
(function() {
  document.addEventListener('contextmenu', function(e) { e.preventDefault(); }, true);
  document.addEventListener('dragover', function(e) { e.preventDefault(); }, true);
  document.addEventListener('drop', function(e) { e.preventDefault(); }, true);
  window.addEventListener('keydown', function(e) {
    const k = (e.key || '').toLowerCase();
    const ctrl = e.ctrlKey || e.metaKey;
    const isDevTools =
      k === 'f12' ||
      k === 'f5' ||
      (ctrl && e.shiftKey && (k === 'i' || k === 'j' || k === 'c' || k === 'k' || k === 'r')) ||
      (ctrl && (k === 'u' || k === 'r' || k === 's'));
    if (isDevTools) {
      e.preventDefault();
      e.stopPropagation();
      return false;
    }
  }, true);
})();
"#;

fn is_allowed_internal_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.starts_with("http://dioxus.index.html")
        || u.starts_with("https://dioxus.index.html")
        || u.starts_with("dioxus://")
        || u.starts_with("about:")
        || u.starts_with("data:")
        || u.starts_with("blob:")
}

fn write_fatal_log(message: &str) {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = base.join("STAYCORE").join("startup_error.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, format!("{message}\n"));
    eprintln!("{message}");
}

fn main() {
    let app_service = match StayCoreApp::boot_default() {
        Ok(s) => Arc::new(s),
        Err(err) => {
            write_fatal_log(&format!("{APP_NAME} failed to start: {err}"));
            std::process::exit(1);
        }
    };

    let webview_dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("STAYCORE")
        .join("WebView2");
    let _ = std::fs::create_dir_all(&webview_dir);

    let window_icon = dioxus_desktop::icon_from_memory(APP_ICON_PNG).ok();
    let favicon_tag = format!("<link rel=\"icon\" type=\"image/png\" href=\"{APP_ICON_DATA_URL}\">");

    let cfg = Config::new()
        .with_menu(None::<dioxus_desktop::muda::Menu>)
        .with_disable_context_menu(true)
        .with_disable_drag_drop_handler(true)
        .with_data_directory(webview_dir)
        .with_windows_browser_args(
            "--disable-background-networking --disable-component-update --disable-breakpad --no-proxy-server",
        )
        .with_navigation_handler(is_allowed_internal_url)
        .with_window(
            WindowBuilder::new()
                .with_title("StayCore v1.0.0 — Hotel Management System (Offline)")
                .with_window_icon(window_icon)
                .with_inner_size(LogicalSize::new(1380.0, 860.0))
                .with_min_inner_size(LogicalSize::new(1080.0, 680.0))
                .with_position(LogicalPosition::new(80.0, 40.0))
                .with_maximized(false)
                .with_visible(true)
                .with_focused(true),
        )
        .with_custom_head(format!(
            "{OFFLINE_CSP_META}{favicon_tag}<style>{DESKTOP_PMS_CSS}</style><script>{SECURITY_LOCKDOWN_JS}</script>"
        ));

    LaunchBuilder::desktop()
        .with_cfg(cfg)
        .with_context(app_service)
        .launch(RootApp);
}

#[component]
fn RootApp() -> Element {
    let app = use_context::<Arc<StayCoreApp>>();
    let boot = app
        .bootstrap_state(None)
        .unwrap_or_else(|_| staycore_app::dto::BootstrapStateDto {
            initial_setup_completed: false,
            language: "en".to_owned(),
            theme: "light".to_owned(),
            remembered_username: None,
            warnings: Vec::new(),
            current_user: None,
            session_token: None,
        });

    let ctx = AppCtx {
        app: use_signal(move || app.clone()),
        setup_done: use_signal(|| boot.initial_setup_completed),
        token: use_signal(|| None),
        user: use_signal(|| None),
        recovery_codes: use_signal(|| None),
        remembered_username: use_signal(|| boot.remembered_username.clone()),
        warnings: use_signal(|| boot.warnings.clone()),
        page: use_signal(|| Page::Dashboard),
        open_tabs: use_signal(|| vec![Page::Dashboard]),
        active_property_id: use_signal(|| None),
        notice: use_signal(|| None),
        sub_tab: use_signal(String::new),
        show_new_booking_modal: use_signal(|| false),
        cal_show_sidebar: use_signal(|| true),
        cal_show_summary: use_signal(|| true),
        cal_show_bookings: use_signal(|| true),
        cal_show_legend: use_signal(|| true),
        currencies: use_signal(Vec::new),
        properties: use_signal(Vec::new),
        floors: use_signal(Vec::new),
        room_types: use_signal(Vec::new),
        rooms: use_signal(Vec::new),
        guests: use_signal(Vec::new),
        reservations: use_signal(Vec::new),
        invoices: use_signal(Vec::new),
        payments: use_signal(Vec::new),
        refunds: use_signal(Vec::new),
        hk_tasks: use_signal(Vec::new),
        maint_reqs: use_signal(Vec::new),
        inventory: use_signal(Vec::new),
        expenses: use_signal(Vec::new),
        dashboard: use_signal(|| None),
        activities: use_signal(Vec::new),
        backup_history: use_signal(Vec::new),
    };
    provide_context(ctx);

    let rec_codes = ctx.recovery_codes.read().clone();
    let setup_done = *ctx.setup_done.read();
    let is_logged_in = ctx.user.read().is_some() && ctx.token.read().is_some();

    if let Some(codes) = rec_codes {
        rsx! { RecoveryCodesView { codes } }
    } else if !setup_done {
        rsx! { InitialSetupView {} }
    } else if !is_logged_in {
        rsx! { LoginView {} }
    } else {
        rsx! { Shell {} }
    }
}

#[component]
fn Shell() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut open_menu = use_signal(|| None::<&'static str>);
    let mut exp_res = use_signal(|| true);
    let mut exp_rooms = use_signal(|| true);
    let mut exp_billing = use_signal(|| true);
    let mut show_about = use_signal(|| false);

    let active_page = *ctx.page.read();
    let active_sub = ctx.sub_tab.read().clone();
    let tabs = ctx.open_tabs.read().clone();
    let notice = ctx.notice.read().clone();
    let show_new_bk = *ctx.show_new_booking_modal.read();
    let prop_label = ctx.active_property_label();
    let user_label = ctx.user.read().as_ref().map_or_else(
        || "guest".to_owned(),
        |u| {
            let role = u.roles.first().map_or("staff", String::as_str);
            format!("{} ({})", u.username, ui::role_label(role))
        },
    );

    let res_expanded = *exp_res.read();
    let rooms_expanded = *exp_rooms.read();
    let billing_expanded = *exp_billing.read();
    let cur_menu = *open_menu.read();

    let ribbon_is = |target: Page| -> bool {
        match target {
            Page::Calendar => matches!(active_page, Page::Calendar | Page::Reservations),
            _ => active_page == target,
        }
    };

    rsx! {
        div {
            class: "pms-window",
            onclick: move |_| {
                if open_menu.read().is_some() {
                    open_menu.set(None);
                }
            },

            // 1. Top Windows Menu Bar
            nav { class: "pms-menubar no-print",
                // File
                div { style: "position:relative;",
                    button {
                        class: if cur_menu == Some("file") { "pms-menu-btn open" } else { "pms-menu-btn" },
                        onclick: move |e| {
                            e.stop_propagation();
                            let next = if *open_menu.read() == Some("file") { None } else { Some("file") };
                            open_menu.set(next);
                        },
                        "File"
                    }
                    if cur_menu == Some("file") {
                        div { class: "pms-menu-dropdown", onclick: move |e| e.stop_propagation(),
                            button { class: "pms-menu-item", onclick: move |_| { ctx.show_new_booking_modal.set(true); open_menu.set(None); }, "New Reservation" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.refresh(); ctx.notify("info", "Data refreshed."); open_menu.set(None); }, "Refresh Data" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Backup); open_menu.set(None); }, "Backup & Restore..." }
                            button { class: "pms-menu-item", onclick: move |_| {
                                if let Some(tok) = ctx.token_opt() { ctx.svc().logout(&tok); }
                                ctx.token.set(None);
                                ctx.user.set(None);
                                ctx.notice.set(None);
                                open_menu.set(None);
                            }, "Sign Out" }
                        }
                    }
                }
                // Operations
                div { style: "position:relative;",
                    button {
                        class: if cur_menu == Some("ops") { "pms-menu-btn open" } else { "pms-menu-btn" },
                        onclick: move |e| {
                            e.stop_propagation();
                            let next = if *open_menu.read() == Some("ops") { None } else { Some("ops") };
                            open_menu.set(next);
                        },
                        "Operations"
                    }
                    if cur_menu == Some("ops") {
                        div { class: "pms-menu-dropdown", onclick: move |e| e.stop_propagation(),
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Calendar); open_menu.set(None); }, "Calendar View" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::FrontDesk); open_menu.set(None); }, "Check-in / Check-out" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Housekeeping); open_menu.set(None); }, "Housekeeping" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Maintenance); open_menu.set(None); }, "Maintenance" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Billing); open_menu.set(None); }, "Billing & Payment" }
                        }
                    }
                }
                // Reports
                div { style: "position:relative;",
                    button {
                        class: if cur_menu == Some("reports") { "pms-menu-btn open" } else { "pms-menu-btn" },
                        onclick: move |e| {
                            e.stop_propagation();
                            let next = if *open_menu.read() == Some("reports") { None } else { Some("reports") };
                            open_menu.set(next);
                        },
                        "Reports"
                    }
                    if cur_menu == Some("reports") {
                        div { class: "pms-menu-dropdown", onclick: move |e| e.stop_propagation(),
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Reports); open_menu.set(None); }, "Reports Center" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Documents); open_menu.set(None); }, "Print & Documents" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Expenses); open_menu.set(None); }, "Expenses & EOD Closing" }
                        }
                    }
                }
                // Tools
                div { style: "position:relative;",
                    button {
                        class: if cur_menu == Some("tools") { "pms-menu-btn open" } else { "pms-menu-btn" },
                        onclick: move |e| {
                            e.stop_propagation();
                            let next = if *open_menu.read() == Some("tools") { None } else { Some("tools") };
                            open_menu.set(next);
                        },
                        "Tools"
                    }
                    if cur_menu == Some("tools") {
                        div { class: "pms-menu-dropdown", onclick: move |e| e.stop_propagation(),
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Backup); open_menu.set(None); }, "Encrypted Backup" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Logs); open_menu.set(None); }, "Activity & Logs" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Users); open_menu.set(None); }, "User Management" }
                            button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Settings); open_menu.set(None); }, "System Settings" }
                        }
                    }
                }
                // Window
                div { style: "position:relative;",
                    button {
                        class: if cur_menu == Some("window") { "pms-menu-btn open" } else { "pms-menu-btn" },
                        onclick: move |e| {
                            e.stop_propagation();
                            let next = if *open_menu.read() == Some("window") { None } else { Some("window") };
                            open_menu.set(next);
                        },
                        "Window"
                    }
                    if cur_menu == Some("window") {
                        {
                            let sb_on = *ctx.cal_show_sidebar.read();
                            let sm_on = *ctx.cal_show_summary.read();
                            let bk_on = *ctx.cal_show_bookings.read();
                            let lg_on = *ctx.cal_show_legend.read();
                            let lbl_sb = if sb_on { "✓ Calendar Side Panel" } else { "    Calendar Side Panel" };
                            let lbl_sm = if sm_on { "✓ Date Summary" } else { "    Date Summary" };
                            let lbl_bk = if bk_on { "✓ Bookings on Date" } else { "    Bookings on Date" };
                            let lbl_lg = if lg_on { "✓ Status Legend" } else { "    Status Legend" };
                            rsx! {
                                div { class: "pms-menu-dropdown", style: "min-width:205px;", onclick: move |e| e.stop_propagation(),
                                    div { class: "pms-menu-section", "VIEW" }
                                    button {
                                        class: "pms-menu-item",
                                        onclick: move |_| {
                                            let next = !*ctx.cal_show_sidebar.read();
                                            ctx.cal_show_sidebar.set(next);
                                            ctx.open_page(Page::Calendar);
                                            open_menu.set(None);
                                        },
                                        "{lbl_sb}"
                                    }
                                    button {
                                        class: "pms-menu-item",
                                        onclick: move |_| {
                                            let next = !*ctx.cal_show_summary.read();
                                            ctx.cal_show_summary.set(next);
                                            if next { ctx.cal_show_sidebar.set(true); }
                                            ctx.open_page(Page::Calendar);
                                            open_menu.set(None);
                                        },
                                        "{lbl_sm}"
                                    }
                                    button {
                                        class: "pms-menu-item",
                                        onclick: move |_| {
                                            let next = !*ctx.cal_show_bookings.read();
                                            ctx.cal_show_bookings.set(next);
                                            if next { ctx.cal_show_sidebar.set(true); }
                                            ctx.open_page(Page::Calendar);
                                            open_menu.set(None);
                                        },
                                        "{lbl_bk}"
                                    }
                                    button {
                                        class: "pms-menu-item",
                                        onclick: move |_| {
                                            let next = !*ctx.cal_show_legend.read();
                                            ctx.cal_show_legend.set(next);
                                            if next { ctx.cal_show_sidebar.set(true); }
                                            ctx.open_page(Page::Calendar);
                                            open_menu.set(None);
                                        },
                                        "{lbl_lg}"
                                    }
                                    button {
                                        class: "pms-menu-item",
                                        onclick: move |_| {
                                            ctx.cal_show_sidebar.set(true);
                                            ctx.cal_show_summary.set(true);
                                            ctx.cal_show_bookings.set(true);
                                            ctx.cal_show_legend.set(true);
                                            ctx.open_page(Page::Calendar);
                                            open_menu.set(None);
                                        },
                                        "Show All Panels"
                                    }
                                    div { class: "pms-menu-sep" }
                                    button { class: "pms-menu-item", onclick: move |_| { ctx.open_tabs.set(vec![Page::Dashboard]); ctx.page.set(Page::Dashboard); open_menu.set(None); }, "Close Other Tabs" }
                                    button { class: "pms-menu-item", onclick: move |_| { ctx.open_page(Page::Dashboard); open_menu.set(None); }, "Go to Dashboard" }
                                }
                            }
                        }
                    }
                }
                // Help
                div { style: "position:relative;",
                    button {
                        class: if cur_menu == Some("help") { "pms-menu-btn open" } else { "pms-menu-btn" },
                        onclick: move |e| {
                            e.stop_propagation();
                            let next = if *open_menu.read() == Some("help") { None } else { Some("help") };
                            open_menu.set(next);
                        },
                        "Help"
                    }
                    if cur_menu == Some("help") {
                        div { class: "pms-menu-dropdown", onclick: move |e| e.stop_propagation(),
                            button { class: "pms-menu-item", onclick: move |_| { show_about.set(true); open_menu.set(None); }, "About StayCore" }
                        }
                    }
                }
            }

            // 2. Horizontal Icon Ribbon Toolbar (12 icons matching screenshots)
            div { class: "pms-ribbon no-print",
                button { class: if ribbon_is(Page::Dashboard) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Dashboard),
                    PmsIcon { name: "dashboard", size: 22, color: "#1a56db" }
                    "Dashboard"
                }
                button { class: if ribbon_is(Page::Calendar) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Calendar),
                    PmsIcon { name: "calendar", size: 22, color: "#1d4ed8" }
                    "Reservation"
                }
                div { class: "pms-ribbon-sep" }
                button { class: if ribbon_is(Page::FrontDesk) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| { ctx.sub_tab.set("checkin".to_owned()); ctx.open_page(Page::FrontDesk); },
                    PmsIcon { name: "checkin", size: 22, color: "#16a34a" }
                    "Check-In"
                }
                button { class: "pms-ribbon-btn", onclick: move |_| { ctx.sub_tab.set("checkout".to_owned()); ctx.open_page(Page::FrontDesk); },
                    PmsIcon { name: "checkout", size: 22, color: "#dc2626" }
                    "Check-Out"
                }
                div { class: "pms-ribbon-sep" }
                button { class: if ribbon_is(Page::Guests) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Guests),
                    PmsIcon { name: "guests", size: 22, color: "#334155" }
                    "Guests"
                }
                button { class: if ribbon_is(Page::Rooms) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| { ctx.sub_tab.set("list".to_owned()); ctx.open_page(Page::Rooms); },
                    PmsIcon { name: "bed", size: 22, color: "#0369a1" }
                    "Rooms"
                }
                button { class: if ribbon_is(Page::Housekeeping) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Housekeeping),
                    PmsIcon { name: "broom", size: 22, color: "#d97706" }
                    "Housekeeping"
                }
                button { class: if ribbon_is(Page::Maintenance) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Maintenance),
                    PmsIcon { name: "wrench", size: 22, color: "#475569" }
                    "Maintenance"
                }
                div { class: "pms-ribbon-sep" }
                button { class: if ribbon_is(Page::Billing) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| { ctx.sub_tab.set("invoices".to_owned()); ctx.open_page(Page::Billing); },
                    PmsIcon { name: "billing", size: 22, color: "#1d4ed8" }
                    "Billing"
                }
                button { class: if ribbon_is(Page::Reports) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Reports),
                    PmsIcon { name: "reports", size: 22, color: "#1e3a8a" }
                    "Reports"
                }
                button { class: if ribbon_is(Page::Backup) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Backup),
                    PmsIcon { name: "backup", size: 22, color: "#1e40af" }
                    "Backup"
                }
                button { class: if ribbon_is(Page::Settings) { "pms-ribbon-btn active" } else { "pms-ribbon-btn" }, onclick: move |_| ctx.open_page(Page::Settings),
                    PmsIcon { name: "settings", size: 22, color: "#334155" }
                    "Settings"
                }
            }

            // 3. Body: Left Tree Sidebar + Right Tabbed Workspace
            div { class: "pms-body",
                aside { class: "pms-sidebar no-print",
                    // Blue branded StayCore header card
                    div { class: "pms-brand-card",
                        img {
                            src: "{APP_ICON_DATA_URL}",
                            alt: "StayCore",
                            style: "width:36px; height:36px; border-radius:7px; object-fit:contain; flex-shrink:0; box-shadow:0 2px 6px rgba(0,0,0,0.18);"
                        }
                        div {
                            div { class: "pms-brand-title", "StayCore" }
                            div { class: "pms-brand-sub", "Hospitality Management System" }
                        }
                    }

                    // Tree Menu
                    div { class: "pms-tree",
                        button { class: if active_page == Page::Dashboard { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Dashboard),
                            PmsIcon { name: "dashboard", size: 15, color: "#1a56db" }
                            "Dashboard"
                        }

                        // Reservation Tree Group
                        button { class: "pms-nav-item", onclick: move |_| { let cur = *exp_res.read(); exp_res.set(!cur); },
                            span { style: "width:10px; font-size:9px; color:#64748b;", if res_expanded { "▼" } else { "▶" } }
                            PmsIcon { name: "calendar", size: 15, color: "#1d4ed8" }
                            "Reservation"
                        }
                        if res_expanded {
                            button { class: "pms-nav-item pms-nav-child", onclick: move |_| ctx.show_new_booking_modal.set(true),
                                PmsIcon { name: "calendar", size: 13, color: "#16a34a" }
                                "New Reservation"
                            }
                            button { class: if active_page == Page::Reservations { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| ctx.open_page(Page::Reservations),
                                PmsIcon { name: "log", size: 13, color: "#334155" }
                                "Reservation List"
                            }
                            button { class: if active_page == Page::Calendar { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| ctx.open_page(Page::Calendar),
                                PmsIcon { name: "calendar", size: 13, color: "#1d4ed8" }
                                "Calendar View"
                            }
                        }

                        button { class: if active_page == Page::Guests { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Guests),
                            PmsIcon { name: "guests", size: 15, color: "#334155" }
                            "Guest Management"
                        }

                        // Room Management Tree Group
                        button { class: "pms-nav-item", onclick: move |_| { let cur = *exp_rooms.read(); exp_rooms.set(!cur); },
                            span { style: "width:10px; font-size:9px; color:#64748b;", if rooms_expanded { "▼" } else { "▶" } }
                            PmsIcon { name: "bed", size: 15, color: "#0369a1" }
                            "Room Management"
                        }
                        if rooms_expanded {
                            button { class: if active_page == Page::Rooms && (active_sub.is_empty() || active_sub == "list") { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("list".to_owned()); ctx.open_page(Page::Rooms); },
                                PmsIcon { name: "bed", size: 13, color: "#0369a1" }
                                "Room List"
                            }
                            button { class: if active_page == Page::Rooms && active_sub == "types" { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("types".to_owned()); ctx.open_page(Page::Rooms); },
                                PmsIcon { name: "tag", size: 13, color: "#6d28d9" }
                                "Room Types"
                            }
                            button { class: if active_page == Page::Rooms && active_sub == "plan" { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("plan".to_owned()); ctx.open_page(Page::Rooms); },
                                PmsIcon { name: "hotel", size: 13, color: "#0f766e" }
                                "Room Plan (Floor)"
                            }
                            button { class: if active_page == Page::Rooms && active_sub == "status" { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("status".to_owned()); ctx.open_page(Page::Rooms); },
                                PmsIcon { name: "dashboard", size: 13, color: "#15803d" }
                                "Room Status"
                            }
                        }

                        button { class: if active_page == Page::Pricing { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Pricing),
                            PmsIcon { name: "tag", size: 15, color: "#475569" }
                            "Rate & Pricing"
                        }
                        button { class: if active_page == Page::FrontDesk { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::FrontDesk),
                            PmsIcon { name: "checkin", size: 15, color: "#16a34a" }
                            "Check-in / Check-out"
                        }
                        button { class: if active_page == Page::Housekeeping { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Housekeeping),
                            PmsIcon { name: "broom", size: 15, color: "#d97706" }
                            "Housekeeping"
                        }
                        button { class: if active_page == Page::Maintenance { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Maintenance),
                            PmsIcon { name: "wrench", size: 15, color: "#475569" }
                            "Maintenance"
                        }
                        button { class: if active_page == Page::Inventory { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Inventory),
                            PmsIcon { name: "box", size: 15, color: "#475569" }
                            "Inventory"
                        }
                        button { class: if active_page == Page::Expenses { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Expenses),
                            PmsIcon { name: "coins", size: 15, color: "#b45309" }
                            "Expenses"
                        }

                        // Billing & Payment Tree Group
                        button { class: "pms-nav-item", onclick: move |_| { let cur = *exp_billing.read(); exp_billing.set(!cur); },
                            span { style: "width:10px; font-size:9px; color:#64748b;", if billing_expanded { "▼" } else { "▶" } }
                            PmsIcon { name: "billing", size: 15, color: "#1d4ed8" }
                            "Billing & Payment"
                        }
                        if billing_expanded {
                            button { class: if active_page == Page::Billing && (active_sub.is_empty() || active_sub == "invoices") { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("invoices".to_owned()); ctx.open_page(Page::Billing); },
                                PmsIcon { name: "billing", size: 13, color: "#1d4ed8" }
                                "Invoices / Billing"
                            }
                            button { class: if active_page == Page::Billing && active_sub == "payments" { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("payments".to_owned()); ctx.open_page(Page::Billing); },
                                PmsIcon { name: "coins", size: 13, color: "#15803d" }
                                "Payments"
                            }
                            button { class: if active_page == Page::Billing && active_sub == "transactions" { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("transactions".to_owned()); ctx.open_page(Page::Billing); },
                                PmsIcon { name: "log", size: 13, color: "#334155" }
                                "Payment Transactions"
                            }
                            button { class: if active_page == Page::Billing && active_sub == "refunds" { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("refunds".to_owned()); ctx.open_page(Page::Billing); },
                                PmsIcon { name: "checkout", size: 13, color: "#b91c1c" }
                                "Refunds"
                            }
                            button { class: if active_page == Page::Billing && active_sub == "folio" { "pms-nav-item pms-nav-child active" } else { "pms-nav-item pms-nav-child" }, onclick: move |_| { ctx.sub_tab.set("folio".to_owned()); ctx.open_page(Page::Billing); },
                                PmsIcon { name: "log", size: 13, color: "#6d28d9" }
                                "Folio (Guest Charges)"
                            }
                        }

                        button { class: if active_page == Page::Reports { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Reports),
                            PmsIcon { name: "reports", size: 15, color: "#1e3a8a" }
                            "Reports"
                        }
                        button { class: if active_page == Page::Documents { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Documents),
                            PmsIcon { name: "print", size: 15, color: "#334155" }
                            "Print & Documents"
                        }
                        button { class: if active_page == Page::Backup { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Backup),
                            PmsIcon { name: "backup", size: 15, color: "#1e40af" }
                            "Backup & Restore"
                        }
                        button { class: if active_page == Page::Logs { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Logs),
                            PmsIcon { name: "log", size: 15, color: "#475569" }
                            "Logs"
                        }
                        button { class: if active_page == Page::Users { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Users),
                            PmsIcon { name: "guests", size: 15, color: "#334155" }
                            "User Management"
                        }
                        button { class: if active_page == Page::Settings { "pms-nav-item active" } else { "pms-nav-item" }, onclick: move |_| ctx.open_page(Page::Settings),
                            PmsIcon { name: "settings", size: 15, color: "#334155" }
                            "System Settings"
                        }
                    }

                    // Bottom Status Card (clean branding, no technical filenames)
                    div { class: "pms-db-status",
                        div { class: "pms-db-row",
                            span { class: "pms-dot-green" }
                            strong { "System : Ready" }
                        }
                        div { class: "pms-db-row",
                            PmsIcon { name: "settings", size: 12, color: "#475569" }
                            "Mode : Offline (Local)"
                        }
                    }
                }

                // Document Tabbed Workspace
                section { class: "pms-workspace",
                    div { class: "pms-doc-tabs no-print",
                        for t in tabs {
                            div {
                                class: if t == active_page { "pms-doc-tab active" } else { "pms-doc-tab" },
                                onclick: move |_| {
                                    ctx.notice.set(None);
                                    ctx.page.set(t);
                                },
                                span { "{t.tab_label()}" }
                                button {
                                    class: "pms-doc-close",
                                    onclick: move |e| {
                                        e.stop_propagation();
                                        ctx.close_tab(t);
                                    },
                                    "×"
                                }
                            }
                        }
                    }

                    main { class: "pms-page",
                        if let Some(n) = notice {
                            Alert { variant: n.variant, message: n.message }
                        }
                        match active_page {
                            Page::Dashboard => rsx! { DashboardView {} },
                            Page::Calendar => rsx! { CalendarView {} },
                            Page::Reservations => rsx! { ReservationsView {} },
                            Page::Guests => rsx! { GuestsView {} },
                            Page::Rooms => rsx! { RoomsView {} },
                            Page::Pricing => rsx! { PricingView {} },
                            Page::FrontDesk => rsx! { FrontDeskView {} },
                            Page::Housekeeping => rsx! { HousekeepingView {} },
                            Page::Maintenance => rsx! { MaintenanceView {} },
                            Page::Inventory => rsx! { InventoryView {} },
                            Page::Expenses => rsx! { ExpensesView {} },
                            Page::Billing => rsx! { BillingView {} },
                            Page::Reports => rsx! { ReportsView {} },
                            Page::Documents => rsx! { DocumentsView {} },
                            Page::Backup => rsx! { BackupView {} },
                            Page::Logs => rsx! { LogsView {} },
                            Page::Users => rsx! { UsersView {} },
                            Page::Settings => rsx! { SettingsView {} },
                        }
                    }
                }
            }

            // 4. Bottom Windows Status Bar
            footer { class: "pms-statusbar no-print",
                span { "Ready" }
                div { class: "pms-row", style: "gap:14px;",
                    span { "● {user_label}" }
                    span { "|" }
                    span { "{prop_label}" }
                }
            }

            if show_new_bk {
                NewReservationModal {}
            }

            if *show_about.read() {
                AboutStayCoreModal {
                    on_close: move |_| show_about.set(false),
                }
            }
        }
    }
}

fn format_bytes_mb(bytes: u64) -> String {
    let tenths = bytes
        .saturating_mul(10)
        .saturating_add(524_288)
        / 1_048_576;
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

#[component]
fn AboutStayCoreModal(on_close: EventHandler<()>) -> Element {
    let ctx = use_context::<AppCtx>();
    let initial_repo = ctx.svc().get_update_repo();
    let mut saved_repo = use_signal(move || initial_repo.clone());
    let mut repo_input = use_signal(move || saved_repo.read().clone());
    let mut show_repo_editor = use_signal(move || saved_repo.read().is_empty());

    let mut checking = use_signal(|| false);
    let mut downloading = use_signal(|| false);
    let mut status_msg = use_signal(|| Option::<(&'static str, String)>::None);
    let mut update_info = use_signal(|| Option::<staycore_app::updater::UpdateInfoDto>::None);
    let mut downloaded = use_signal(|| Option::<staycore_app::updater::UpdateDownloadResultDto>::None);

    let cur_repo = saved_repo.read().clone();
    let is_checking = *checking.read();
    let is_downloading = *downloading.read();
    let info_opt = update_info.read().clone();
    let dl_opt = downloaded.read().clone();
    let msg_opt = status_msg.read().clone();

    rsx! {
        div { class: "pms-dialog-backdrop",
            div { class: "pms-dialog", style: "max-width:540px; max-height:92vh; overflow-y:auto; gap:10px;",
                div { class: "pms-card-head",
                    h3 { class: "pms-card-title", "About StayCore" }
                    button { class: "pms-btn", onclick: move |_| on_close.call(()), "Close" }
                }
                p { style: "margin:0;",
                    strong { "StayCore v{staycore_app::APP_DISPLAY_VERSION}" }
                    " — Offline Hospitality Management System."
                }
                p { style: "margin:0; font-size:12px; color:#475569;",
                    "Manage reservations, guests, rooms, billing, reports, and encrypted backups securely on your local computer — no internet required."
                }

                // Software Updates from GitHub (manual, user-initiated only)
                div {
                    style: "border:1px solid #cbd5e1; border-radius:8px; background:#f8fafc; padding:11px 12px; display:flex; flex-direction:column; gap:8px;",
                    div { style: "display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap;",
                        div { style: "display:flex; align-items:center; gap:7px;",
                            strong { style: "font-size:12.5px; color:#0f2c59;", "Software Updates" }
                            span {
                                style: "font-size:10.5px; font-weight:600; color:#1e40af; background:#dbeafe; border:1px solid #bfdbfe; border-radius:999px; padding:1px 7px;",
                                "v{staycore_app::APP_DISPLAY_VERSION}"
                            }
                        }
                        button {
                            class: "pms-btn primary",
                            disabled: is_checking || is_downloading,
                            onclick: move |_| {
                                let repo = saved_repo.read().trim().to_owned();
                                if repo.is_empty() {
                                    show_repo_editor.set(true);
                                    status_msg.set(Some(("warn", "Please enter the GitHub repository (example: khightfox/StayCore) and click Save first.".to_owned())));
                                    return;
                                }
                                checking.set(true);
                                status_msg.set(None);
                                update_info.set(None);
                                downloaded.set(None);
                                let (tx, rx) = tokio::sync::oneshot::channel();
                                std::thread::spawn(move || {
                                    let _ = tx.send(staycore_app::updater::check_github_update(&repo));
                                });
                                spawn(async move {
                                    match rx.await {
                                        Ok(Ok(info)) => {
                                            if !info.update_available {
                                                status_msg.set(Some(("success", format!("You are using the latest version (v{}).", info.current_version))));
                                            }
                                            update_info.set(Some(info));
                                        }
                                        Ok(Err(err)) => {
                                            status_msg.set(Some(("error", err)));
                                        }
                                        Err(_) => {
                                            status_msg.set(Some(("error", "Update check was interrupted. Please try again.".to_owned())));
                                        }
                                    }
                                    checking.set(false);
                                });
                            },
                            if is_checking { "Checking..." } else { "Check for Updates" }
                        }
                    }

                    div { style: "display:flex; align-items:center; justify-content:space-between; gap:8px; font-size:11px; color:#64748b; flex-wrap:wrap;",
                        span {
                            if cur_repo.is_empty() {
                                "Source: Not set — checks GitHub only when you click above."
                            } else {
                                "Source: GitHub ({cur_repo}) — checks only when you click above."
                            }
                        }
                        button {
                            class: "pms-btn",
                            style: "font-size:10.5px; padding:2px 8px; min-height:0;",
                            onclick: move |_| {
                                let next = !*show_repo_editor.read();
                                if next {
                                    let cur = saved_repo.read().clone();
                                    repo_input.set(cur);
                                }
                                show_repo_editor.set(next);
                            },
                            if *show_repo_editor.read() { "Hide" } else { "Change" }
                        }
                    }

                    if *show_repo_editor.read() {
                        div { style: "display:flex; gap:6px; align-items:center; flex-wrap:wrap;",
                            input {
                                class: "pms-input",
                                style: "flex:1; min-width:200px; font-size:12px;",
                                placeholder: "khightfox/StayCore",
                                value: "{repo_input}",
                                oninput: move |e| repo_input.set(e.value()),
                            }
                            button {
                                class: "pms-btn",
                                onclick: move |_| {
                                    let raw = repo_input.read().clone();
                                    match ctx.svc().save_update_repo(&raw) {
                                        Ok(norm) => {
                                            saved_repo.set(norm.clone());
                                            repo_input.set(norm.clone());
                                            show_repo_editor.set(norm.is_empty());
                                            status_msg.set(Some(("success", if norm.is_empty() {
                                                "Update source cleared.".to_owned()
                                            } else {
                                                format!("Saved update source: {norm}")
                                            })));
                                        }
                                        Err(e) => {
                                            status_msg.set(Some(("error", e.to_string())));
                                        }
                                    }
                                },
                                "Save"
                            }
                        }
                        span { style: "font-size:10.5px; color:#64748b;",
                            "Enter the official GitHub project name as owner/repo (for example: khightfox/StayCore)."
                        }
                    }

                    if let Some((variant, msg)) = msg_opt {
                        div {
                            class: match variant {
                                "success" => "pms-alert c-green",
                                "warn" => "pms-alert c-amber",
                                _ => "pms-alert c-red",
                            },
                            style: "font-size:11.5px; padding:7px 10px;",
                            "{msg}"
                        }
                    }

                    if let Some(info) = info_opt {
                        if info.update_available {
                            div {
                                style: "border:1px solid #86efac; background:#f0fdf4; border-radius:6px; padding:9px 10px; display:flex; flex-direction:column; gap:6px;",
                                div { style: "display:flex; justify-content:space-between; align-items:center; gap:8px; flex-wrap:wrap;",
                                    strong { style: "font-size:12px; color:#166534;",
                                        "New version available: v{info.latest_version}"
                                    }
                                    if !info.published_at.is_empty() {
                                        span { style: "font-size:10.5px; color:#15803d;", "{info.published_at}" }
                                    }
                                }
                                if !info.release_title.is_empty() {
                                    div { style: "font-size:11.5px; font-weight:600; color:#14532d;", "{info.release_title}" }
                                }
                                if !info.release_notes.is_empty() {
                                    div {
                                        style: "font-size:11px; color:#334155; background:#ffffff; border:1px solid #dcfce7; border-radius:5px; padding:6px 8px; max-height:90px; overflow-y:auto; white-space:pre-wrap;",
                                        "{info.release_notes}"
                                    }
                                }
                                span { style: "font-size:10.5px; color:#92400e;",
                                    "Tip: Create a backup in Backup & Restore before installing any update."
                                }

                                if let Some(dl) = dl_opt {
                                    div {
                                        style: "background:#ffffff; border:1px solid #86efac; border-radius:5px; padding:7px 9px; display:flex; flex-direction:column; gap:6px; font-size:11px;",
                                        strong { style: "color:#166534;",
                                            if dl.checksum_verified == Some(true) {
                                                "Download complete and verified ({format_bytes_mb(dl.size_bytes)})."
                                            } else {
                                                "Download complete ({format_bytes_mb(dl.size_bytes)})."
                                            }
                                        }
                                        span { style: "color:#475569; word-break:break-all;", "{dl.file_path}" }
                                        div { style: "display:flex; gap:6px; flex-wrap:wrap;",
                                            button {
                                                class: "pms-btn primary",
                                                onclick: move |_| {
                                                    if let Err(err) = staycore_app::updater::launch_downloaded_installer(&dl.file_path) {
                                                        status_msg.set(Some(("error", err)));
                                                    } else {
                                                        status_msg.set(Some(("success", "Installer opened. Follow the setup steps to finish updating.".to_owned())));
                                                    }
                                                },
                                                "Install Now"
                                            }
                                            button {
                                                class: "pms-btn",
                                                onclick: {
                                                    let u = info.release_url.clone();
                                                    move |_| {
                                                        if let Err(err) = staycore_app::updater::open_github_url(&u) {
                                                            status_msg.set(Some(("error", err)));
                                                        }
                                                    }
                                                },
                                                "Open Release Page"
                                            }
                                        }
                                    }
                                } else {
                                    div { style: "display:flex; gap:6px; align-items:center; flex-wrap:wrap;",
                                        if let (Some(dl_url), Some(dl_name)) = (info.installer_url.clone(), info.installer_name.clone()) {
                                            button {
                                                class: "pms-btn primary",
                                                disabled: is_downloading,
                                                onclick: {
                                                    let sha = info.expected_sha256.clone();
                                                    move |_| {
                                                        downloading.set(true);
                                                        status_msg.set(None);
                                                        let u = dl_url.clone();
                                                        let n = dl_name.clone();
                                                        let s = sha.clone();
                                                        let (tx, rx) = tokio::sync::oneshot::channel();
                                                        std::thread::spawn(move || {
                                                            let _ = tx.send(staycore_app::updater::download_github_update(
                                                                &u,
                                                                &n,
                                                                s.as_deref(),
                                                            ));
                                                        });
                                                        spawn(async move {
                                                            match rx.await {
                                                                Ok(Ok(res)) => downloaded.set(Some(res)),
                                                                Ok(Err(err)) => status_msg.set(Some(("error", err))),
                                                                Err(_) => status_msg.set(Some(("error", "Download was interrupted. Please try again.".to_owned()))),
                                                            }
                                                            downloading.set(false);
                                                        });
                                                    }
                                                },
                                                if is_downloading {
                                                    "Downloading..."
                                                } else if let Some(sz) = info.installer_size_bytes {
                                                    "Download Update ({format_bytes_mb(sz)})"
                                                } else {
                                                    "Download Update"
                                                }
                                            }
                                        }
                                        button {
                                            class: "pms-btn",
                                            onclick: {
                                                let u = info.release_url.clone();
                                                move |_| {
                                                    if let Err(err) = staycore_app::updater::open_github_url(&u) {
                                                        status_msg.set(Some(("error", err)));
                                                    }
                                                }
                                            },
                                            "Open Release Page"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div { class: "pms-alert c-blue", style: "flex-direction:column; align-items:center; gap:7px; text-align:center; padding:10px 12px;",
                    strong { style: "font-size:12.5px;", "Free & Open Source (MIT License) — Support Development" }
                    span { style: "font-size:11.5px; color:#1e3a8a;", "If StayCore helps your business, voluntary donations help keep updates and fixes going!" }
                    img {
                        src: "{DONATE_QR_DATA_URL}",
                        alt: "DuitNow QR — IDWON BIN SIBIN",
                        style: "width:185px; height:auto; border-radius:8px; border:1px solid #bfdbfe; background:#ffffff; padding:4px; box-shadow:0 2px 8px rgba(15,35,70,0.08);"
                    }
                    span { style: "font-size:11px; font-weight:700; color:#0f2c59;", "Touch 'n Go eWallet / DuitNow QR · IDWON BIN SIBIN" }
                    span { style: "font-size:10.5px; color:#475569;", "Please confirm the recipient name before completing any transfer. International users: GitHub Sponsors (see docs\\DONATE.md)." }
                }
            }
        }
    }
}
