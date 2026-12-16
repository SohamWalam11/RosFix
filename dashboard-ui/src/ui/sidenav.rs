//! rust-ui's Sidenav, icon-collapsible (block sidenav-09): 220 px with labels, 56 px with
//! icons only (labels then show as tooltips). The state is remembered in this browser. Below
//! 768 px the same menu opens in a left sheet instead.

use crate::shell::Icon;
use leptos::prelude::*;
use leptos_ui::clx;

mod components {
    use super::*;
    clx! {SidenavMenu, ul, "flex flex-col gap-0.5 w-full min-w-0"}
    clx! {SidenavMenuItem, li, "relative group/menu-item"}
    clx! {SidenavGroupLabel, div, "text-sidenav-foreground/60 flex h-8 shrink-0 items-center px-2 text-xs font-medium transition-opacity duration-200 group-data-[collapsible=Icon]/sidenav:opacity-0"}
}

pub use components::*;

#[derive(Clone, PartialEq)]
pub struct NavItem {
    pub value: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub count: Option<u64>,
}

/// The menu itself; used by the sidebar and by the mobile sheet.
#[component]
pub fn SidenavItems(
    items: Vec<NavItem>,
    #[prop(into)] active: RwSignal<String>,
    #[prop(optional)] on_pick: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <SidenavMenu>
            {items.into_iter().map(|it| {
                let v = it.value;
                view! {
                    <SidenavMenuItem>
                        <button
                            type="button"
                            title=it.label
                            aria-current=move || (active.get() == v).then_some("page")
                            class="peer/menu-button flex w-full items-center gap-2.5 overflow-hidden rounded-md px-2.5 h-8 text-left text-sm text-sidenav-foreground/80 outline-none transition-colors duration-100 hover:bg-sidenav-accent hover:text-sidenav-accent-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 aria-[current=page]:bg-sidenav-accent aria-[current=page]:font-medium aria-[current=page]:text-sidenav-accent-foreground group-data-[collapsible=Icon]/sidenav:size-8 group-data-[collapsible=Icon]/sidenav:justify-center group-data-[collapsible=Icon]/sidenav:px-0"
                            on:click=move |_| {
                                active.set(v.to_string());
                                if let Some(cb) = on_pick { cb.run(()) }
                            }
                        >
                            <Icon name=it.icon class="size-4 shrink-0" />
                            <span class="flex-1 truncate group-data-[collapsible=Icon]/sidenav:hidden">{it.label}</span>
                            {it.count.map(|n| view! {
                                <span class="num text-xs text-sidenav-foreground/60 group-data-[collapsible=Icon]/sidenav:hidden">{crate::fmt::num(n)}</span>
                            })}
                        </button>
                    </SidenavMenuItem>
                }
            }).collect_view()}
        </SidenavMenu>
    }
}

fn stored_collapsed() -> bool {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item("rosfix-sidenav").ok().flatten())
        .is_some_and(|v| v == "icon")
}

fn store_collapsed(c: bool) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item("rosfix-sidenav", if c { "icon" } else { "full" });
    }
}

#[component]
pub fn Sidenav(
    items: Vec<NavItem>,
    #[prop(into)] active: RwSignal<String>,
    /// Shown under the menu (only while expanded).
    children: Children,
) -> impl IntoView {
    let collapsed = RwSignal::new(stored_collapsed());
    Effect::new(move || store_collapsed(collapsed.get()));
    view! {
        <aside
            data-name="Sidenav"
            class="group/sidenav sticky top-0 z-40 hidden h-svh shrink-0 flex-col border-r bg-sidenav text-sidenav-foreground transition-[width] duration-200 ease-[cubic-bezier(.16,1,.3,1)] md:flex"
            data-collapsible=move || if collapsed.get() { "Icon" } else { "" }
            style=move || if collapsed.get() { "width:56px" } else { "width:220px" }
        >
            <div class="flex h-14 shrink-0 items-center gap-2.5 px-3.5">
                <span class="grid size-7 shrink-0 place-items-center rounded-lg bg-brand text-white">
                    <Icon name="mark" class="size-4" />
                </span>
                <span class="truncate text-[15px] font-semibold tracking-tight group-data-[collapsible=Icon]/sidenav:hidden">"rosfix"</span>
            </div>
            <nav aria-label="Views" class="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto overflow-x-hidden px-2 py-2">
                <SidenavGroupLabel>"Workspace"</SidenavGroupLabel>
                <SidenavItems items=items active=active />
                <div class="mt-auto group-data-[collapsible=Icon]/sidenav:hidden">{children()}</div>
            </nav>
            <div class="border-t p-2">
                <button
                    type="button"
                    class="flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-sm text-sidenav-foreground/70 outline-none hover:bg-sidenav-accent hover:text-sidenav-accent-foreground focus-visible:ring-[3px] focus-visible:ring-ring/50 group-data-[collapsible=Icon]/sidenav:justify-center group-data-[collapsible=Icon]/sidenav:px-0"
                    aria-label=move || if collapsed.get() { "Expand the sidebar" } else { "Collapse the sidebar" }
                    on:click=move |_| collapsed.update(|c| *c = !*c)
                >
                    <Icon name="panel" class="size-4 shrink-0" />
                    <span class="truncate group-data-[collapsible=Icon]/sidenav:hidden">"Collapse"</span>
                </button>
            </div>
        </aside>
    }
}
