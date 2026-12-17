use crate::shell::Icon;
use leptos::prelude::*;
use leptos_ui::clx;

mod components {
    use super::*;
    clx! {Breadcrumb, nav, ""}
    clx! {BreadcrumbList, ol, "flex flex-wrap gap-1 items-center text-sm break-words sm:gap-2 text-muted-foreground"}
    clx! {BreadcrumbItem, li, "inline-flex gap-1 items-center min-w-0 [&_svg:not([class*='size-'])]:size-4"}
    clx! {RootSeparator, li, "[&>svg]:size-3.5"}
    clx! {RootPage, span, "font-normal text-foreground truncate"}
}

pub use components::*;

#[component]
pub fn BreadcrumbSeparator(#[prop(into, optional)] class: String) -> impl IntoView {
    view! {
        <RootSeparator class=class attr:role="presentation" attr:aria-hidden="true">
            <Icon name="chev" />
        </RootSeparator>
    }
}

#[component]
pub fn BreadcrumbPage(#[prop(into, optional)] class: String, children: Children) -> impl IntoView {
    view! { <RootPage class=class attr:aria-current="page">{children()}</RootPage> }
}
