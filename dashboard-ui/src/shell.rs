//! Pieces of the page: icons, the theme switch, figure cards and messages.

use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::card::{Card, CardContent};
use leptos::prelude::*;
use wasm_bindgen::{closure::Closure, JsCast};

/// Line icons (24px grid, 1.5 stroke), inline so the page loads nothing.
#[component]
pub fn Icon(name: &'static str, #[prop(into, optional)] class: String) -> impl IntoView {
    let body = match name {
        "x" => r#"<circle cx="12" cy="12" r="10"/><path d="m15 9-6 6"/><path d="m9 9 6 6"/>"#,
        "alert" => {
            r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>"#
        }
        "info" => r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>"#,
        "check" => r#"<circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/>"#,
        "wrench" => {
            r#"<path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"/>"#
        }
        "search" => r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#,
        "sun" => {
            r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2m-7.07-17.07 1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/>"#
        }
        "moon" => r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>"#,
        "auto" => r#"<rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/>"#,
        "file" => {
            r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>"#
        }
        "copy" => {
            r#"<rect x="8" y="8" width="14" height="14" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
        }
        "clock" => r#"<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>"#,
        "download" => {
            r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/>"#
        }
        "users" => {
            r#"<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>"#
        }
        "chev" => r#"<path d="m9 18 6-6-6-6"/>"#,
        "eye-off" => {
            r#"<path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.53 13.53 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61"/><path d="m2 2 20 20"/><path d="M14.12 14.12a3 3 0 1 1-4.24-4.24"/>"#
        }
        "history" => {
            r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>"#
        }
        "plus" => r#"<path d="M5 12h14"/><path d="M12 5v14"/>"#,
        "minus" => r#"<path d="M5 12h14"/>"#,
        "shield" => {
            r#"<path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/>"#
        }
        "grid" => {
            r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18M3 15h18M9 3v18M15 3v18"/>"#
        }
        "close" => r#"<path d="M18 6 6 18"/><path d="m6 6 12 12"/>"#,
        "panel" => r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>"#,
        "menu" => r#"<path d="M4 12h16M4 6h16M4 18h16"/>"#,
        "overview" => {
            r#"<rect width="7" height="9" x="3" y="3" rx="1"/><rect width="7" height="5" x="14" y="3" rx="1"/><rect width="7" height="9" x="14" y="12" rx="1"/><rect width="7" height="5" x="3" y="16" rx="1"/>"#
        }
        "list" => r#"<path d="M3 12h.01M3 18h.01M3 6h.01M8 12h13M8 18h13M8 6h13"/>"#,
        "trend" => r#"<path d="M3 3v16a2 2 0 0 0 2 2h16"/><path d="m19 9-5 5-4-4-3 3"/>"#,
        "activity" => {
            r#"<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>"#
        }
        "agents" => {
            r#"<path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2M20 14h2M15 13v2M9 13v2"/>"#
        }
        "zap" => {
            r#"<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>"#
        }
        "external" => {
            r#"<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#
        }
        "terminal" => r#"<path d="m4 17 6-6-6-6"/><path d="M12 19h8"/>"#,
        "book" => r#"<path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5a2.5 2.5 0 0 1 0-5H20"/>"#,
        // the mark: a node graph, three nodes and their links
        _ => {
            r#"<circle cx="5" cy="6" r="2.5"/><circle cx="19" cy="6" r="2.5"/><circle cx="12" cy="18" r="2.5"/><path d="M7.5 6h9M6.3 8.2l4.4 7.6M17.7 8.2l-4.4 7.6"/>"#
        }
    };
    let class = if class.is_empty() {
        "size-4 shrink-0".to_string()
    } else {
        class
    };
    view! {
        <svg class=class viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" inner_html=body></svg>
    }
}

// ---- theme: auto, light or dark, remembered in this browser only

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

fn system_dark() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
        .is_some_and(|m| m.matches())
}

fn apply(theme: &str) {
    let dark = theme == "dark" || (theme == "auto" && system_dark());
    if let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    {
        let _ = if dark {
            root.class_list().add_1("dark")
        } else {
            root.class_list().remove_1("dark")
        };
        let _ = root.set_attribute(
            "style",
            if dark {
                "color-scheme: dark"
            } else {
                "color-scheme: light"
            },
        );
    }
}

