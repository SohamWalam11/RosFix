pub mod dashboard;
pub mod docs;
pub mod download;
pub mod home;
pub mod playground;
pub mod rules;

use crate::data::BASE;
use leptos::prelude::*;
use leptos_router::components::A;

#[component]
pub fn NotFound() -> impl IntoView {
    view! {
        <section class="wrap page">
            <h1>"Page not found"</h1>
            <p>"That address is not part of the rosfix site. " <A href=format!("{BASE}/")>"Go to the start page"</A> "."</p>
        </section>
    }
}
