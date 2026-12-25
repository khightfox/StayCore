//! Shared formatting, status pills & alert helpers matching the 4 reference screenshots.

use dioxus::prelude::*;

/// Formats integer minor units cleanly (e.g. `126000` -> `"1,260.00"` or `"RM 1,260.00"`).
#[must_use]
pub fn format_minor(amount_minor: i64, currency: &str, exponent: u8) -> String {
    let neg = amount_minor < 0;
    let abs = amount_minor.unsigned_abs();
    let sign = if neg { "-" } else { "" };
    let num_str = if exponent == 0 {
        with_commas(u128::from(abs))
    } else {
        let scale = 10u128.pow(u32::from(exponent));
        let whole = with_commas(u128::from(abs) / scale);
        let frac = u128::from(abs) % scale;
        format!("{whole}.{frac:0width$}", width = exponent as usize)
    };
    if currency.is_empty() {
        format!("{sign}{num_str}")
    } else {
        let sym = if currency == "MYR" { "RM" } else { currency };
        format!("{sym} {sign}{num_str}")
    }
}

fn with_commas(n: u128) -> String {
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

/// Formats basis points (`7800` -> `"78%"`).
#[must_use]
pub fn format_bp_whole(bp: i64) -> String {
    format!("{}%", bp / 100)
}

/// Parses decimal text like `"150.00"` into exact integer minor units (`15000`).
#[must_use]
pub fn parse_decimal_minor(raw: &str, exponent: usize) -> Option<i64> {
    let clean = raw.trim().replace(',', "");
    if clean.is_empty() {
        return None;
    }
    let (whole, frac) = match clean.split_once('.') {
        Some((w, f)) => (w, f),
        None => (clean.as_str(), ""),
    };
    if !whole.chars().all(|c| c.is_ascii_digit()) || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut padded = String::from(frac);
    while padded.len() < exponent {
        padded.push('0');
    }
    padded.truncate(exponent);
    format!("{whole}{padded}").parse::<i64>().ok()
}

/// Parses FX rate string (e.g. `"4.45"`) into `10^8` integer scale.
#[must_use]
pub fn parse_fx_scaled(raw: &str) -> Option<i64> {
    parse_decimal_minor(raw, 8).filter(|v| *v > 0)
}

/// Returns pastel class + label for a room status.
#[must_use]
pub fn room_pill(status: &str) -> (&'static str, &'static str) {
    match status {
        "occupied" => ("c-green", "Occupied"),
        "available" => ("c-sky", "Available"),
        "reserved" => ("c-purple", "Reserved"),
        "cleaning" => ("c-yellow", "Cleaning"),
        "maintenance" => ("c-red", "Maintenance"),
        "out_of_service" => ("c-gray", "Out of Service"),
        _ => ("c-gray", "Available"),
    }
}

/// Returns pastel class + label for a reservation status.
#[must_use]
pub fn res_pill(status: &str) -> (&'static str, &'static str) {
    match status {
        "confirmed" => ("c-green", "Confirmed"),
        "checked_in" => ("c-blue", "Checked-in"),
        "completed" => ("c-yellow", "Checked-out"),
        "pending" => ("c-purple", "Pending"),
        "cancelled" => ("c-red", "Cancelled"),
        "no_show" => ("c-gray", "No-show"),
        _ => ("c-gray", "Confirmed"),
    }
}

/// Returns pastel class + label for a payment status.
#[must_use]
pub fn pay_pill(status: &str) -> (&'static str, &'static str) {
    match status {
        "fully_paid" => ("c-green", "Paid"),
        "partial" | "partial_payment" => ("c-yellow", "Partial"),
        "unpaid" => ("c-red", "Unpaid"),
        "refunded" => ("c-blue", "Refunded"),
        _ => ("c-gray", "Unpaid"),
    }
}

/// Color-coded room badge.
#[component]
pub fn RoomBadge(status: String) -> Element {
    let (cls, lbl) = room_pill(&status);
    rsx! { span { class: "pms-badge {cls}", "{lbl}" } }
}

/// Color-coded booking badge.
#[component]
pub fn BookingBadge(status: String) -> Element {
    let (cls, lbl) = res_pill(&status);
    rsx! { span { class: "pms-badge {cls}", "{lbl}" } }
}

/// Color-coded payment badge.
#[component]
pub fn PaymentBadge(status: String) -> Element {
    let (cls, lbl) = pay_pill(&status);
    rsx! { span { class: "pms-badge {cls}", "{lbl}" } }
}

/// Converts any unknown `snake_case` / `kebab-case` database code into clean Title Case.
#[must_use]
pub fn humanize_code(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "-".to_owned();
    }
    trimmed
        .split(['_', '-'])
        .filter(|p| !p.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    format!(
                        "{}{}",
                        first.to_ascii_uppercase(),
                        chars.as_str().to_ascii_lowercase()
                    )
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Pastel class + friendly label for a Housekeeping task status.
#[must_use]
pub fn hk_task_pill(status: &str) -> (&'static str, String) {
    match status {
        "pending" => ("c-yellow", "Pending".to_owned()),
        "in_progress" => ("c-blue", "In Progress".to_owned()),
        "inspection" => ("c-purple", "Inspection".to_owned()),
        "ready" => ("c-green", "Ready".to_owned()),
        "cancelled" => ("c-gray", "Cancelled".to_owned()),
        other => ("c-gray", humanize_code(other)),
    }
}

/// Friendly label for a Housekeeping task type.
#[must_use]
pub fn hk_task_type_label(t: &str) -> String {
    match t {
        "checkout_clean" => "Check-out Clean".to_owned(),
        "stayover_clean" => "Stayover Clean".to_owned(),
        "deep_clean" => "Deep Clean".to_owned(),
        "turndown" => "Turndown Service".to_owned(),
        "inspection" => "Inspection".to_owned(),
        other => humanize_code(other),
    }
}

/// Friendly label for a payment / refund / expense method.
#[must_use]
pub fn payment_method_label(m: &str) -> String {
    match m {
        "cash" => "Cash".to_owned(),
        "card" => "Card".to_owned(),
        "bank_transfer" => "Bank Transfer".to_owned(),
        "e_wallet" => "E-Wallet / QR".to_owned(),
        "other" => "Other".to_owned(),
        other => humanize_code(other),
    }
}

/// Pastel class + friendly label for a payment record status.
#[must_use]
pub fn payment_record_pill(status: &str) -> (&'static str, String) {
    match status {
        "posted" => ("c-green", "Posted".to_owned()),
        "voided" => ("c-red", "Voided".to_owned()),
        other => ("c-gray", humanize_code(other)),
    }
}

/// Friendly label for an invoice / folio item type.
#[must_use]
pub fn item_type_label(t: &str) -> String {
    match t {
        "room_charge" => "Room Charge".to_owned(),
        "extra_charge" => "Extra Charge".to_owned(),
        "discount" => "Discount".to_owned(),
        "tax" => "Tax".to_owned(),
        "service_charge" => "Service Charge".to_owned(),
        "adjustment" => "Adjustment".to_owned(),
        other => humanize_code(other),
    }
}

/// Pastel class + friendly label for a maintenance request status.
#[must_use]
pub fn maintenance_status_pill(status: &str) -> (&'static str, String) {
    match status {
        "open" => ("c-blue", "Open".to_owned()),
        "in_progress" => ("c-yellow", "In Progress".to_owned()),
        "waiting_parts" => ("c-purple", "Waiting Parts".to_owned()),
        "resolved" => ("c-green", "Resolved".to_owned()),
        "closed" => ("c-gray", "Closed".to_owned()),
        "cancelled" => ("c-gray", "Cancelled".to_owned()),
        other => ("c-blue", humanize_code(other)),
    }
}

/// Pastel class + friendly label for a maintenance priority.
#[must_use]
pub fn priority_pill(priority: &str) -> (&'static str, String) {
    match priority {
        "low" => ("c-sky", "Low".to_owned()),
        "medium" => ("c-yellow", "Medium".to_owned()),
        "high" => ("p-peach", "High".to_owned()),
        "urgent" => ("c-red", "Urgent".to_owned()),
        other => ("c-gray", humanize_code(other)),
    }
}

/// Friendly label for guest category.
#[must_use]
pub fn guest_category_label(c: &str) -> String {
    match c {
        "vip" => "VIP".to_owned(),
        "regular" => "Regular".to_owned(),
        "returning" => "Returning".to_owned(),
        "corporate" => "Corporate".to_owned(),
        "group" => "Group".to_owned(),
        other => humanize_code(other),
    }
}

/// Friendly label for property type.
#[must_use]
pub fn property_type_label(t: &str) -> String {
    match t {
        "hotel" => "Hotel".to_owned(),
        "homestay" => "Homestay".to_owned(),
        "guesthouse" => "Guesthouse".to_owned(),
        "resort" => "Resort".to_owned(),
        "motel" => "Motel".to_owned(),
        "hostel" => "Hostel".to_owned(),
        "other" => "Other".to_owned(),
        other => humanize_code(other),
    }
}

/// Friendly label for tax calculation type.
#[must_use]
pub fn tax_calc_type_label(t: &str) -> String {
    match t {
        "percent_bp" => "Percentage (%)".to_owned(),
        "fixed_per_night_minor" => "Fixed / Night".to_owned(),
        "fixed_per_stay_minor" => "Fixed / Stay".to_owned(),
        other => humanize_code(other),
    }
}

/// Formats tax rate value human-readably (e.g. `800` bp -> `"8.00%"`, `1000` sen -> `"RM 10.00"`).
#[must_use]
pub fn format_tax_value(calc_type: &str, value: i64) -> String {
    if calc_type == "percent_bp" {
        format!("{}%", format_minor(value, "", 2))
    } else {
        format_minor(value, "MYR", 2)
    }
}

/// Friendly label for backup type.
#[must_use]
pub fn backup_type_label(t: &str) -> String {
    match t {
        "manual" => "Manual".to_owned(),
        "automatic" => "Automatic".to_owned(),
        "pre_migration" => "Pre-Migration".to_owned(),
        "pre_restore" => "Pre-Restore".to_owned(),
        other => humanize_code(other),
    }
}

/// Pastel class + friendly label for backup status.
#[must_use]
pub fn backup_status_pill(status: &str) -> (&'static str, String) {
    match status {
        "verified" => ("c-green", "Verified".to_owned()),
        "failed" => ("c-red", "Failed".to_owned()),
        "pending" => ("c-yellow", "Pending".to_owned()),
        other => ("c-gray", humanize_code(other)),
    }
}

/// Friendly label for user role code.
#[must_use]
pub fn role_label(code: &str) -> String {
    match code {
        "admin" | "administrator" => "Administrator".to_owned(),
        "manager" => "Manager".to_owned(),
        "front_desk" => "Front Desk".to_owned(),
        "housekeeping" => "Housekeeping".to_owned(),
        "cashier" => "Cashier".to_owned(),
        "accountant" => "Accountant".to_owned(),
        "maintenance" => "Maintenance".to_owned(),
        "auditor" => "Auditor".to_owned(),
        other => humanize_code(other),
    }
}

/// Parsed, human-friendly row for the Activity & Logs screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendlyLogRow {
    /// Display timestamp (`YYYY-MM-DD HH:MM`).
    pub time: String,
    /// Human-readable category label (`Sign In`, `Billing`, `Booking`, ...).
    pub category_label: &'static str,
    /// Badge CSS class (`c-blue`, `c-yellow`, `c-red`, `c-gray`).
    pub level_cls: &'static str,
    /// Human-readable severity (`Info`, `Warning`, `Error`, `Urgent`).
    pub level_label: &'static str,
    /// Clean, plain-language description without UUIDs or programming codes.
    pub message: String,
}

fn friendly_log_category(file_name: &str, tag: &str) -> &'static str {
    let key = if tag.is_empty() { file_name } else { tag };
    let k = key.to_ascii_lowercase();
    if k.contains("auth") {
        "Sign In"
    } else if k.contains("payment") || k.contains("billing") {
        "Billing"
    } else if k.contains("reserv") {
        "Booking"
    } else if k.contains("guest") {
        "Guest"
    } else if k.contains("backup") {
        "Backup"
    } else if k.contains("security") {
        "Security"
    } else if k.contains("database") || k.contains("db") {
        "Database"
    } else if k.contains("error") {
        "Error"
    } else if k.contains("system") {
        "System"
    } else {
        "General"
    }
}

