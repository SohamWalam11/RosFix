//! rust-ui's Tooltip: pure CSS (group-hover and group-focus-within), no script.

use leptos::prelude::*;
use leptos_ui::clx;
use tw_merge::tw_merge;

clx! {Tooltip, span, "inline-flex relative group/tooltip"}

#[derive(Clone, Copy, Default)]
pub enum TooltipPosition {
    #[default]
    Top,
    Bottom,
    Right,
}

#[component]
pub fn TooltipContent(
    #[prop(into, optional)] class: String,
    #[prop(default = TooltipPosition::default())] position: TooltipPosition,
    children: Children,
) -> impl IntoView {
    let position_class = match position {
        TooltipPosition::Top => "left-1/2 bottom-full mb-1.5 -translate-x-1/2",
        TooltipPosition::Bottom => "left-1/2 top-full mt-1.5 -translate-x-1/2",
        TooltipPosition::Right => "top-1/2 left-full ml-2 -translate-y-1/2",
    };
    let class = tw_merge!(
        "absolute z-50 opacity-0 pointer-events-none transition-opacity duration-100 group-hover/tooltip:opacity-100 group-focus-within/tooltip:opacity-100 rounded-md py-1.5 px-2.5 text-xs whitespace-nowrap shadow-md text-background bg-foreground/90",
        position_class,
        class
    );
    view! { <span data-name="TooltipContent" role="tooltip" class=class>{children()}</span> }
}
