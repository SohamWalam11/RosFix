use leptos::prelude::*;
use leptos_ui::{clx, variants};

mod components {
    use super::*;
    clx! {ItemGroup, div, "group/item-group flex flex-col"}
    clx! {ItemContent, div, "flex flex-1 flex-col gap-1 min-w-0"}
    clx! {ItemTitle, div, "flex w-fit items-center gap-2 text-sm leading-snug font-medium"}
    clx! {ItemDescription, p, "text-muted-foreground line-clamp-2 text-sm leading-normal font-normal"}
    clx! {ItemActions, div, "flex items-center gap-2"}
}

pub use components::*;

variants! {
    Item {
        base: "group/item flex items-center border border-transparent text-sm rounded-md transition-colors duration-100 flex-wrap outline-none focus-visible:border-ring focus-visible:ring-ring/50 focus-visible:ring-[3px]",
        variants: {
            variant: {
                Default: "bg-transparent",
                Outline: "border-border",
                Muted: "bg-muted/50",
            },
            size: {
                Default: "p-4 gap-4",
                Sm: "py-3 px-4 gap-2.5",
                Xs: "py-2 px-3 gap-2",
            }
        },
        component: {
            element: div
        }
    }
}

variants! {
    ItemMedia {
        base: "flex shrink-0 items-center justify-center gap-2 self-start [&_svg]:pointer-events-none",
        variants: {
            variant: {
                Default: "bg-transparent",
                Icon: "size-8 border rounded-sm bg-muted [&_svg:not([class*='size-'])]:size-4",
            },
            size: {
                Default: "",
            }
        },
        component: {
            element: div
        }
    }
}
