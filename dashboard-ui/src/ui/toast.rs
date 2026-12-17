//! rust-ui's Sonner toasts, kept in a signal. A component under `<Toaster />` takes the
//! handle with `use_toast()` (contexts are not reachable from event handlers) and calls
//! `.show("Copied")`. Each toast leaves after 1.8 s; at most three are shown.

use crate::shell::Icon;
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub struct Toasts {
    list: RwSignal<Vec<(u32, String)>>,
    next: RwSignal<u32>,
}

impl Toasts {
    pub fn show(&self, text: impl Into<String>) {
        let t = *self;
        let id = t.next.get_untracked();
        t.next.set(id + 1);
        t.list.update(|l| {
            l.push((id, text.into()));
            if l.len() > 3 {
                l.remove(0);
            }
        });
        set_timeout(
            move || t.list.update(|l| l.retain(|(i, _)| *i != id)),
            std::time::Duration::from_millis(1800),
        );
    }
}

/// The toast handle of the enclosing `<Toaster />`.
pub fn use_toast() -> Toasts {
    expect_context::<Toasts>()
}

/// Provides the toast context to `children` and shows the toasts bottom right.
#[component]
pub fn Toaster(children: Children) -> impl IntoView {
    let t = Toasts {
        list: RwSignal::new(Vec::new()),
        next: RwSignal::new(0),
    };
    provide_context(t);
    view! {
        {children()}
        <ol class="toast__container pointer-events-none fixed bottom-4 right-4 z-[70] flex flex-col items-end gap-2" aria-live="polite">
            <For each=move || t.list.get() key=|(id, _)| *id let:item>
                <li class="toast-in flex items-center gap-2 rounded-lg border bg-popover px-3.5 py-2.5 text-sm text-popover-foreground shadow-lg">
                    <Icon name="check" class="size-4 text-success" />
                    {item.1}
                </li>
            </For>
        </ol>
    }
}