#[component]
pub fn ThemeToggle() -> impl IntoView {
    let theme = RwSignal::new(
        storage()
            .and_then(|s| s.get_item("rosfix-theme").ok().flatten())
            .unwrap_or_else(|| "auto".into()),
    );
    Effect::new(move || {
        let t = theme.get();
        apply(&t);
        if let Some(s) = storage() {
            let _ = s.set_item("rosfix-theme", &t);
        }
    });
    // Follow the system while on "auto".
    if let Some(m) =
        web_sys::window().and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
    {
        let cb = Closure::<dyn Fn()>::new(move || apply(&theme.get_untracked()));
        m.set_onchange(Some(cb.as_ref().unchecked_ref()));
        cb.forget();
    }
    let opt = move |value: &'static str, label: &'static str| {
        view! {
            <Button
                variant=ButtonVariant::Ghost
                size=ButtonSize::IconSm
                attr:title=label
                attr:aria-label=label
                attr:aria-pressed=move || if theme.get() == value { "true" } else { "false" }
                class=move || if theme.get() == value { "bg-background shadow-sm text-foreground" } else { "text-muted-foreground" }
                on:click=move |_| theme.set(value.to_string())
            >
                <Icon name=match value { "light" => "sun", "dark" => "moon", _ => "auto" } />
            </Button>
        }
    };
    view! {
        <div class="no-print inline-flex items-center gap-0.5 rounded-lg bg-muted p-0.5" role="group" aria-label="Theme">
            {opt("auto", "Match the system")}
            {opt("light", "Light")}
            {opt("dark", "Dark")}
        </div>
    }
}

/// Which way a change is good: fewer findings is better, more downloads is better.
#[derive(Clone, Copy, PartialEq)]
pub enum Good {
    Down,
    Up,
}

/// "+3 vs last run" in red or green, "same as last run" in grey.
#[component]
pub fn Change(
    now: u64,
    before: Option<u64>,
    #[prop(into)] reference: String,
    good: Good,
) -> impl IntoView {
    let Some(b) = before else {
        return view! { <span class="text-xs text-muted-foreground">"first recorded run"</span> }
            .into_any();
    };
    if now == b {
        return view! { <span class="text-xs text-muted-foreground">{format!("same as {reference}")}</span> }.into_any();
    }
    let up = now > b;
    let better = (up && good == Good::Up) || (!up && good == Good::Down);
    let class = if better {
        "text-xs font-medium text-success-dark"
    } else {
        "text-xs font-medium text-destructive"
    };
    let d = now.abs_diff(b);
    view! { <span class=class>{format!("{}{} vs {reference}", if up { "+" } else { "−" }, crate::fmt::num(d))}</span> }.into_any()
}

/// A figure card: label (with an optional icon), the number, and a line under it.
#[component]
pub fn Figure(
    #[prop(into)] label: String,
    #[prop(into)] value: String,
    #[prop(optional)] icon: Option<&'static str>,
    #[prop(into, optional)] icon_class: String,
    #[prop(optional)] children: Option<Children>,
    #[prop(optional)] on_pick: Option<Callback<()>>,
) -> impl IntoView {
    let body = view! {
        <CardContent class="flex flex-col gap-1.5">
            <span class="flex items-center gap-2 text-sm text-muted-foreground">
                {icon.map(|n| view! { <Icon name=n class=format!("size-4 {icon_class}") /> })}
                {label}
            </span>
            <span class="num text-3xl font-semibold tracking-tight">{value}</span>
            <span class="min-h-4">{children.map(|c| c())}</span>
        </CardContent>
    };
    match on_pick {
        Some(cb) => view! {
            <button type="button" class="text-left rounded-xl focus-visible:ring-[3px] focus-visible:ring-ring/50 outline-none" on:click=move |_| cb.run(())>
                <Card class="h-full transition-colors hover:border-brand/50">{body}</Card>
            </button>
        }.into_any(),
        None => view! { <Card class="h-full">{body}</Card> }.into_any(),
    }
}

#[component]
pub fn SectionHead(
    #[prop(into)] title: String,
    #[prop(into, optional)] note: String,
) -> impl IntoView {
    view! {
        <div class="mb-4 flex flex-wrap items-baseline justify-between gap-2">
            <h2 class="text-lg font-semibold tracking-tight">{title}</h2>
            <span class="text-sm text-muted-foreground">{note}</span>
        </div>
    }
}

#[component]
pub fn Message(#[prop(into)] title: String, children: Children) -> impl IntoView {
    view! {
        <main class="mx-auto max-w-xl px-6 py-24">
            <div class="flex items-center gap-3 mb-4">
                <span class="grid size-9 place-items-center rounded-lg bg-brand text-white"><Icon name="mark" class="size-5" /></span>
                <h1 class="text-2xl font-semibold tracking-tight">{title}</h1>
            </div>
            <div class="space-y-3 text-muted-foreground">{children()}</div>
        </main>
    }
}
