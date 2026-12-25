//! Shared in-memory UI state connecting all Desktop PMS screens directly to `Arc<StayCoreApp>`.

use dioxus::prelude::*;
use staycore_app::dto::{
    AuditEventDto, BackupHistoryDto, CurrencyDto, DashboardSummaryDto, ExpenseDto, FloorDto,
    GuestDto, HousekeepingTaskDto, InventoryItemDto, InvoiceDto, MaintenanceRequestDto, PaymentDto,
    PropertyDto, RefundDto, ReservationDto, RoomDto, RoomTypeDto, UserDto,
};
use staycore_app::StayCoreApp;
use staycore_config::EnvironmentWarning;
use std::sync::Arc;

/// All sidebar / ribbon screens matching the 4 reference screenshots exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Screenshot 3: Executive Dashboard.
    Dashboard,
    /// Screenshot 1: Reservation Calendar (Monthly / Weekly / Daily / Yearly).
    Calendar,
    /// Reservation List & New Reservation.
    Reservations,
    /// Guest Management.
    Guests,
    /// Screenshot 2: Room Management (Room List / Room Types / Room Plan / Room Status).
    Rooms,
    /// Rate & Pricing / Tax Rules.
    Pricing,
    /// Front Desk Check-in / Check-out.
    FrontDesk,
    /// Housekeeping.
    Housekeeping,
    /// Maintenance.
    Maintenance,
    /// Inventory.
    Inventory,
    /// Expenses & Daily Cash Closing.
    Expenses,
    /// Screenshot 4: Billing & Payment (Invoices / Payments / Transactions / Refunds / Folio).
    Billing,
    /// Reports & Analytics Center.
    Reports,
    /// Print & Documents Center (Invoices, Receipts, Quick Reports, Saved Files).
    Documents,
    /// Encrypted Backup & Restore (.scbak, Option B).
    Backup,
    /// Text Log Explorer.
    Logs,
    /// User & Role Management.
    Users,
    /// System Settings & Health.
    Settings,
}

impl Page {
    /// Label displayed in document tab & status headers.
    #[must_use]
    pub const fn tab_label(self) -> &'static str {
        match self {
            Self::Dashboard => "Dashboard",
            Self::Calendar => "Calendar View",
            Self::Reservations => "Reservation List",
            Self::Guests => "Guest Management",
            Self::Rooms => "Room Management",
            Self::Pricing => "Rate & Pricing",
            Self::FrontDesk => "Check-in / Check-out",
            Self::Housekeeping => "Housekeeping",
            Self::Maintenance => "Maintenance",
            Self::Inventory => "Inventory",
            Self::Expenses => "Expenses",
            Self::Billing => "Billing & Payment",
            Self::Reports => "Reports",
            Self::Documents => "Print & Documents",
            Self::Backup => "Backup & Restore",
            Self::Logs => "Logs",
            Self::Users => "User Management",
            Self::Settings => "System Settings",
        }
    }
}

/// Toast / inline alert banner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// `"success"`, `"error"`, `"warn"`, or `"info"`.
    pub variant: &'static str,
    /// Human-readable message.
    pub message: String,
}

/// Reactive Copy context shared across every screen.
#[derive(Clone, Copy)]
pub struct AppCtx {
    /// Direct in-process handle to `StayCoreApp`.
    pub app: Signal<Arc<StayCoreApp>>,
    /// Whether initial admin setup is completed.
    pub setup_done: Signal<bool>,
    /// Active session token in memory.
    pub token: Signal<Option<String>>,
    /// Active authenticated user.
    pub user: Signal<Option<UserDto>>,
    /// One-time recovery codes shown once after setup.
    pub recovery_codes: Signal<Option<Vec<String>>>,
    /// Remembered login username (Pilihan B: never remembers password).
    pub remembered_username: Signal<Option<String>>,
    /// Host environment warnings (e.g. Windows 10 EOL).
    pub warnings: Signal<Vec<EnvironmentWarning>>,
    /// Active document tab.
    pub page: Signal<Page>,
    /// Open document tabs shown in the tab strip.
    pub open_tabs: Signal<Vec<Page>>,
    /// Selected property filter (`None` = All Properties).
    pub active_property_id: Signal<Option<String>>,
    /// Inline notification banner.
    pub notice: Signal<Option<Notice>>,
    /// Active sub-tab hint for pages with inner tabs (e.g. `"types"`, `"plan"`, `"payments"`).
    pub sub_tab: Signal<String>,
    /// Triggers the New Reservation modal globally (from Quick Actions / Calendar / Sidebar).
    pub show_new_booking_modal: Signal<bool>,
    /// Calendar right-hand side panel visible flag.
    pub cal_show_sidebar: Signal<bool>,
    /// Calendar "Date Summary" dropdown card expanded flag.
    pub cal_show_summary: Signal<bool>,
    /// Calendar "Bookings on Date" dropdown card expanded flag.
    pub cal_show_bookings: Signal<bool>,
    /// Calendar "Status Legend" dropdown card expanded flag.
    pub cal_show_legend: Signal<bool>,

