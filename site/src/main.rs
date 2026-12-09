//! The rosfix website: a Leptos single-page app, served from GitHub Pages.

mod charts;
mod data;
mod examples;
mod pages;

use data::{SiteData, BASE, REPO};
use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes, A};
use leptos_router::path;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    provide_context(SiteData::load());
    view! {
        <Router base=BASE>
            <a class="skip" href="#main">"Skip to content"</a>
            <header class="top">
                <div class="wrap top-row">
                    <A href=format!("{BASE}/") attr:class="brand">
                        <span class="brand-mark" aria-hidden="true">"rf"</span>
                        "rosfix"
                    </A>
                    <nav aria-label="Main">
                        <A href=format!("{BASE}/playground")>"Playground"</A>
                        <A href=format!("{BASE}/rules")>"Rules"</A>
                        <A href=format!("{BASE}/docs")>"Docs"</A>
                        <A href=format!("{BASE}/download")>"Download"</A>
                        <A href=format!("{BASE}/dashboard")>"Results"</A>
                        <a class="gh" href=REPO>"GitHub"</a>
                    </nav>
                </div>
            </header>
            <main id="main">
                <Routes fallback=|| view! { <pages::NotFound/> }>
                    <Route path=path!("/") view=pages::home::Home/>
                    <Route path=path!("/playground") view=pages::playground::Playground/>
                    <Route path=path!("/rules") view=pages::rules::Rules/>
                    <Route path=path!("/docs") view=pages::docs::Docs/>
                    <Route path=path!("/docs/:topic") view=pages::docs::Docs/>
                    <Route path=path!("/download") view=pages::download::Download/>
                    <Route path=path!("/dashboard") view=pages::dashboard::Dashboard/>
                </Routes>
            </main>
            <footer class="foot">
                <div class="wrap foot-row">
                    <span>"rosfix is MIT OR Apache-2.0."</span>
                    <span class="foot-links">
                        <a href=REPO>"GitHub"</a>
                        <a href="https://crates.io/crates/rosfix">"crates.io"</a>
                        <a href="https://pypi.org/project/rosfix/">"PyPI"</a>
                        <a href="https://huggingface.co/SohamW11/rosfix-assist">"Hugging Face"</a>
                    </span>
                </div>
            </footer>
        </Router>
    }
}