fn friendly_log_level(raw: &str) -> (&'static str, &'static str) {
    match raw.trim().to_ascii_uppercase().as_str() {
        "WARNING" | "WARN" => ("c-yellow", "Warning"),
        "ERROR" => ("c-red", "Error"),
        "CRITICAL" => ("c-red", "Urgent"),
        _ => ("c-blue", "Info"),
    }
}

fn is_technical_id_token(token: &str) -> bool {
    let Some((k, v)) = token.split_once('=') else {
        return false;
    };
    let kl = k.to_ascii_lowercase();
    if kl.ends_with("_id") || kl == "id" || kl == "uid" || kl == "pid" {
        return true;
    }
    // Strip raw hex/UUID values attached to keys like key=01a2a730-a4b2-...
    v.len() >= 32 && v.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Converts raw programming-style activity/audit text into clear, easy-to-read language.
/// Handles both newly written entries and older rows already stored in SQLite.
#[must_use]
pub fn friendly_activity_summary(raw: &str) -> String {
    let mut text = raw.trim().to_owned();
    if text.is_empty() {
        return "-".to_owned();
    }

    // Known code phrases -> human labels
    for (from, to) in [
        ("extra_charge", "extra charge"),
        ("room_charge", "room charge"),
        ("service_charge", "service charge"),
        ("out_of_service", "Out of Service"),
        ("in_progress", "In Progress"),
        ("checkout_clean", "Check-out Clean"),
        ("stayover_clean", "Stayover Clean"),
        ("deep_clean", "Deep Clean"),
        ("bank_transfer", "Bank Transfer"),
        ("e_wallet", "E-Wallet / QR"),
        ("front_desk", "Front Desk"),
        ("waiting_parts", "Waiting Parts"),
        ("fully_paid", "Paid"),
        ("partial_payment", "Partial"),
        ("checked_in", "Checked-in"),
        ("checked_out", "Checked-out"),
        ("no_show", "No-show"),
        ("walk_in", "Walk-in"),
        (" -> ", " → "),
        ("role=", "role: "),
    ] {
        if text.contains(from) {
            text = text.replace(from, to);
        }
    }

    // Replace `total_minor=43200 MYR` or `amount_minor=5000` with formatted currency strings.
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let mut out_tokens: Vec<String> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i];
        if let Some((k, v)) = tok.split_once('=') {
            let kl = k.to_ascii_lowercase();
            if kl == "total_minor" || kl == "amount_minor" {
                let cleaned_v = v.trim_end_matches([',', '.', ';', ')']);
                if let Ok(minor) = cleaned_v.parse::<i64>() {
                    let cur = tokens
                        .get(i + 1)
                        .copied()
                        .filter(|next| next.len() == 3 && next.chars().all(|c| c.is_ascii_uppercase()));
                    if let Some(c) = cur {
                        out_tokens.push(format_minor(minor, c, 2));
                        i += 2;
                        continue;
                    }
                    out_tokens.push(format_minor(minor, "MYR", 2));
                    i += 1;
                    continue;
                }
            } else if kl == "file" {
                out_tokens.push(format!("({v})"));
                i += 1;
                continue;
            } else if kl == "reason" {
                out_tokens.push(format!("— {v}"));
                i += 1;
                continue;
            } else if is_technical_id_token(tok) {
                i += 1;
                continue;
            }
        }
        // Convert trailing `(5000)` or `(-2500)` from older charge/discount audit rows into `(RM 50.00)`
        if tok.starts_with('(') && tok.ends_with(')') && tok.len() >= 4 {
            let inner = &tok[1..tok.len() - 1];
            let unsigned = inner.strip_prefix('-').unwrap_or(inner);
            if !unsigned.is_empty() && unsigned.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(minor) = unsigned.parse::<i64>() {
                    let lower = text.to_ascii_lowercase();
                    if lower.contains("charge")
                        || lower.contains("discount")
                        || lower.contains("adjustment")
                        || lower.contains("removed ")
                        || lower.contains("added ")
                        || lower.contains("refund")
                    {
                        out_tokens.push(format!("({})", format_minor(minor, "MYR", 2)));
                        i += 1;
                        continue;
                    }
                }
            }
        }
        out_tokens.push(tok.to_owned());
        i += 1;
    }

    let joined = out_tokens.join(" ");
    match joined.as_str() {
        "Invoice created" => "Created a new invoice".to_owned(),
        "Payment recorded" => "Recorded a guest payment".to_owned(),
        "Refund recorded" => "Issued a refund".to_owned(),
        "Guest created" => "Added a new guest profile".to_owned(),
        "Reservation created" => "Created a new reservation".to_owned(),
        "Check-in" => "Guest checked in".to_owned(),
        "Check-out" => "Guest checked out".to_owned(),
        "Login successful" => "Signed in successfully".to_owned(),
        "Backup verification succeeded" => "Backup archive verified successfully".to_owned(),
        "Backup verification failed (wrong password or corrupt archive)" => {
            "Backup verification failed (wrong password or damaged file)".to_owned()
        }
        _ => joined,
    }
}

