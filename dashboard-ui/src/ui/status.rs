//! rust-ui's Status dot, without the ping loop (the page has no idle animation).

use leptos::prelude::*;
use tw_merge::tw_merge;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum StatusVariant {
    #[default]
    Default,
    Good,
    Warning,
    Bad,
}

#[component]
pub fn StatusDot(
    #[prop(into, optional)] variant: StatusVariant,
    #[prop(into, optional)] class: String,
) -> impl IntoView {
    let color = match variant {
        StatusVariant::Default => "bg-muted-foreground",
        StatusVariant::Good => "bg-success",
        StatusVariant::Warning => "bg-warning",
        StatusVariant::Bad => "bg-destructive",
    };
    let class = tw_merge!("inline-block size-2 shrink-0 rounded-full", color, class);
    view! { <span class=class aria-hidden="true" /> }
}
