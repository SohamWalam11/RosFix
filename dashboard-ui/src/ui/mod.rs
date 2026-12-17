//! Components from rust-ui (https://rust-ui.com, https://github.com/rust-ui/leptos-ui),
//! MIT licensed, copied as rust-ui intends. Changes from the originals:
//! - `tabs.rs` takes an outside signal so other parts of the page can switch tabs.
//! - `sheet.rs` and `command.rs` run on signals: rust-ui drives them with an inline script,
//!   which never runs in a page built entirely by WebAssembly.
//! - `status.rs` has no ping animation and `tooltip.rs` no arrow (the page has no idle motion).
//! - Icons come from `shell::Icon` (Lucide paths inlined), not the `icons` crate.
#![allow(dead_code, unused_imports)]

pub mod accordion;
pub mod alert;
pub mod badge;
pub mod breadcrumb;
pub mod button;
pub mod button_group;
pub mod callout;
pub mod card;
pub mod command;
pub mod empty;
pub mod input;
pub mod item;
pub mod kbd;
pub mod progress;
pub mod separator;
pub mod sheet;
pub mod sidenav;
pub mod skeleton;
pub mod status;
pub mod table;
pub mod tabs;
pub mod toast;
pub mod toggle_group;
pub mod tooltip;