/// Parses a rotated `.log` line into a clean, non-technical row for `LogsView`.
#[must_use]
pub fn format_friendly_log(file_name: &str, raw_line: &str) -> FriendlyLogRow {
    let mut rest = raw_line.trim();
    let mut time_str = "-".to_owned();
    let mut level_str = "INFO".to_owned();
    let mut tag_str = String::new();

    if let Some(after_ts) = rest.strip_prefix('[') {
        if let Some((ts, tail)) = after_ts.split_once(']') {
            time_str = if ts.len() >= 16 {
                ts[0..16].replace('T', " ")
            } else {
                ts.to_owned()
            };
            rest = tail.trim();
        }
    }
    if let Some(after_lv) = rest.strip_prefix('[') {
        if let Some((lv, tail)) = after_lv.split_once(']') {
            level_str = lv.trim().to_owned();
            rest = tail.trim();
        }
    }
    if let Some(after_tg) = rest.strip_prefix('[') {
        if let Some((tg, tail)) = after_tg.split_once(']') {
            tag_str = tg.trim().to_owned();
            rest = tail.trim();
        }
    }

    let (level_cls, level_label) = friendly_log_level(&level_str);
    let category_label = friendly_log_category(file_name, &tag_str);
    let message = friendly_activity_summary(rest);

    FriendlyLogRow {
        time: time_str,
        category_label,
        level_cls,
        level_label,
        message,
    }
}

