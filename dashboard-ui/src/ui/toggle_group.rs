//! rust-ui's ToggleGroup, outline variant with joined items. Items take a `pressed` signal
//! and an `on:click` from the caller.

use leptos::prelude::*;
use tw_merge::*;

#[component]
pub fn ToggleGroup(
    children: Children,
    #[prop(optional, into)] class: String,
    #[prop(into)] label: String,
) -> impl IntoView {
    let class = tw_merge!("flex items-center rounded-md w-fit shadow-xs", class);
    view! {
        <div class=class role="group" aria-label=label data-variant="Outline">
            {children()}
        </div>
    }
}

#[component]
pub fn ToggleGroupItem(
    children: Children,
    #[prop(optional, into)] class: String,
    #[prop(into)] title: String,
    #[prop(into)] pressed: Signal<bool>,
) -> impl IntoView {
    let merged_class = tw_merge!(
        "inline-flex gap-2 justify-center items-center px-2.5 min-w-0 h-8 text-sm font-medium whitespace-nowrap bg-transparent outline-none focus:z-10 focus-visible:z-10 rounded-none first:rounded-l-md last:rounded-r-md border border-l-0 first:border-l data-[state=off]:text-muted-foreground data-[state=on]:bg-accent data-[state=on]:text-accent-foreground [&_svg]:pointer-events-none [&_svg:not([class*='size-'])]:size-4 [&_svg]:shrink-0 transition-[color,background-color,box-shadow] duration-120 hover:bg-muted focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px]",
        class
    );
    view! {
        <button
            type="button"
            data-name="ToggleGroupItem"
            class=merged_class
            title=title
            aria-pressed=move || if pressed.get() { "true" } else { "false" }
            data-state=move || if pressed.get() { "on" } else { "off" }
        >
            {children()}
        </button>
    }
}