    // Live SQLite slices reloaded on every mutation.
    /// Currencies.
    pub currencies: Signal<Vec<CurrencyDto>>,
    /// Properties.
    pub properties: Signal<Vec<PropertyDto>>,
    /// Building floors.
    pub floors: Signal<Vec<FloorDto>>,
    /// Room types.
    pub room_types: Signal<Vec<RoomTypeDto>>,
    /// Rooms.
    pub rooms: Signal<Vec<RoomDto>>,
    /// Guests.
    pub guests: Signal<Vec<GuestDto>>,
    /// Reservations.
    pub reservations: Signal<Vec<ReservationDto>>,
    /// Invoices.
    pub invoices: Signal<Vec<InvoiceDto>>,
    /// Payments.
    pub payments: Signal<Vec<PaymentDto>>,
    /// Refunds.
    pub refunds: Signal<Vec<RefundDto>>,
    /// Housekeeping tasks.
    pub hk_tasks: Signal<Vec<HousekeepingTaskDto>>,
    /// Maintenance requests.
    pub maint_reqs: Signal<Vec<MaintenanceRequestDto>>,
    /// Inventory items.
    pub inventory: Signal<Vec<InventoryItemDto>>,
    /// Expenses.
    pub expenses: Signal<Vec<ExpenseDto>>,
    /// Dashboard summary.
    pub dashboard: Signal<Option<DashboardSummaryDto>>,
    /// Recent audit events for Dashboard activity feed.
    pub activities: Signal<Vec<AuditEventDto>>,
    /// Backup history.
    pub backup_history: Signal<Vec<BackupHistoryDto>>,
}

impl AppCtx {
    /// Clones `Arc<StayCoreApp>` without holding a Signal borrow.
    #[must_use]
    pub fn svc(&self) -> Arc<StayCoreApp> {
        self.app.read().clone()
    }

    /// Clones active session token without holding a Signal borrow.
    #[must_use]
    pub fn token_opt(&self) -> Option<String> {
        self.token.read().clone()
    }

    /// Checks whether current user holds a backend RBAC permission code.
    #[must_use]
    pub fn has_perm(&self, perm: &str) -> bool {
        self.user
            .read()
            .as_ref()
            .is_some_and(|u| u.permissions.iter().any(|p| p == perm))
    }

    /// Navigates to a page and opens its document tab if not already open.
    pub fn open_page(&mut self, target: Page) {
        self.notice.set(None);
        let mut tabs = self.open_tabs.read().clone();
        if !tabs.contains(&target) {
            tabs.push(target);
            self.open_tabs.set(tabs);
        }
        self.page.set(target);
    }

    /// Closes an open document tab (keeping at least Dashboard open).
    pub fn close_tab(&mut self, target: Page) {
        let mut tabs = self.open_tabs.read().clone();
        if tabs.len() <= 1 {
            return;
        }
        tabs.retain(|t| *t != target);
        if *self.page.read() == target {
            self.page.set(*tabs.last().unwrap_or(&Page::Dashboard));
        }
        self.open_tabs.set(tabs);
    }

    /// Shows an inline feedback message.
    pub fn notify(&mut self, variant: &'static str, msg: impl Into<String>) {
        self.notice.set(Some(Notice {
            variant,
            message: msg.into(),
        }));
    }

    /// Returns the name of the active property filter (or `"All Properties"`).
    #[must_use]
    pub fn active_property_label(&self) -> String {
        let pid = self.active_property_id.read().clone();
        match pid {
            Some(id) => self
                .properties
                .read()
                .iter()
                .find(|p| p.id == id)
                .map_or_else(|| "All Properties".to_owned(), |p| p.name.clone()),
            None => self
                .properties
                .read()
                .first()
                .filter(|_| self.properties.read().len() == 1)
                .map_or_else(|| "All Properties".to_owned(), |p| p.name.clone()),
        }
    }

    /// Reloads all live slices from SQLite via `StayCoreApp`.
    pub fn refresh(&mut self) {
        let Some(tok) = self.token_opt() else { return };
        let pid = self.active_property_id.read().clone();
        let p = pid.as_deref();
        let svc = self.svc();
        if let Ok(v) = svc.list_currencies(&tok) {
            self.currencies.set(v);
        }
        if let Ok(v) = svc.list_properties(&tok) {
            self.properties.set(v);
        }
        if let Ok(v) = svc.list_floors(&tok, p) {
            self.floors.set(v);
        }
        if let Ok(v) = svc.list_room_types(&tok, p) {
            self.room_types.set(v);
        }
        if let Ok(v) = svc.list_rooms(&tok, p) {
            self.rooms.set(v);
        }
        if let Ok(v) = svc.list_guests(&tok, None) {
            self.guests.set(v);
        }
        if let Ok(v) = svc.list_reservations(&tok, p) {
            self.reservations.set(v);
        }
        if let Ok(v) = svc.list_invoices(&tok, p) {
            self.invoices.set(v);
        }
        if let Ok(v) = svc.list_payments(&tok, p) {
            self.payments.set(v);
        }
        if let Ok(v) = svc.list_refunds(&tok, p) {
            self.refunds.set(v);
        }
        if let Ok(v) = svc.list_housekeeping_tasks(&tok, p) {
            self.hk_tasks.set(v);
        }
        if let Ok(v) = svc.list_maintenance_requests(&tok, p) {
            self.maint_reqs.set(v);
        }
        if let Ok(v) = svc.list_inventory(&tok, p) {
            self.inventory.set(v);
        }
        if let Ok(v) = svc.list_expenses(&tok, p) {
            self.expenses.set(v);
        }
        if let Ok(v) = svc.dashboard_summary(&tok, p) {
            self.dashboard.set(Some(v));
        }
        if let Ok(v) = svc.list_recent_audit_events(&tok, p, 8) {
            self.activities.set(v);
        }
        if let Ok(v) = svc.list_backup_history(&tok) {
            self.backup_history.set(v);
        }
    }
}