/// Inline alert banner.
#[component]
pub fn Alert(variant: &'static str, message: String) -> Element {
    let cls = match variant {
        "error" => "pms-alert c-red",
        "success" => "pms-alert c-green",
        "info" => "pms-alert c-blue",
        _ => "pms-alert c-yellow",
    };
    rsx! { div { class: "{cls}", role: "status", "{message}" } }
}

/// Triggers the OS print dialog directly for an invoice preview iframe.
pub fn trigger_iframe_print(iframe_id: &str) {
    let js = format!(
        "const f = document.getElementById('{iframe_id}'); if (f && f.contentWindow) {{ f.contentWindow.focus(); f.contentWindow.print(); }}"
    );
    let _ = dioxus::document::eval(&js);
}

/// Opens a saved local HTML invoice file in the OS default browser (for Print / Save as PDF).
pub fn open_local_file_with_os(path: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", path])
        .spawn();
    #[cfg(not(target_os = "windows"))]
    let _ = path;
}

/// Opens a native Windows file picker for selecting a hotel logo image (PNG/JPG/WEBP/SVG).
#[must_use]
pub fn pick_logo_image_path() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let script = "Add-Type -AssemblyName System.Windows.Forms; \
                      $d = New-Object System.Windows.Forms.OpenFileDialog; \
                      $d.Title = 'Select Hotel Logo'; \
                      $d.Filter = 'Images (*.png;*.jpg;*.jpeg;*.webp;*.svg)|*.png;*.jpg;*.jpeg;*.webp;*.svg'; \
                      if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

