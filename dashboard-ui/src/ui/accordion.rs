//! rust-ui's Accordion: a hidden checkbox per item and the grid-rows trick, so it opens and
//! closes in CSS (height animates, rows never jump).

use crate::shell::Icon;
use leptos::prelude::*;
use leptos_ui::clx;
use tw_merge::*;

mod components {
    use super::*;
    clx! {Accordion, div, "divide-y w-full"}
    clx! {AccordionItem, div, "w-full [&:has(>input:checked)>label>svg:last-child]:rotate-90"}
    clx! {RootContent, div, "grid overflow-hidden transition-[grid-template-rows] duration-200 grid-rows-[0fr] peer-checked:grid-rows-[1fr]"}
}

pub use components::*;

#[component]
pub fn AccordionContent(
    #[prop(into, optional)] class: String,
    children: Children,
) -> impl IntoView {
    let merged_class = tw_merge!("px-4 pb-4", class);
    view! {
        <RootContent>
            <div class="min-h-0">
                <div class=merged_class>{children()}</div>
            </div>
        </RootContent>
    }
}

#[component]
pub fn AccordionTrigger(
    #[prop(into)] id: String,
    #[prop(into, optional)] class: String,
    #[prop(default = false)] open: bool,
    children: Children,
) -> impl IntoView {
    let label_class = tw_merge!(
        "flex gap-3 items-center px-4 py-3 cursor-pointer select-none hover:bg-muted/50 transition-colors duration-100 peer-focus-visible:ring-[3px] peer-focus-visible:ring-ring/50",
        class
    );
    view! {
        <input id=id.clone() type="checkbox" class="peer sr-only" checked=open />
        <label for=id class=label_class>
            {children()}
            <Icon name="chev" class="size-4 shrink-0 text-muted-foreground transition-transform duration-200" />
        </label>
    }
}
