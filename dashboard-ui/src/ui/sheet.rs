//! rust-ui's Sheet (side panel), driven by a signal instead of rust-ui's inline script: the
//! page builds every element in WebAssembly, so a script tag inside it would never run.
//! Escape and a click on the backdrop close it; the body does not scroll while it is open.

use crate::shell::Icon;
use leptos::prelude::*;
use leptos_ui::clx;
use tw_merge::*;

mod components {
    use super::*;
    clx! {SheetHeader, div, "flex flex-col gap-1.5 border-b px-5 py-4 pr-12"}
    clx! {SheetTitle, h2, "font-semibold text-base leading-snug"}
    clx! {SheetDescription, p, "text-muted-foreground text-sm"}
    clx! {SheetBody, div, "flex flex-1 flex-col gap-5 overflow-y-auto overscroll-y-contain px-5 py-5"}
    clx! {SheetFooter, footer, "flex flex-wrap gap-2 border-t px-5 py-3"}
}

pub use components::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum SheetSide {
    #[default]
    Right,
    Left,
}

#[component]
pub fn Sheet(
    #[prop(into)] open: RwSignal<bool>,
    #[prop(optional)] side: SheetSide,
    #[prop(optional, into)] class: String,
    #[prop(into)] label: String,
    children: ChildrenFn,
) -> impl IntoView {
    crate::hooks::lock_body_scroll(Signal::derive(move || open.get()));
    let _esc = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "Escape" && open.get_untracked() {
            e.prevent_default();
            open.set(false);
        }
    });
    let (place, closed) = match side {
        SheetSide::Right => (
            "top-0 right-0 h-full w-full sm:w-[480px] border-l",
            "translate-x-full",
        ),
        SheetSide::Left => (
            "top-0 left-0 h-full w-[264px] border-r",
            "-translate-x-full",
        ),
    };
    let panel = tw_merge!(
        "fixed z-[60] flex flex-col bg-card text-card-foreground shadow-xl dark:shadow-none transition-transform duration-[220ms] ease-[cubic-bezier(.16,1,.3,1)]",
        place,
        class
    );
    view! {
        <div
            data-name="SheetBackdrop"
            class="fixed inset-0 z-[55] bg-black/40 transition-opacity duration-200 data-[state=closed]:pointer-events-none data-[state=closed]:opacity-0"
            data-state=move || if open.get() { "open" } else { "closed" }
            on:click=move |_| open.set(false)
        />
        <aside
            data-name="SheetContent"
            role="dialog"
            aria-modal="true"
            aria-label=label
            aria-hidden=move || if open.get() { "false" } else { "true" }
            inert=move || !open.get()
            class=move || format!("{panel} {}", if open.get() { "translate-x-0" } else { closed })
        >
            <button
                type="button"
                class="absolute top-3.5 right-3.5 grid size-8 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 outline-none"
                aria-label="Close"
                on:click=move |_| open.set(false)
            >
                <Icon name="close" />
            </button>
            {children()}
        </aside>
    }
}
