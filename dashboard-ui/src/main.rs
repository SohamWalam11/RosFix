//! The rosfix dashboard pages, built with Leptos and rust-ui components and embedded in rosfix.
//! See `crates/ros2-safety-lint/src/dashboard.rs` for how a page is assembled.

mod charts;
mod data;
mod fmt;
mod hooks;
mod parts;
mod shell;
mod ui;
mod user;

use data::{Dashboard, FORMAT};
use leptos::prelude::*;
use shell::Message;

#[component]
fn App() -> impl IntoView {
    match data::load() {
        Ok(None) => user::no_data().into_any(),
        Ok(Some((v, source))) => {
            let format = v["v"].as_u64().unwrap_or(0);
            if format != FORMAT as u64 {
                return failed(&format!("this data has format {format}, which this page does not read; update rosfix or reload the page")).into_any();
            }
            match serde_json::from_value::<Dashboard>(v) {
                Ok(d) => view! { <user::UserDashboard d=d source=source /> }.into_any(),
                Err(e) => failed(&e.to_string()).into_any(),
            }
        }
        Err(e) => failed(&e).into_any(),
    }
}

fn failed(why: &str) -> impl IntoView {
    let why = why.to_string();
    view! {
        <Message title="rosfix dashboard">
            <p>{format!("The data could not be read: {why}")}</p>
            <p>"If you copied the address, check that everything after the # sign was copied."</p>
        </Message>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    // The hosted copy reads its data from the address after `#`. Opening another `--web` link
    // in the same tab changes only that part, which does not reload the page: reload it here.
    if let Some(w) = web_sys::window() {
        let embedded = w
            .document()
            .and_then(|d| d.get_element_by_id("rosfix-data"))
            .is_some();
        if !embedded {
            let reload = wasm_bindgen::closure::Closure::<dyn Fn()>::new(|| {
                if let Some(w) = web_sys::window() {
                    let _ = w.location().reload();
                }
            });
            w.set_onhashchange(Some(wasm_bindgen::JsCast::unchecked_ref(reload.as_ref())));
            reload.forget();
        }
    }
    // Mount into #app when the page has one (the rosfix page), else into <body>.
    let doc = document();
    match doc.get_element_by_id("app") {
        Some(el) => {
            el.set_inner_html("");
            mount_to(wasm_bindgen::JsCast::unchecked_into(el), App).forget()
        }
        None => mount_to_body(App),
    }
}
