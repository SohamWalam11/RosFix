# Component inventory for the rosfix dashboards

Sources, read 14 December 2026:

- Dioxus components (MIT OR Apache-2.0), gallery at https://dioxuslabs.github.io/dioxus-components/ and repo DioxusLabs/dioxus-components. It has 44 components. Each is plain class-based CSS (`.dx-card`, `[data-style]`) plus Rust/WASM primitives that handle keyboard and focus. The CSS can be reused in a page with no scripts; the keyboard behaviour cannot.
- GPUI Kit v1.0.0 (Apache-2.0 code, CC BY 4.0 docs, by Longbridge), at https://gpui-kit.com/component/. It has 79 components and targets GPUI desktop apps only, with no web target, so it is used as a design reference only. If we reuse its text or illustrations, CC BY 4.0 requires attribution.

Two dashboards use these components:

- **A**: the admin console, a Cloudflare Worker that renders server-side HTML with no scripts.
- **U**: the user dashboard (`rosfix dashboard`), served locally.

## Taken from Dioxus: we reuse the CSS and markup

| Component | Where we use it | A | U |
|---|---|---|---|
| card (header, title, description, action, content, footer) | every panel; KPI card with a target progress bar, like the "Active users · 30d" demo | ✓ | ✓ |
| badge (primary, secondary, destructive, outline) | change pills, severity, "new", "waiting for data" | ✓ | ✓ |
| button (primary, secondary, outline, ghost, link; sizes xs to lg) | Compare, Export CSV, Apply fix | ✓ | ✓ |
| tabs | the tab bar | ✓ | ✓ |
| toggle group | period picker (7 / 30 / 90 days / 13 months), platform picker | ✓ | ✓ |
| select, dropdown menu | report month, workspace or package filter | ✓ | ✓ |
| tooltip, hover card | definition of each metric, rule summary when hovering a rule ID | ✓ | ✓ |
| progress | fix trust, telemetry opt-in share, coverage | ✓ | ✓ |
| sidebar | the left navigation | ✓ | ✓ |
| sheet | finding detail drawer | | ✓ |
| dialog, alert dialog | confirm "apply fix" or "undo fix" | | ✓ |
| popover | chart point detail, filter panel | ✓ | ✓ |
| calendar, date picker | custom date range | ✓ | |
| skeleton | loading state while the cron copy is pending | ✓ | ✓ |
| separator, scroll area | layout | ✓ | ✓ |
| switch | settings: telemetry, auto-fix | | ✓ |
| toast | "fix written", "copied" | | ✓ |
| avatar | issue authors on the feedback wall | ✓ | |
| pagination, virtual list | long findings list, issues | ✓ | ✓ |
| accordion, collapsible | blind spots, rule docs, "why" explanations | | ✓ |
| toolbar | chart header actions | ✓ | ✓ |
| tag group | rule or agent filters | | ✓ |
| item | list rows: issues, releases, events | ✓ | ✓ |

## Taken from GPUI Kit as patterns only: we build these in our own HTML/SVG

| Pattern | Use | A | U |
|---|---|---|---|
| Chart: area, line, bar, pie or donut, radar | already in `charts.js`; add the draw-in animation, a dashed reference line for the previous period, and an inside y-axis | ✓ | ✓ |
| Chart: Sankey | downloads → installs → active → returning, replacing the funnel bars | ✓ | |
| DataTable (sort, pinned first column, stripes, green and red change) | Sources, Versions, findings | ✓ | ✓ |
| Command palette plus Kbd | ⌘K / Ctrl+K jump to a tab, rule or file; keys sheet | | ✓ |
| Empty (media icon, title, description, action) | every "no data yet" state, such as telemetry | ✓ | ✓ |
| Sidebar group suffix (count badge), collapsible sidebar | counts next to Findings, Issues | ✓ | ✓ |
| StatusBar | last copy, sources ✓/✗, version | ✓ | ✓ |
| DescriptionList | finding metadata, release facts | ✓ | ✓ |
| Tabs: segmented and underline variants | segmented for the period, underline for the main tabs | ✓ | ✓ |
| DatePicker presets (last 7, 30, 90 days, quarter) | period menu | ✓ | |
| Alert banner (info, success, warning, error) | "a source failed", "0.3.0 published" | ✓ | ✓ |
| Tree | TF tree, launch include tree | | ✓ |
| Diff | fix preview before `fix --write` | | ✓ |
| Badge count (99+) | open issues, new findings | ✓ | ✓ |
| Avatar initials on 12 OkLCH hues (meet WCAG AA) | issue authors, agents | ✓ | ✓ |
| Theme registry (light/dark presets such as Catppuccin, Tokyo Night, Flexoki) | 3–4 named themes instead of one grey | ✓ | ✓ |
| GridLayout (drag and resize widgets) | later, for the user dashboard only | | (later) |

## Visual tokens, starting from dioxus `dx-components-theme.css`

- Neutrals (dark / light): `#0a0a0a`/`#fff`, `#141313`/`#f8f8f8`, `#262626`/`#f5f5f5`, `#232323`/`#e5e5e5`; text `#fafafa`/`#000`, muted `#a1a1a1`/`#848484`.
- Focus ring: `0 0 0 3px` `#2b7fff` at 50%.
- Error `#dc2626`, success `#10b981`, warning `#f59e0b`.
- Card: radius 1rem, shadow `0 2px 10px rgb(0 0 0 / 10%)`, gap 1.5rem. Button: radius .5rem, 14px, weight 500, 150 ms transitions.
- Theme switching: `html[data-theme]`, falling back to `prefers-color-scheme`.
