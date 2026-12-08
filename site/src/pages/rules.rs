use crate::data::{loaded, render_inline, use_data, Catalog};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

#[component]
pub fn Rules() -> impl IntoView {
    let d = use_data();
    view! {
        <section class="wrap page">
            <h1>"Rules"</h1>
            <p class="lede">
                "Rule IDs are stable: they appear in reports, baselines, suppression comments and "
                <code>"rosfix.toml"</code> ". The severity shown is the default."
            </p>
            {loaded(d.catalog, |c| view! { <RuleList catalog=c/> })}
        </section>
    }
}

#[component]
fn RuleList(catalog: Catalog) -> impl IntoView {
    let q = use_query_map();
    let initial_agent = q.read_untracked().get("agent").unwrap_or_default();
    let search = RwSignal::new(q.read_untracked().get("q").unwrap_or_default());
    let agent = RwSignal::new(initial_agent);
    let severity = RwSignal::new(String::new());
    let rules = StoredValue::new(catalog.rules);
    let agents = catalog.agents;

    let shown = Memo::new(move |_| {
        let s = search.get().to_lowercase();
        let a = agent.get();
        let sev = severity.get();
        rules.with_value(|rs| {
            rs.iter()
                .filter(|r| a.is_empty() || r.agent == a)
                .filter(|r| sev.is_empty() || r.severity == sev)
                .filter(|r| {
                    s.is_empty()
                        || r.id.to_lowercase().contains(&s)
                        || r.name.contains(&s)
                        || r.summary.to_lowercase().contains(&s)
                        || r.explanation.to_lowercase().contains(&s)
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let total = rules.with_value(|r| r.len());

    view! {
        <div class="filters" role="search">
            <label class="field grow">
                <span>"Search"</span>
                <input
                    type="search"
                    placeholder="ID, name or words, e.g. P003, qos, use_sim_time"
                    prop:value=move || search.get()
                    on:input=move |ev| search.set(event_target_value(&ev))
                />
            </label>
            <label class="field">
                <span>"Agent"</span>
                <select prop:value=move || agent.get() on:change=move |ev| agent.set(event_target_value(&ev))>
                    <option value="">"All agents"</option>
                    {agents.into_iter().filter(|a| a.rules > 0).map(|a| view! {
                        <option value=a.id.clone()>{format!("{} ({})", a.id, a.rules)}</option>
                    }).collect_view()}
                </select>
            </label>
            <label class="field">
                <span>"Severity"</span>
                <select prop:value=move || severity.get() on:change=move |ev| severity.set(event_target_value(&ev))>
                    <option value="">"Any"</option>
                    <option value="error">"Error"</option>
                    <option value="warning">"Warning"</option>
                    <option value="info">"Info"</option>
                </select>
            </label>
        </div>
        <p class="muted small" aria-live="polite">{move || format!("{} of {} rules", shown.get().len(), total)}</p>
        <div class="rule-list">
            <For each=move || shown.get() key=|r| r.id.clone() let:r>
                <article class="rule" id=r.id.clone()>
                    <header class="rule-head">
                        <a class="rule-id" href=format!("#{}", r.id)>{r.id.clone()}</a>
                        <span class="rule-name">{r.name.clone()}</span>
                        <span class=format!("sev sev-{}", r.severity)>{r.severity.clone()}</span>
                        <span class="tag">{r.agent.clone()}</span>
                        {(!r.enabled).then(|| view! { <span class="tag">"off by default"</span> })}
                    </header>
                    <p class="rule-summary">{render_inline(&r.summary)}</p>
                    <details>
                        <summary>"Why it matters"</summary>
                        <p>{render_inline(&r.explanation)}</p>
                    </details>
                </article>
            </For>
        </div>
    }
}