/// Opens a native Windows folder picker starting at `initial_dir` if it exists.
#[must_use]
pub fn pick_folder_path(initial_dir: Option<&str>, title: &str) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let esc_title = title.replace('\'', "''");
        let esc_init = initial_dir.unwrap_or("").replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = '{esc_title}'; \
             $d.ShowNewFolderButton = $true; \
             $init = '{esc_init}'; \
             if ($init -and (Test-Path $init)) {{ $d.SelectedPath = $init }}; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = initial_dir;
        let _ = title;
        None
    }
}

/// Opens a native Windows file picker for selecting a `.scbak` encrypted backup archive.
#[must_use]
pub fn pick_backup_file_path(initial_dir: Option<&str>) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let esc_init = initial_dir.unwrap_or("").replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.OpenFileDialog; \
             $d.Title = 'Select Encrypted Backup (.scbak)'; \
             $d.Filter = 'STAYCORE Backup (*.scbak)|*.scbak|All Files (*.*)|*.*'; \
             $init = '{esc_init}'; \
             if ($init -and (Test-Path $init)) {{ $d.InitialDirectory = $init }}; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.FileName }}"
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = initial_dir;
        None
    }
}

/// Opens a folder in Windows Explorer (creating it first if missing).
pub fn open_folder_in_explorer(dir_path: &str) {
    let trimmed = dir_path.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = std::fs::create_dir_all(trimmed);
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(trimmed).spawn();
}
