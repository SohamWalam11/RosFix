use crate::data::{loaded, use_data, Catalog, BASE};
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_params_map;

#[component]
pub fn Docs() -> impl IntoView {
    let d = use_data();
    view! {
        <section class="wrap page">
            {loaded(d.catalog, |c| view! { <Manual catalog=c/> })}
        </section>
    }
}

fn to_html(md: &str) -> String {
    use pulldown_cmark::{html, Options, Parser};
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(md, opts));
    out
}

#[component]
fn Manual(catalog: Catalog) -> impl IntoView {
    let params = use_params_map();
    let topics = StoredValue::new(catalog.docs);
    let current = move || {
        params
            .read()
            .get("topic")
            .unwrap_or_else(|| "overview".into())
    };
    let body = move || {
        let name = current();
        topics.with_value(|ts| match ts.iter().find(|t| t.name == name) {
            Some(t) => to_html(&t.markdown),
            None => format!(
                "<h1>Unknown topic</h1><p>There is no manual topic named <code>{}</code>.</p>",
                escape(&name)
            ),
        })
    };
    view! {
        <div class="docs">
            <nav class="docs-nav" aria-label="Manual topics">
                <p class="eyebrow">"Manual"</p>
                <ul>
                    {topics.with_value(|ts| ts.iter().map(|t| {
                        let href = format!("{BASE}/docs/{}", t.name);
                        let name = t.name.clone();
                        view! {
                            <li>
                                <A href=href attr:title=t.about.clone()>{name}</A>
                            </li>
                        }
                    }).collect_view())}
                </ul>
                <p class="muted small">"The same text as " <code>"rosfix docs"</code> "."</p>
            </nav>
            <article class="prose" inner_html=body></article>
        </div>
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
