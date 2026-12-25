//! Authentication views: Initial Setup (no email), One-Time Recovery Codes, and Login (Pilihan B).

use crate::icons::PmsIcon;
use crate::state::AppCtx;
use crate::ui::Alert;
use dioxus::prelude::*;

/// First-run local administrator setup screen (username >= 4, password >= 8, no email).
#[component]
pub fn InitialSetupView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let mut username = use_signal(|| "admin".to_owned());
    let mut display_name = use_signal(|| "Administrator".to_owned());
    let mut password = use_signal(String::new);
    let mut confirm = use_signal(String::new);
    let mut show_pw = use_signal(|| false);
    let mut error = use_signal(|| None::<String>);

    let warnings = ctx.warnings.read().clone();

    let submit = move |ev: Event<FormData>| {
        ev.prevent_default();
        error.set(None);
        let u_v = username.read().clone();
        let d_v = display_name.read().clone();
        let p_v = password.read().clone();
        let c_v = confirm.read().clone();
        match ctx.svc().complete_initial_setup(&u_v, &d_v, &p_v, &c_v) {
            Ok(res) => {
                ctx.setup_done.set(true);
                ctx.user.set(Some(res.user));
                ctx.token.set(Some(res.session_token));
                ctx.recovery_codes.set(Some(res.recovery_codes));
                ctx.refresh();
            }
            Err(err) => error.set(Some(err.to_string())),
        }
    };

    rsx! {
        div { class: "pms-auth",
            form { class: "pms-auth-card", onsubmit: submit,
                div { class: "pms-brand-card", style: "margin:0;",
                    img {
                        src: "{crate::APP_ICON_DATA_URL}",
                        alt: "StayCore",
                        style: "width:38px; height:38px; border-radius:8px; object-fit:contain; flex-shrink:0;"
                    }
                    div {
                        div { class: "pms-brand-title", "StayCore Initial Setup" }
                        div { class: "pms-brand-sub", "Hotel Management System (Offline · No Email)" }
                    }
                }
                for w in warnings {
                    Alert { variant: "warn", message: w.message }
                }
                if let Some(err) = error.read().clone() {
                    Alert { variant: "error", message: err }
                }
                div { class: "pms-field",
                    label { "Username (min 4 characters)" }
                    input { class: "pms-input", value: "{username}", oninput: move |e| username.set(e.value()), required: true }
                }
                div { class: "pms-field",
                    label { "Display Name" }
                    input { class: "pms-input", value: "{display_name}", oninput: move |e| display_name.set(e.value()) }
                }
                div { class: "pms-field",
                    label { "Password (min 8 characters)" }
                    input {
                        class: "pms-input",
                        r#type: if *show_pw.read() { "text" } else { "password" },
                        value: "{password}",
                        oninput: move |e| password.set(e.value()),
                        required: true,
                    }
                }
                div { class: "pms-field",
                    label { "Confirm Password" }
                    input {
                        class: "pms-input",
                        r#type: if *show_pw.read() { "text" } else { "password" },
                        value: "{confirm}",
                        oninput: move |e| confirm.set(e.value()),
                        required: true,
                    }
                }
                label { style: "display:flex; gap:6px; align-items:center; font-size:12px;",
                    input { r#type: "checkbox", checked: *show_pw.read(), onchange: move |e| show_pw.set(e.checked()) }
                    "Show password"
                }
                button { class: "pms-btn pms-btn-primary pms-btn-lg", r#type: "submit", "Complete Setup & Lock Registration" }
            }
        }
    }
}

/// One-time recovery codes displayed immediately after Initial Setup.
#[component]
pub fn RecoveryCodesView(codes: Vec<String>) -> Element {
    let mut ctx = use_context::<AppCtx>();
    rsx! {
        div { class: "pms-auth",
            div { class: "pms-auth-card", style: "max-width:480px;",
                div { class: "pms-brand-card", style: "margin:0;",
                    div { class: "pms-brand-logo",
                        PmsIcon { name: "backup", size: 20, color: "#ffffff" }
                    }
                    div {
                        div { class: "pms-brand-title", "One-Time Recovery Codes" }
                        div { class: "pms-brand-sub", "Save these offline — shown only once" }
                    }
                }
                p { class: "pms-page-sub", style: "font-size:12px;",
                    "Store these codes safely offline. They reset a forgotten admin login password only — they cannot decrypt .scbak backups (Option B)."
                }
                div { class: "pms-recovery-grid",
                    for c in codes {
                        div { class: "pms-recovery-code", "{c}" }
                    }
                }
                button {
                    class: "pms-btn pms-btn-primary pms-btn-lg",
                    onclick: move |_| ctx.recovery_codes.set(None),
                    "I Have Saved These Codes — Enter StayCore"
                }
            }
        }
    }
}

/// Local Login screen with Windows DPAPI-protected `Save Login` (no plaintext on disk).
#[component]
pub fn LoginView() -> Element {
    let mut ctx = use_context::<AppCtx>();
    let saved_creds = ctx.svc().load_saved_login_credentials();
    let has_saved = saved_creds.is_some();
    let (initial_user, initial_pass) = saved_creds.unwrap_or_else(|| {
        (
            ctx.remembered_username.read().clone().unwrap_or_default(),
            String::new(),
        )
    });
    let mut username = use_signal(move || initial_user);
    let mut password = use_signal(move || initial_pass);
    let mut save_login = use_signal(move || has_saved);
    let mut show_pw = use_signal(|| false);
    let mut recovery_mode = use_signal(|| false);
    let mut recovery_code = use_signal(String::new);
    let mut new_password = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut info = use_signal(|| None::<String>);

    let warnings = ctx.warnings.read().clone();

    let handle_login = move |ev: Event<FormData>| {
        ev.prevent_default();
        error.set(None);
        info.set(None);
        let u_v = username.read().clone();
        let p_v = password.read().clone();
        let keep_login = *save_login.read();
        match ctx.svc().login(&u_v, &p_v, keep_login) {
            Ok(res) => {
                if keep_login {
                    if let Err(err) = ctx.svc().save_login_credentials(&u_v, &p_v) {
                        ctx.notify("warn", err.to_string());
                    }
                    let saved_user = Some(u_v.trim().to_owned());
                    let _ = ctx.svc().save_ui_prefs("en", "light", saved_user.clone());
                    ctx.remembered_username.set(saved_user);
                } else {
                    ctx.svc().clear_saved_login_credentials();
                    let _ = ctx.svc().save_ui_prefs("en", "light", None);
                    ctx.remembered_username.set(None);
                }
                password.set(String::new());
                ctx.user.set(Some(res.user));
                ctx.token.set(Some(res.session_token));
                ctx.refresh();
            }
            Err(err) => error.set(Some(err.to_string())),
        }
    };

    let handle_recover = move |ev: Event<FormData>| {
        ev.prevent_default();
        error.set(None);
        info.set(None);
        let u_v = username.read().clone();
        let rc_v = recovery_code.read().clone();
        let np_v = new_password.read().clone();
        match ctx.svc().reset_admin_with_recovery_code(&u_v, &rc_v, &np_v) {
            Ok(()) => {
                info.set(Some(
                    "Password reset succeeded. Sign in with your new password.".to_owned(),
                ));
                recovery_mode.set(false);
                recovery_code.set(String::new());
                new_password.set(String::new());
                password.set(String::new());
                save_login.set(false);
            }
            Err(err) => error.set(Some(err.to_string())),
        }
    };

    rsx! {
        div { class: "pms-auth",
            if !*recovery_mode.read() {
                form { class: "pms-auth-card", onsubmit: handle_login,
                    div { class: "pms-brand-card", style: "margin:0;",
                        img {
                            src: "{crate::APP_ICON_DATA_URL}",
                            alt: "StayCore",
                            style: "width:38px; height:38px; border-radius:8px; object-fit:contain; flex-shrink:0;"
                        }
                        div {
                            div { class: "pms-brand-title", "StayCore v1.0.0" }
                            div { class: "pms-brand-sub", "Hospitality Management System (Offline)" }
                        }
                    }
                    for w in warnings {
                        Alert { variant: "warn", message: w.message }
                    }
                    if let Some(err) = error.read().clone() {
                        Alert { variant: "error", message: err }
                    }
                    if let Some(msg) = info.read().clone() {
                        Alert { variant: "success", message: msg }
                    }
                    div { class: "pms-field",
                        label { "Username" }
                        input { class: "pms-input", value: "{username}", oninput: move |e| username.set(e.value()), required: true }
                    }
                    div { class: "pms-field",
                        label { "Password (min 8 characters)" }
                        input {
                            class: "pms-input",
                            r#type: if *show_pw.read() { "text" } else { "password" },
                            value: "{password}",
                            oninput: move |e| password.set(e.value()),
                            required: true,
                        }
                    }
                    div { style: "display:flex; justify-content:space-between; font-size:12px;",
                        label { style: "display:flex; gap:6px; align-items:center;",
                            input { r#type: "checkbox", checked: *save_login.read(), onchange: move |e| save_login.set(e.checked()) }
                            "Save Login"
                        }
                        label { style: "display:flex; gap:6px; align-items:center;",
                            input { r#type: "checkbox", checked: *show_pw.read(), onchange: move |e| show_pw.set(e.checked()) }
                            "Show password"
                        }
                    }
                    button { class: "pms-btn pms-btn-primary pms-btn-lg", r#type: "submit", "Sign In" }
                    button {
                        class: "pms-btn",
                        r#type: "button",
                        onclick: move |_| recovery_mode.set(true),
                        "Use One-Time Recovery Code"
                    }
                }
            } else {
                form { class: "pms-auth-card", onsubmit: handle_recover,
                    div { class: "pms-brand-card", style: "margin:0;",
                        div { class: "pms-brand-logo",
                            PmsIcon { name: "settings", size: 20, color: "#ffffff" }
                        }
                        div {
                            div { class: "pms-brand-title", "Reset Admin Password" }
                            div { class: "pms-brand-sub", "One-Time Recovery Code" }
                        }
                    }
                    if let Some(err) = error.read().clone() {
                        Alert { variant: "error", message: err }
                    }
                    div { class: "pms-field",
                        label { "Username" }
                        input { class: "pms-input", value: "{username}", oninput: move |e| username.set(e.value()), required: true }
                    }
                    div { class: "pms-field",
                        label { "Recovery Code (XXXX-XXXX-XXXX-XXXX)" }
                        input { class: "pms-input mono", value: "{recovery_code}", oninput: move |e| recovery_code.set(e.value()), required: true }
                    }
                    div { class: "pms-field",
                        label { "New Password (min 8 characters)" }
                        input { class: "pms-input", r#type: "password", value: "{new_password}", oninput: move |e| new_password.set(e.value()), required: true }
                    }
                    button { class: "pms-btn pms-btn-primary pms-btn-lg", r#type: "submit", "Reset Password" }
                    button {
                        class: "pms-btn",
                        r#type: "button",
                        onclick: move |_| recovery_mode.set(false),
                        "Back to Sign In"
                    }
                }
            }
        }
    }
}
