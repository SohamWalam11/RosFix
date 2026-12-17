use leptos::prelude::*;
use tw_merge::tw_merge;

#[component]
pub fn ButtonGroup(
    #[prop(into, optional)] class: String,
    #[prop(into)] label: String,
    children: Children,
) -> impl IntoView {
    let class = tw_merge!(
        "flex w-fit items-stretch [&>*]:focus-visible:z-10 [&>*]:focus-visible:relative [&>*:not(:first-child)]:rounded-l-none [&>*:not(:first-child)]:border-l-0 [&>*:not(:last-child)]:rounded-r-none",
        class
    );
    view! {
        <div data-name="ButtonGroup" role="group" aria-label=label class=class>
            {children()}
        </div>
    }
}
