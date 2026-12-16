use leptos::prelude::*;
use tw_merge::tw_merge;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum CalloutVariant {
    #[default]
    Default,
    Info,
    Warning,
    Success,
}

#[component]
pub fn Callout(
    children: Children,
    #[prop(optional, into)] class: String,
    #[prop(optional, into)] title: Option<String>,
    #[prop(optional)] variant: CalloutVariant,
) -> impl IntoView {
    let variant_class = match variant {
        CalloutVariant::Default => "border-border bg-muted/40",
        CalloutVariant::Info => "border-info/40 bg-info-light dark:bg-info-light/40",
        CalloutVariant::Warning => "border-warning/50 bg-warning-light dark:bg-warning-light/40",
        CalloutVariant::Success => "border-success/40 bg-success-light dark:bg-success-light/40",
    };
    let merged_class = tw_merge!(
        "relative w-full rounded-lg border px-4 py-3 text-sm [&_code]:bg-black/5 [&_code]:rounded [&_code]:px-1 [&_code]:py-0.5 dark:[&_code]:bg-white/10",
        variant_class,
        class
    );
    view! {
        <div class=merged_class data-name="Callout">
            {title.map(|t| view! { <p class="mb-1.5 text-xs font-medium uppercase tracking-wide text-muted-foreground">{t}</p> })}
            <div class="text-sm leading-relaxed">{children()}</div>
        </div>
    }
}
