//! Crisp inline SVG icons (100% offline, zero external font/CDN dependencies).

use dioxus::prelude::*;

/// Renders a crisp colored desktop-style SVG icon by key.
#[component]
pub fn PmsIcon(
    name: &'static str,
    #[props(default = 16)] size: u32,
    #[props(default = "currentColor")] color: &'static str,
) -> Element {
    let sz = format!("{size}");
    match name {
        "hotel" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M3 21h18" }
                path { d: "M5 21V7l7-4 7 4v14" }
                path { d: "M9 9h1m4 0h1m-6 4h1m4 0h1m-3 8v-4" }
            }
        },
        "dashboard" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "{color}",
                path { d: "M12 3 3 10.5V21h6v-6h6v6h6V10.5L12 3Z" }
            }
        },
        "calendar" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                rect { x: "3", y: "5", width: "18", height: "16", rx: "2" }
                path { d: "M16 3v4M8 3v4M3 10h18" }
                rect { x: "7", y: "14", width: "3", height: "3", fill: "{color}" }
            }
        },
        "checkin" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4" }
                path { d: "M10 17l5-5-5-5M15 12H3" }
            }
        },
        "checkout" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" }
                path { d: "M16 17l5-5-5-5M21 12H9" }
            }
        },
        "guests" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "{color}",
                circle { cx: "9", cy: "8", r: "3.5" }
                circle { cx: "16.5", cy: "9.5", r: "2.5" }
                path { d: "M3 19c0-3 2.7-5 6-5s6 2 6 5H3Zm12.5 0c0-2-1.2-3.5-2.8-4.2 3.3-.6 7.3.8 7.3 4.2h-4.5Z" }
            }
        },
        "bed" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M2 18V7m0 7h20v4M2 11h7a3 3 0 0 1 3 3m10 0v-2a3 3 0 0 0-3-3h-7" }
                circle { cx: "6.5", cy: "9.5", r: "1.5", fill: "{color}" }
            }
        },
        "broom" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M19 3l-8.5 8.5M12 10l2 2M5 19l4-8 6 6-8 4-2-2Z" }
            }
        },
        "wrench" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.8-3.8a6 6 0 0 1-7.9 7.9l-6.9 6.9a2.1 2.1 0 0 1-3-3l6.9-6.9a6 6 0 0 1 7.9-7.9l-3.8 3.8Z" }
            }
        },
        "billing" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                rect { x: "3", y: "5", width: "18", height: "14", rx: "2" }
                path { d: "M3 10h18M7 15h4" }
            }
        },
        "reports" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "{color}",
                rect { x: "4", y: "13", width: "4", height: "8", rx: "1" }
                rect { x: "10", y: "8", width: "4", height: "13", rx: "1" }
                rect { x: "16", y: "4", width: "4", height: "17", rx: "1" }
            }
        },
        "backup" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                ellipse { cx: "12", cy: "5", rx: "8", ry: "3" }
                path { d: "M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" }
            }
        },
        "settings" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                circle { cx: "12", cy: "12", r: "3" }
                path { d: "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9c.2.6.8 1 1.5 1H21a2 2 0 1 1 0 4h-.09c-.7 0-1.3.4-1.5 1Z" }
            }
        },
        "print" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M6 9V2h12v7M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2" }
                rect { x: "6", y: "14", width: "12", height: "8" }
            }
        },
        "tag" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M20.59 13.41 13.42 20.58a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82Z" }
                circle { cx: "7", cy: "7", r: "1.5", fill: "{color}" }
            }
        },
        "box" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z" }
                path { d: "M3.27 6.96 12 12.01l8.73-5.05M12 22.08V12" }
            }
        },
        "log" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                path { d: "M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z" }
                path { d: "M14 2v6h6M8 13h8M8 17h5" }
            }
        },
        "coins" => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2", stroke_linecap: "round", stroke_linejoin: "round",
                circle { cx: "12", cy: "12", r: "9" }
                path { d: "M12 7v10M9.5 9.5c0-1 1.1-1.5 2.5-1.5s2.5.6 2.5 1.7c0 2.3-5 1.6-5 3.8 0 1.1 1.1 1.7 2.5 1.7s2.5-.6 2.5-1.5" }
            }
        },
        _ => rsx! {
            svg { width: "{sz}", height: "{sz}", view_box: "0 0 24 24", fill: "none", stroke: "{color}", stroke_width: "2",
                circle { cx: "12", cy: "12", r: "9" }
            }
        },
    }
}
