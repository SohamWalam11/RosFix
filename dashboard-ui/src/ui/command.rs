//! rust-ui's Command palette (dialog with a search field and grouped items), driven by
//! signals instead of its inline script. Up and Down move, Enter picks, Escape closes.

use crate::shell::Icon;
use crate::ui::kbd::Kbd;
use leptos::html;
use leptos::prelude::*;
use leptos_ui::clx;

mod components {
    use super::*;
    clx! {CommandList, div, "overflow-y-auto overflow-x-hidden max-h-[min(360px,60vh)] scroll-py-1 p-1"}
    clx! {CommandGroupLabel, div, "text-muted-foreground px-2 pt-2 pb-1 text-xs font-medium"}
    clx! {CommandFooter, footer, "flex gap-4 items-center px-4 h-10 text-xs font-medium rounded-b-xl border-t text-muted-foreground bg-muted/60"}
}

use components::*;

/// One entry: its group heading, its text, a short detail on the right, and the value
/// passed to `on_pick`.
#[derive(Clone, PartialEq)]
pub struct CommandItem {
    pub group: &'static str,
    pub icon: &'static str,
    pub label: String,
    pub detail: String,
    pub value: String,
}

#[component]
pub fn CommandPalette(
    #[prop(into)] open: RwSignal<bool>,
    items: Vec<CommandItem>,
    on_pick: Callback<String>,
) -> impl IntoView {
    let items = StoredValue::new(items);
    let query = RwSignal::new(String::new());
    let cursor = RwSignal::new(0usize);
    let input: NodeRef<html::Input> = NodeRef::new();
    crate::hooks::lock_body_scroll(Signal::derive(move || open.get()));
    let shown = Memo::new(move |_| {
        let q = query.get().trim().to_lowercase();
        items.with_value(|all| {
            all.iter()
                .filter(|i| {
                    q.is_empty()
                        || q.split_whitespace().all(|w| {
                            format!("{} {} {}", i.label, i.detail, i.group)
                                .to_lowercase()
                                .contains(w)
                        })
                })
                .take(60)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    Effect::new(move || {
        if open.get() {
            query.set(String::new());
            cursor.set(0);
            if let Some(el) = input.get() {
                let _ = el.focus();
            }
        } else if let Some(el) = input.get_untracked() {
            // A closed palette must not keep the focus: the page's keys ignore a focused field.
            let _ = el.blur();
        }
    });
    let pick = move |v: String| {
        open.set(false);
        on_pick.run(v);
    };
    let on_key = move |e: leptos::ev::KeyboardEvent| {
        let n = shown.with(|s| s.len());
        match e.key().as_str() {
            "ArrowDown" => {
                e.prevent_default();
                cursor.update(|c| *c = if n == 0 { 0 } else { (*c + 1) % n });
            }
            "ArrowUp" => {
                e.prevent_default();
                cursor.update(|c| *c = if n == 0 { 0 } else { (*c + n - 1) % n });
            }
            "Enter" => {
                e.prevent_default();
                if let Some(i) = shown.with(|s| s.get(cursor.get_untracked()).cloned()) {
                    pick(i.value);
                }
            }
            "Escape" => {
                e.prevent_default();
                open.set(false);
            }
            _ => {}
        }
    };
    view! {
        <div
            class="fixed inset-0 z-[65] bg-black/40 transition-opacity duration-150 data-[state=closed]:pointer-events-none data-[state=closed]:opacity-0"
            data-state=move || if open.get() { "open" } else { "closed" }
            on:click=move |_| open.set(false)
        />
        <div
            role="dialog"
            aria-modal="true"
            aria-label="Command palette"
            inert=move || !open.get()
            class="fixed left-1/2 top-[12vh] z-[66] w-[min(640px,calc(100vw-2rem))] -translate-x-1/2 overflow-hidden rounded-xl border bg-popover text-popover-foreground shadow-2xl transition-[opacity,transform] duration-150 data-[state=closed]:pointer-events-none data-[state=closed]:opacity-0 data-[state=closed]:scale-[0.98]"
            data-state=move || if open.get() { "open" } else { "closed" }
        >
            <div class="flex items-center gap-2 border-b px-3">
                <Icon name="search" class="size-4 text-muted-foreground" />
                <input
                    node_ref=input
                    type="text"
                    placeholder="Go to a view, a rule or a file…"
                    aria-label="Search"
                    class="h-12 w-full bg-transparent text-sm outline-none placeholder:text-muted-foreground"
                    prop:value=move || query.get()
                    on:input=move |e| { query.set(event_target_value(&e)); cursor.set(0); }
                    on:keydown=on_key
                />
                <Kbd>"Esc"</Kbd>
            </div>
            <CommandList attr:role="listbox">
                {move || {
                    let list = shown.get();
                    if list.is_empty() {
                        return view! { <p class="py-8 text-center text-sm text-muted-foreground">"Nothing matches"</p> }.into_any();
                    }
                    let mut last = "";
                    list.into_iter().enumerate().map(|(i, it)| {
                        let head = (it.group != last).then(|| view! { <CommandGroupLabel>{it.group}</CommandGroupLabel> });
                        last = it.group;
                        let v = it.value.clone();
                        view! {
                            {head}
                            <button
                                type="button"
                                role="option"
                                aria-selected=move || if cursor.get() == i { "true" } else { "false" }
                                data-selected=move || if cursor.get() == i { "true" } else { "false" }
                                class="flex w-full items-center gap-2 rounded-md px-2 h-9 text-left text-sm outline-none data-[selected=true]:bg-accent data-[selected=true]:text-accent-foreground"
                                on:mousemove=move |_| cursor.set(i)
                                on:click=move |_| pick(v.clone())
                            >
                                <Icon name=it.icon class="size-4 text-muted-foreground" />
                                <span class="min-w-0 flex-1 truncate">{it.label}</span>
                                <span class="shrink-0 truncate font-mono text-xs text-muted-foreground max-w-[45%]">{it.detail}</span>
                            </button>
                        }
                    }).collect_view().into_any()
                }}
            </CommandList>
            <CommandFooter>
                <span class="flex items-center gap-1.5"><Kbd>"↑"</Kbd><Kbd>"↓"</Kbd>"move"</span>
                <span class="flex items-center gap-1.5"><Kbd>"Enter"</Kbd>"open"</span>
            </CommandFooter>
        </div>
    }
}
