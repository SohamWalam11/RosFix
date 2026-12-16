# UI libraries for the rosfix dashboard

Research date: 2026-12-16. Data comes from the crates.io API (`https://crates.io/api/v1/crates/<name>`), the GitHub API (`https://api.github.com/repos/<owner>/<repo>`) and the pages linked below. Star counts and push dates are from the GitHub API on the research date.

Constraints checked for each library: Leptos 0.8 CSR on wasm32, one offline HTML file (no network, no CDN), about 1 MB total, MIT/Apache-2.0-compatible licence.

Reference versions:
- Leptos 0.8.23 (2026-10-31) is the latest stable. 0.9.0-rc2 was published on 2026-12-04 (https://crates.io/crates/leptos).
- Dioxus 0.7.10 is the latest stable. 0.8.0-alpha.4 was published on 2026-11-27 (https://crates.io/crates/dioxus).

Verdict key: (a) add as a dependency, (b) copy CSS, markup or patterns only, (c) design reference only, (d) not usable.

## 1. Summary

| Library | Real crate / name | Version / date | Framework | Licence | Verdict | Reason |
|---|---|---|---|---|---|---|
| Rust/UI (Leptos registry) | `leptos_ui` 0.3.22 + `tw_merge` 0.1.22. Registry in `rust-ui/leptos-ui` | 0.3.22 / 2026-04-03; repo push 2026-09-22 | Leptos 0.8 | MIT | b | Already in use. Copy more components (data_grid, use_virtual_scroll, popover, hover_card, scroll_area, context_menu, sonner). Do not copy charts: they need ApexCharts JS. |
| Rust/UI (main repo) | `rust-ui/ui`, rust-ui.com | push 2026-12-08 | Dioxus 0.7 | MIT | c | rust-ui.com and `rust-ui/ui` are now Dioxus only. Use them as a design reference. |
| Dioxus Components | `DioxusLabs/dioxus-components` (crate `dioxus-primitives` 0.0.0 on crates.io) | repo push 2026-12-15 | Dioxus 0.8-alpha (main), 0.7 (branch) | MIT OR Apache-2.0 | b | Framework mismatch. Its plain-CSS theme file and per-component CSS can be ported. |
| dioxus-shadcn | `dioxus-shadcn` / `dioxus-shadcn-cli` 0.8.0 | 2026-11-26 | Dioxus 0.7 | MIT | b | Framework mismatch. Its Tailwind v4 markup, 33 daisyUI-derived theme presets, Tree, Stat and Kbd can be ported. |
| leptos-shadcn-ui | `leptos-shadcn-ui` 0.9.0 | 2025-09-20; repo archived 2026-11-15 | Leptos 0.8 | MIT | d | Archived. More than 50 sub-crates. README claims contradict each other. |
| GPUI Kit | `gpui-kit` / `gpui-component` 1.0.0 | 2026-12-14 | GPUI (desktop + wasm canvas) | Apache-2.0 | c | Not DOM or Leptos. Good reference for table, tree, diff, kbd and dock. |
| Slint | `slint` 1.19.1 | 2026-11-24 | Slint DSL, native/embedded | GPL-3.0 / royalty-free / commercial | d | Different UI model. Licence is not MIT/Apache. |
| Iced | `iced` 0.14.0 | 2025-12-07 | Elm-style, native (wgpu) | MIT | d | Draws its own pixels, not the DOM. Framework mismatch. |
| egui | `egui` 0.38.1 | 2026-12-15 | Immediate mode; web via WebGL canvas | MIT OR Apache-2.0 | d | Canvas rendering. Web accessibility is experimental. No DOM text, so a static report is worse. |
| Thaw UI | `thaw` 0.4.8 stable; 0.5.0-beta | 0.4.8 / 2025-08-03; beta / 2025-05-03; push 2026-05-07 | 0.4.8: Leptos 0.7. 0.5.0-beta: Leptos ^0.8.0 | MIT | b | Only a 2025 beta supports Leptos 0.8. Its own CSS-in-Rust theme clashes with Tailwind. Take the token scale and the Tree pattern. |
| Leptix | `leptix_primitives` 0.2.3 | 2024-11-22 | Leptos 0.6 | MIT | d | Stale and on Leptos 0.6. The crate named `leptix` is an unrelated project. |
| Leptodon | `leptodon` 1.7.0 | 2026-10-02; push 2026-12-10 | Leptos 0.8.21 | Apache-2.0 | c | Exact pins on `web-sys` and `wasm-bindgen`. Pulls in router, meta and struct-table. Demo is SSR. |
| leptos-struct-table | `leptos-struct-table` 0.20.0 | 2026-11-19; push 2026-12-14 | Leptos 0.8 | MIT OR Apache-2.0 | a (measure first) | Headless, virtualized by default, has a Tailwind preset. Wasm cost is unmeasured. |
| Freya | `freya` 0.5.4 | 2026-12-13 | Own reactive core, Skia | MIT | d | Skia renderer, not the DOM. |
| Relm4 | `relm4` 0.11.0 | 2026-04-08 | GTK4 | Apache-2.0 OR MIT | d | Desktop GTK only. |
| Floem | `floem` 0.2.0 | 2024-11-14 (repo push 2026-12-16) | Native, wgpu | MIT | d | Desktop only. |
| shadcn-egui | `shadcn-egui` 0.10.1 | 2026-12-08 | egui 0.38 | MIT | c | Exists. egui only. Its preset/style naming is a useful reference. |
| egui-shadcn / iced-shadcn | `egui-shadcn` 0.5.0, `iced-shadcn` 0.5.1 (`FerrisMind/shadcn-rs`) | 2026-03-11 / 2026-10-27 | egui 0.33 / iced 0.14 | MIT (egui), MIT OR Apache-2.0 (iced) | d | Exist. Framework mismatch. Marked unstable. |
| leptos-use | `leptos-use` 0.20.0 | 2026-10-20 | Leptos 0.8 | MIT OR Apache-2.0 | a | Feature-gated hooks: color mode, storage, clipboard, element size, debounce. |
| leptos-chartistry | `leptos-chartistry` 0.2.3 | 2026-01-23 | Leptos 0.8 (depends on leptos-use ^0.18) | MPL-2.0 | c | SVG output. MPL-2.0 is not MIT/Apache, and the second leptos-use version adds size. |
| forge-charts | `forge-charts` 0.3.7 | 2026-08-30 | Leptos 0.8 CSR | MIT OR Apache-2.0 | b | Pure SVG, no JS. Young project (3,853 downloads). |
| Lucide for Leptos | `lucide-leptos` 3.63.0; `leptos_icons` 0.7.1 + `icondata_lu`; `lepticons` 0.13.2 | 2026-10-29 / 2026-01-04 / 2026-10-30 | Leptos 0.8 | MIT (Lucide data ISC) | b | Wasm size is undocumented. For about 20 icons, inline the SVG paths. |
| leptos_toaster | `leptos_toaster` 0.3.0 | 2026-07-15 | Leptos 0.8 (+ leptos_meta) | MIT | c | The copied rust-ui toast or sonner is enough. |
| leptos_virtual_scroller | `leptos_virtual_scroller` 0.1.1 | 2025-12-25 | Leptos 0.8 (leptos-use ^0.16) | MIT | d | 0 stars. Second leptos-use version. |
| Command palette crate | none found (`leptos-cmdk`, `leptos_cmdk`, `leptos-command-palette` do not exist) | - | - | - | - | Use the copied rust-ui `command.rs`. |
| leptos-hotkeys | `leptos-hotkeys` 0.2.2 | 2024-07-04 | Leptos 0.6 | MIT | d | Wrong Leptos version. |
| similar | `similar` 3.3.0 | 2026-12-12 | Plain Rust | Apache-2.0 | a (optional) | Line diff for the Fixes view, if the diff is not computed before the page is built. |

## 2. Details per library

### Rust/UI (rust-ui.com, `rust-ui/ui`, `rust-ui/leptos-ui`)

**Name and status**
- The project split in two. `rust-ui/ui` now describes itself as "Rust/UI — Dioxus", built on Dioxus 0.7 (https://github.com/rust-ui/ui, README).
- rust-ui.com calls itself "a cross-platform component registry for Dioxus and Rust fullstack applications". Its nav links to a separate "Leptos UI" site (https://www.rust-ui.com/).
- The Leptos registry lives at https://github.com/rust-ui/leptos-ui and https://leptos.rust-ui.com/. It is MIT licensed and was last pushed 2026-09-22. It is a submodule of `rust-ui/ui` (`.gitmodules` in https://github.com/rust-ui/ui).
- Crates still serve Leptos 0.8:
  - `leptos_ui` 0.3.22 (2026-04-03) depends on `leptos ^0.8` (https://crates.io/crates/leptos_ui).
  - `tw_merge` 0.1.22 (2026-09-24) is maintained in the monorepo (https://crates.io/crates/tw_merge).
  - Both have MIT licences. `rust-ui/ui` has 874 stars.

**Components**
- `app_crates/registry/src/ui` in `rust-ui/leptos-ui` has 86 public component files (https://github.com/rust-ui/leptos-ui).
- New since our copy of 24 components: `action_bar`, `alert_dialog`, `bento_grid`, `chips`, `collapsible`, `context_menu`, `data_grid`, `data_table`, `dialog`, `drawer`, `dropdown_menu`, `expandable`, `hover_card`, `input_group`, `marker`, `menubar`, `multi_select`, `pagination`, `popover`, `scroll_area`, `select`, `select_native`, `shimmer`, `sonner`, `spinner`, `stepper`, `switch`, `theme_toggle`, `toaster`, `toast_wrapper`, `charts` and others.
- 31 hooks, including `use_virtual_scroll`, `use_grid_virtual_scroll`, `use_column_state`, `use_cell_selection`, `use_copy_clipboard`, `use_theme_mode`, `use_resizable` and `use_history_stack`.

**Usable: (b)**
- Data grid and virtual scroll: `use_virtual_scroll` is plain Leptos plus `wasm_bindgen` closures. It renders the visible rows plus `BUFFER_ROWS = 5` (https://github.com/rust-ui/leptos-ui/blob/main/app_crates/registry/src/hooks/use_virtual_scroll.rs).
- Command and sheet: these inject inline `<script>` blocks for keyboard handling and filtering. In `command.rs`, filtering hides items with `style.display` (https://github.com/rust-ui/leptos-ui/blob/main/app_crates/registry/src/ui/command.rs). This works offline because the script is inline. A strict CSP would block it.
- Charts: `AreaChart` only writes `data-chart-*` attributes. The site renders them with `public/cdn/apexcharts.5.3.6.min.js` and `public/app_components/chart_init.js` (repo tree, https://github.com/rust-ui/leptos-ui). Not usable offline within the budget.

**Design ideas**
1. Data grid:
   - Sticky left-pinned columns. Offsets are cumulative column widths, starting at 60px after the checkbox column.
   - Fixed 36px rows.
   - Sort and pin in a header dropdown.
   - Column-visibility multi-select in the toolbar.
   - Copy via context menu with a toast.
   - Source: https://www.rust-ui.com/docs/components/data-grid. The same code is in the Leptos `data_grid.rs`, whose header says it is "Source: https://tablecn.com/data-grid".
2. Display logic in data: a `StyledGridCell { class, value }` type keeps per-cell styling (severity colour) out of the view code (`data_grid.rs`, same repo).
3. Sheet: slides with `transition-transform duration-300`. The backdrop is `bg-black/50` and fades via `data-[state=open]:opacity-100`. Uses `overscroll-y-contain` (https://github.com/rust-ui/leptos-ui/blob/main/app_crates/registry/src/ui/sheet.rs).
4. Toggle group: `rounded-sm` items with `focus-visible:ring-[3px]` and `outline` and `default` variants. Use it as the segmented control for severity filters (`toggle_group.rs`, same repo).

### Dioxus Components (dioxuslabs.com/components, `DioxusLabs/dioxus-components`)

**Name and status**
- https://dioxuslabs.com/components returned only a navigation shell in the fetch. The components live at https://github.com/DioxusLabs/dioxus-components. The old URL `DioxusLabs/components` redirects there.
- MIT OR Apache-2.0, 365 stars, pushed 2026-12-15.
- Main pins `dioxus = "=0.8.0-alpha.4"`. A `v0.7` branch serves Dioxus 0.7 (README and `Cargo.toml`).
- On crates.io, `dioxus-primitives` is a 0.0.0 placeholder from 2025-04-13. The crate named `dioxus-components` (0.1.2) belongs to an unrelated repo, `LeTri234/dioxus_component` (https://crates.io/crates/dioxus-components).

**Components**
- 45 styled components, including sheet, sidebar, tabs, toggle_group, tooltip, popover, toast, virtual_list, toolbar, tag_group and scroll_area.
- Primitives include `virtual` (virtualizer) and `virtual_list` (repo tree).
- No chart, tree, diff or command component.

**Usable: (b)**, for CSS only. Dioxus RSX does not run in Leptos.

**Design ideas**
1. Light/dark switch with CSS custom properties alone. The `--dark: initial; --light: ;` toggle and `var(--dark, X) var(--light, Y)` pairs give each token both values in one declaration. It works with `html[data-theme]` and with `prefers-color-scheme` (https://github.com/DioxusLabs/dioxus-components/blob/main/components/assets/dx-components-theme.css).
2. Paired status tokens: a background and a foreground per state, for example `--primary-warning-color` #fffbeb with `--secondary-warning-color` #f59e0b (same file). Maps directly onto severity chips.

### dioxus-shadcn / dioxus-shadcn-cli

**Name and status**
- Both crates are at 0.8.0 (2026-11-26). Repo: https://github.com/dioxuspress/dioxus-ui. MIT, 1 star, pushed 2026-12-15.
- Targets Dioxus 0.7 (https://crates.io/crates/dioxus-shadcn).

**Components**
- The README says "100 shadcn/ui-style components" in one place and 83 in another. The generated catalog says "Public components: 100" (https://github.com/dioxuspress/dioxus-ui/blob/main/docs/components/catalog.md).
- Relevant ones: Command, Kbd, Toggle Group, Filter (pill bar), Sheet, Tooltip, Popover, Sidebar, Tree (WAI-ARIA keyboard), Data Table, Chart ("SVG chart composition parts"), Stat, Timeline, Diff (an image before/after slider, not a code diff), Empty and Theme Controller.

**Usable: (b)**
- Dioxus only, but Tailwind v4 classes port directly.
- Theme presets are "ported from daisyUI" (33 presets, README). daisyUI is MIT (https://github.com/saadeghi/daisyui).

**Design ideas**
1. Named theme presets as CSS blocks applied on the root, with `dxui theme add <name>` (README, https://github.com/dioxuspress/dioxus-ui). Matches our named presets.
2. Data Table state as pure helper functions such as `data_table_toggle_sort`, `data_table_page_window` and `data_table_toggle_column`. Sorted headers use `aria-sort` and selected rows use `data-selected` (https://github.com/dioxuspress/dioxus-ui/blob/main/docs/components/data-table.md).
3. "Filter: radio-style filter pill bar with automatic reset button when an option is selected" (catalog). Fits severity and agent filters.
4. Stat: "statistic group with title, value, description, and figure" (catalog). A KPI tile layout.
5. Components avoid `eval`, so they work under `script-src 'self' 'wasm-unsafe-eval'` (README).

### leptos-shadcn-ui

- `leptos-shadcn-ui` 0.9.0 (2025-09-20), MIT, Leptos ^0.8. It depends on more than 50 `leptos-shadcn-*` sub-crates plus `tailwind_fuse` (https://crates.io/crates/leptos-shadcn-ui).
- The repo https://github.com/cloud-shuttle/leptos-shadcn-ui says: "This repository was archived by the owner on Nov 15, 2026."
- Its README contradicts itself on component count (38 vs 46), test counts ("500+" vs "300+") and version (footer "0.2.0", "December 2024").

**Usable: (d)**. Archived, and the claims are unreliable.

### GPUI Kit / gpui-component (Longbridge)

**Name and status**
- `gpui-kit` 1.0.0 and `gpui-component` 1.0.0 were both published 2026-12-14. Apache-2.0 (https://crates.io/crates/gpui-component).
- https://github.com/longbridge/gpui-component redirects to https://github.com/longbridge/gpui-kit (23,027 stars, pushed 2026-12-16).
- https://gpui-kit.com/ exists and claims "75+ components and primitives".
- Targets GPUI 0.3.0 on desktop. Web runs "through wasm32-unknown-unknown" with GPUI's own renderer, not the DOM (https://gpui-kit.com/).

**Components**
- `crates/component/src` has 87 modules (repo tree).
- Relevant: table, virtual_list, tree, command, kbd, sidebar, notification, tooltip, popover, sheet, chart, plot, diff, highlighter, dock, status_bar, description_list, searchable_list, setting and history.

**Usable: (c)**. Different framework and renderer.

**Design ideas**
1. Split tables into "Table" for "straightforward display" and "DataTable" for "large, interactive datasets". DataTable has virtual scrolling, column resize and move, sorting, and cell and row selection (https://gpui-kit.com/component/table).
2. Theme tokens `table_even` and `table_hover` for zebra rows and row hover (same page).
3. Separate `diff`, `highlighter`, `kbd` and `description_list` modules, one per drawer concern (repo tree, https://github.com/longbridge/gpui-kit).

### Slint, Iced, egui

**Slint**
- `slint` 1.19.1 (2026-11-24). Licence `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` (https://crates.io/crates/slint).
- Targets "desktop, mobile, web, and embedded" (https://slint.dev/).
- **Usable: (d)**. Own DSL and renderer. Licence is outside MIT/Apache.

**Iced**
- `iced` 0.14.0 (2025-12-07), MIT, 32,302 stars (https://crates.io/crates/iced).
- "inspired by Elm" (https://book.iced.rs/).
- **Usable: (d)**. Renders its own widgets, not the DOM.

**egui**
- `egui` 0.38.1 (2026-12-15), MIT OR Apache-2.0.
- Web needs "Wasm and WebGL support". Web screen reader support is "experimental". Large UIs in scroll areas "can be slow" because layout runs every frame (https://github.com/emilk/egui).
- **Usable: (d)**.

### Thaw UI

**Name and status**
- `thaw` 0.4.8 (2025-08-03) depends on `leptos ^0.7.7`.
- The only release on Leptos 0.8 is `0.5.0-beta` (2025-05-03, `leptos ^0.8.0`). Repo main uses Leptos 0.8.5 but has not been released since (https://crates.io/crates/thaw, https://github.com/thaw-ui/thaw).
- MIT, 619 stars, last push 2026-05-07.
- The docs site https://thawui.vercel.app/ renders client side, so the fetch returned only the title.

**Components**
- 60 component directories in `thaw/src`, including table, tree, drawer, tab_list, toast, message_bar, tooltip, popover, menu, nav, skeleton, progress_bar and loading_bar.
- Styling is per-component CSS plus a theme struct written out as CSS variables (`WriteCSSVars`).

**Usable: (b)**. Beta-only Leptos 0.8 support. Its CSS-in-Rust theme duplicates Tailwind.

**Design ideas**
1. Fluent token scale (https://github.com/thaw-ui/thaw/blob/main/thaw/src/theme/common.rs):
   - Font sizes 10/12/14/16/20/24/28/32/40/60px, with line heights 16/20/22/28px.
   - Spacing 2/4/6/8/10/12/16/24px.
   - Radius 2/4/6/8px.
   - Durations 50/100/200/250/300ms.
   - Curves, e.g. `curve_decelerate_mid: cubic-bezier(0,0,0,1)`.
   - A separate `font_family_numeric` for numbers.
2. Tree with `tree`, `tree_item` and `tree_item_layout` parts: the layout part holds icon, label and aside (repo tree under `thaw/src/tree`). A pattern for the TF tree.
3. MessageBar, an inline status bar separate from toasts (`thaw/src/message_bar`). Use it for persistent notices such as "Blind spots: 3 agents skipped".

### Leptix

- `leptix_primitives` 0.2.3 (2024-11-22) depends on `leptos ^0.6`. Repo https://github.com/leptix/leptix: 116 stars, last push 2024-11-22, "in early development".
- It has 16 primitives (Accordion, Tabs, Toggle Group, Toolbar, Scroll Area and others). Per the README, "Dialogs and components that require floating functionality are not yet implemented".
- The crate `leptix` 0.1.2 (Leptos 0.8) is an unrelated project (https://github.com/nishujangra/leptix, 0 stars).

**Usable: (d)**.

### Leptodon

- `leptodon` 1.7.0 (2026-10-02), Apache-2.0, 40 stars, pushed 2026-12-10 (https://github.com/openanalytics/leptodon).
- Credits Flowbite for design and Thaw for architecture (README).
- Depends on `leptos ^0.8.21`, `leptos_router`, `leptos_meta`, `leptos-struct-table ^0.19.1` and `leptos-use ^0.19.2`, with exact pins `web-sys =0.3.104` and `wasm-bindgen =0.2.127` (https://crates.io/crates/leptodon).
- About 38 components, including table, toast, tabs, popover, codeblock, darkmode and infolabel (repo tree).
- Has a `csr` feature. The demo is an SSR app.

**Usable: (c)**. The exact pins risk conflicts with our toolchain, and the extra crates cost size.

### leptos-struct-table

- `leptos-struct-table` 0.20.0 (2026-11-19), MIT OR Apache-2.0, 260 stars, pushed 2026-12-14 (https://crates.io/crates/leptos-struct-table).
- Depends on `leptos ^0.8` and leptos-use 0.20 sub-crates.
- The README compatibility table still says "0.15 – 0.19" for Leptos 0.8 (https://github.com/Synphonyte/leptos-struct-table).

**Features** (https://docs.rs/leptos-struct-table/latest/leptos_struct_table/)
- `#[derive(TableRow)]`.
- Display strategies: Virtualization (default, "Only the visible rows are rendered"), InfiniteScroll and Pagination.
- Multi-column sort, single or multi selection.
- Custom cell, header and row renderers.
- "Headless - No default styling", with a `TailwindClassesPreset`.
- `impl_vec_data_provider` for a plain `Vec<T>`.

**Usable: (a)**, but measure the wasm delta first. No size figures are published.

**Design ideas**
1. Header-click multi-column sort with priority order.
2. A class-provider trait that sets all Tailwind classes in one place.
3. Per-field `format` and `getter` for computed columns such as "rule · agent".

### Freya, Relm4, Floem

**Freya**
- `freya` 0.5.4 (2026-12-13), MIT. Skia renderer. Targets Linux, Windows, macOS, Android and Web (https://freyaui.dev/).
- **Usable: (d)**. Not DOM.

**Relm4**
- `relm4` 0.11.0 (2026-04-08), Apache-2.0 OR MIT. "based on GTK which supports Windows, MacOS and Linux" (https://relm4.org/).
- **Usable: (d)**.

**Floem**
- `floem` 0.2.0 (2024-11-14), MIT. Repo active, pushed 2026-12-16.
- "Floem supports Windows, macOS and Linux". Signals are inspired by leptos_reactive (https://github.com/lapce/floem).
- **Usable: (d)**.

### shadcn-egui, egui-shadcn, iced-shadcn

**shadcn-egui**
- `shadcn-egui` 0.10.1 (2026-12-08), MIT, egui ^0.38, 13 stars (https://github.com/oetiker/shadcn-egui).
- 15 components. Seven shadcn v4 styles (vega, nova, maia, lyra, mira, luma, rhea). Presets via `Preset::from_code`. Fonts are opt-in features.
- **Usable: (c)**. The preset-code idea (one string that encodes style, palette, font and radius) could serve named themes.

**egui-shadcn and iced-shadcn**
- `egui-shadcn` 0.5.0 (egui ^0.33) and `iced-shadcn` 0.5.1 (iced ^0.14) both come from https://github.com/FerrisMind/shadcn-rs (99 stars).
- The README warns "API is currently unstable".
- **Usable: (d)**.

### Other Leptos 0.8 crates

**leptos-use**
- `leptos-use` 0.20.0 (2026-10-20), MIT OR Apache-2.0. 90 cargo features (https://crates.io/crates/leptos-use).
- Relevant features: `use_color_mode`, `use_preferred_dark`, `storage`, `use_clipboard`, `use_event_listener`, `use_element_size`, `use_resize_observer`, `signal_debounced`, `use_intersection_observer`.
- Enable only what you need with `default-features = false`.

**leptos-chartistry**
- 0.2.3 (2026-01-23), MPL-2.0, depends on `leptos-use ^0.18` (https://crates.io/crates/leptos-chartistry).
- "Renders an SVG chart". Supports Line, Bar and Stack series, an HTML tooltip overlay, legends and guide lines (https://docs.rs/leptos-chartistry/latest/leptos_chartistry/).
- **Usable: (c)**. It would add a second leptos-use major version, and MPL-2.0 is file-level copyleft.

**forge-charts**
- 0.3.7 (2026-08-30), MIT OR Apache-2.0.
- "Pure-Rust + SVG interactive charts for Leptos CSR … no JS, no canvas, no Tailwind" (https://crates.io/crates/forge-charts).
- **Usable: (b)**. Read it for SVG scale and axis code. Sparklines are simpler to hand-write.

**Icons**
- `lucide-leptos` 3.63.0 (2026-10-29), MIT, from RustForWeb. Category features such as `charts`, `arrows` and `files` (https://crates.io/crates/lucide-leptos).
- `leptos_icons` 0.7.1 with `icondata` 0.7.0 / `icondata_lu`, MIT. Version 0.7.0 targets Leptos 0.8 (https://github.com/carloskiki/leptos-icons).
- `lepticons` 0.13.2, MIT (https://crates.io/crates/lepticons).
- None of these documents its wasm size impact.
- Lucide's own licence is ISC (https://github.com/lucide-icons/lucide/blob/main/LICENSE).

**Toasts**
- `leptos_toaster` 0.3.0 (2026-07-15), MIT. "heavily inspired by sonner". Depends on `leptos_meta` (https://github.com/SorenHolstHansen/leptos_toaster).
- `leptos-sonner` does not exist on crates.io.

**Virtual lists**
- `leptos_virtual_scroller` 0.1.1 (2025-12-25): 0 stars, no licence file on GitHub, depends on `leptos-use ^0.16` (https://github.com/Ovenoboyo/leptos_virtual_scroller).
- `leptos-virtual-scroll` and `leptos_virtual_list` do not exist.

**Command palette and hotkeys**
- No Leptos command palette crate was found.
- `leptos-hotkeys` 0.2.2 targets Leptos 0.6 (https://crates.io/crates/leptos-hotkeys).

**Diff**
- `similar` 3.3.0 (2026-12-12), Apache-2.0 (https://crates.io/crates/similar). A framework-free line and word diff.

## 3. Recommended for the rosfix dashboard

### Add as dependencies (Leptos 0.8 CSR, offline)

1. **`leptos-use` 0.20**, `default-features = false`, with features `use_color_mode`, `storage`, `use_clipboard`, `use_event_listener`, `use_element_size`, `signal_debounced`.
   - Views: theme toggle and presets (all views), copy-fix button (Drawer, Fixes), Ctrl+K listener (Command palette), search debounce (Findings).
2. **`leptos-struct-table` 0.20**, only if a test build shows an acceptable wasm delta. Otherwise skip it and use item 4.
   - View: Findings (5,000 virtualized rows, multi-sort, Tailwind class provider).
3. **`similar` 3.3**, only if the fix diff is not already computed when the page is built.
   - Views: Drawer, Fixes.

### Port as CSS or markup (copy with attribution)

4. **rust-ui Leptos registry** (https://github.com/rust-ui/leptos-ui, MIT):
   - `hooks/use_virtual_scroll.rs` and `ui/data_grid.rs` patterns: Findings (pinned first column, 36px rows, header sort and pin menu, column-visibility multi-select).
   - `ui/popover.rs`, `ui/hover_card.rs`, `ui/scroll_area.rs`, `ui/context_menu.rs`, `ui/sonner.rs`: Findings filters, Launch graph node hover, Drawer code scroll, copy actions.
   - `ui/theme_toggle.rs`: header.
   - Skip `charts.rs`: it needs ApexCharts.
5. **dioxus-shadcn Tree, Stat, Filter, Kbd and theme preset CSS** (MIT, presets from daisyUI MIT):
   - Tree: TF tree, with WAI-ARIA tree keys.
   - Stat: Overview KPI tiles.
   - Filter pill bar: Findings severity and agent filters.
   - Presets: named themes.
6. **Dioxus Components `dx-components-theme.css`** (MIT OR Apache-2.0): the `--dark`/`--light` single-declaration token technique for light-first plus dark. Paired background/foreground status tokens for severity (all views).
7. **Lucide SVG paths inlined** as Rust consts for about 20 icons (ISC). No icon crate.
   - Views: all views and the Command palette.
8. **Hand-written SVG sparklines and history bars.** forge-charts can serve as a code reference.
   - Views: Overview sparklines, History compare.

### Design patterns to adopt

9. **Thaw token scale** for spacing, radius, duration and curves (`common.rs`). Use a separate numeric font stack with tabular figures for KPI values.
   - Views: Overview, History.
10. **Table vs DataTable split** (GPUI Kit). A plain table for small lists, a virtual grid only for Findings. Zebra and hover via `--table-even` and `--table-hover` tokens.
    - Views: Blind spots and Fixes use the plain table. Findings uses the grid.
11. **`StyledGridCell { class, value }`**: severity styling decided in data, not in view code.
    - Views: Findings, Drawer.
12. **Sheet motion**: `transition-transform duration-300`, `bg-black/50` backdrop fade, `overscroll-y-contain`.
    - View: Drawer.
13. **Command list keyboard model**: visible-items index, `aria-selected`, `scrollIntoView({block:'nearest'})`. Port it to Rust event handlers to avoid inline JS.
    - View: Command palette.
14. **Thaw MessageBar-style inline notice**, separate from toasts.
    - Views: Blind spots, History ("baseline missing").
15. **Launch graph**: no library fits. Keep the Rust-computed layout and SVG. Use the hover_card pattern for node details and the GPUI-style dock/resizable split for the graph and detail pane.

## 4. Claims that did not check out

- **"Rust/UI (rust-ui.com, github rust-ui/ui)" as the Leptos library.**
  - rust-ui.com and `rust-ui/ui` now target Dioxus 0.7 only.
  - The Leptos registry moved to `rust-ui/leptos-ui` / https://leptos.rust-ui.com/. Last push 2026-09-22.
  - `leptos_ui` 0.3.22 still targets Leptos 0.8 (https://github.com/rust-ui/ui, https://crates.io/crates/leptos_ui).
- **Rust/UI charts.** They are not pure Rust. They load `apexcharts.5.3.6.min.js` from the site's `public/cdn` (https://github.com/rust-ui/leptos-ui).
- **Dioxus Components at dioxuslabs.com/components.**
  - The page returned no component content when fetched.
  - The real repo is `DioxusLabs/dioxus-components` and targets Dioxus 0.8-alpha on main.
  - The crates.io crate `dioxus-components` belongs to a different author. `dioxus-primitives` on crates.io is an empty 0.0.0.
- **dioxus-shadcn component count.** The README says both 100 and 83.
- **leptos-shadcn-ui.** It exists but was archived on 2026-11-15. Its README gives conflicting counts and versions.
- **GPUI Kit vs gpui-component.** Not alternatives: gpui-component is the styled layer of GPUI Kit. `longbridge/gpui-component` redirects to `longbridge/gpui-kit`. Both crates are at 1.0.0 (2026-12-14).
- **Thaw as a Leptos 0.8 library.** The latest stable release (0.4.8) targets Leptos 0.7. Leptos 0.8 is only in `0.5.0-beta` from 2025-05.
- **Leptix as Radix primitives for Leptos.**
  - The primitives crate is `leptix_primitives`. It targets Leptos 0.6 and has had no commits since 2024-11-22.
  - The crate `leptix` is a different, unrelated project.
- **Floem.** Its latest crates.io release is 0.2.0 from 2024-11-14, although the repo is active.
- **shadcn-egui and iced-shadcn.** Both exist. shadcn-egui is from oetiker. iced-shadcn is from FerrisMind, together with egui-shadcn.
- **Licences outside MIT/Apache.**
  - Slint: GPL-3.0, royalty-free or commercial.
  - leptos-chartistry: MPL-2.0.
  - `leptos-lucide` 0.1.1: AGPL-3.0. Do not confuse it with `lucide-leptos`.
- **leptos-struct-table compatibility table.** The README says 0.15–0.19 for Leptos 0.8, but 0.20.0 also depends on `leptos ^0.8`.
- **Leptos crates that do not exist.** No command palette crate exists under the common names (`leptos-cmdk`, `leptos_cmdk`, `leptos-command-palette`). `leptos-sonner`, `leptos-virtual-scroll` and `leptos_virtual_list` also do not exist.
