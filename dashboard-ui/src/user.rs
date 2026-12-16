//! The user dashboard: the current scan and the history rosfix keeps on this computer.
//!
//! Layout (rust-ui): a collapsible sidenav (block sidenav-09), a top bar with breadcrumb,
//! command palette and theme toggle, and one view at a time. A finding opens in a right
//! sheet while the list stays visible. Keys: Ctrl+K palette, `/` search, g then o/f/x/t/u/a
//! to switch views, j/k to move, Enter to open, c to copy the location, 1-3 for one severity.

use crate::charts::{Point, Ranked, Stack, StackedBars, Trace};
use crate::data::{Agent, Dashboard, Finding, Source};
use crate::fmt::{self, cap, count, num};
use crate::hooks;
use crate::shell::{Change, Figure, Good, Icon, SectionHead, ThemeToggle};
use crate::ui::accordion::{Accordion, AccordionContent, AccordionItem, AccordionTrigger};
use crate::ui::badge::{Badge, BadgeSize, BadgeVariant};
use crate::ui::breadcrumb::{Breadcrumb, BreadcrumbItem, BreadcrumbList, BreadcrumbPage, BreadcrumbSeparator};
use crate::ui::button::{Button, ButtonSize, ButtonVariant};
use crate::ui::button_group::ButtonGroup;
use crate::ui::callout::{Callout, CalloutVariant};
use crate::ui::card::{Card, CardContent, CardDescription, CardHeader, CardTitle};
use crate::ui::command::{CommandItem, CommandPalette};
use crate::ui::empty::{Empty, EmptyDescription, EmptyHeader, EmptyTitle};
use crate::ui::item::{Item, ItemActions, ItemContent, ItemDescription, ItemSize, ItemTitle, ItemVariant};
use crate::ui::kbd::{Kbd, KbdGroup};
use crate::ui::sheet::{Sheet, SheetBody, SheetDescription, SheetFooter, SheetHeader, SheetSide, SheetTitle};
use crate::ui::sidenav::{NavItem, Sidenav, SidenavItems};
use crate::ui::status::{StatusDot, StatusVariant};
use crate::ui::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use crate::ui::toast::{use_toast, Toaster, Toasts};
use crate::ui::toggle_group::{ToggleGroup, ToggleGroupItem};
use crate::ui::tooltip::{Tooltip, TooltipContent, TooltipPosition};
use leptos::html;
use leptos::prelude::*;
use std::collections::BTreeMap;

const SEVS: [(&str, &str, &str, &str); 3] = [
    // key, word, plural, icon
    ("error", "Error", "errors", "x"),
    ("warning", "Warning", "warnings", "alert"),
    ("info", "Note", "notes", "info"),
];

const VIEWS: [(&str, &str, &str, &str); 6] = [
    // value, label, icon, key after g
    ("overview", "Overview", "overview", "o"),
    ("findings", "Findings", "list", "f"),
    ("fixes", "Fixes", "zap", "x"),
    ("trends", "Trends", "trend", "t"),
    ("usage", "Usage", "activity", "u"),
    ("agents", "Agents", "agents", "a"),
];

fn sev_class(key: &str) -> &'static str {
    match key {
        "error" => "text-destructive",
        "warning" => "text-warning-dark dark:text-warning",
        _ => "text-muted-foreground",
    }
}

fn sev_badge(key: &str) -> BadgeVariant {
    match key {
        "error" => BadgeVariant::Destructive,
        "warning" => BadgeVariant::Warning,
        _ => BadgeVariant::Secondary,
    }
}

fn sev_rank(key: &str) -> u8 {
    match key {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    }
}

fn view_label(v: &str) -> &'static str {
    VIEWS.iter().find(|x| x.0 == v).map_or("Overview", |x| x.1)
}

/// What the reader can narrow the findings to, and the page's view; shared by every view
/// that links into Findings.
#[derive(Clone, Copy)]
struct Filter {
    query: RwSignal<String>,
    sev: RwSignal<[bool; 3]>,
    rule: RwSignal<String>,
    fix_only: RwSignal<bool>,
    group: RwSignal<&'static str>,
    view: RwSignal<String>,
}

impl Filter {
    fn only_rule(&self, r: String) {
        self.rule.set(r);
        self.view.set("findings".into());
    }
    fn only_sev(&self, i: usize) {
        let mut s = [false; 3];
        s[i] = true;
        self.sev.set(s);
        self.rule.set(String::new());
        self.view.set("findings".into());
    }
    fn clear(&self) {
        self.query.set(String::new());
        self.sev.set([true; 3]);
        self.rule.set(String::new());
        self.fix_only.set(false);
    }
}

/// Everything the page shares between views: the filter, the open finding and the overlays.
#[derive(Clone, Copy)]
struct Page {
    f: Filter,
    selected: RwSignal<Option<Finding>>,
    drawer: RwSignal<bool>,
    palette: RwSignal<bool>,
    mobile_nav: RwSignal<bool>,
    cursor: RwSignal<usize>,
    search: NodeRef<html::Input>,
    toasts: Toasts,
    /// The workspace as an absolute path with forward slashes, when it is one.
    root: StoredValue<Option<String>>,
}

impl Page {
    fn open(&self, x: Finding) {
        self.selected.set(Some(x));
        self.drawer.set(true);
    }
    fn copy(&self, text: &str, what: &str) {
        if hooks::copy_text(text) {
            self.toasts.show(format!("Copied {what}"));
        } else {
            self.toasts.show("The browser did not allow copying");
        }
    }
}

fn absolute_root(ws: &str) -> Option<String> {
    let p = ws.replace('\\', "/");
    let b = p.as_bytes();
    (p.starts_with('/') || (b.len() > 2 && b[1] == b':' && b[2] == b'/'))
        .then(|| p.trim_end_matches('/').to_string())
}

#[component]
pub fn UserDashboard(d: Dashboard, source: Source) -> impl IntoView {
    view! { <Toaster><Dashboard d=d source=source /></Toaster> }
}

#[component]
fn Dashboard(d: Dashboard, source: Source) -> impl IntoView {
    let p = Page {
        f: Filter {
            query: RwSignal::new(String::new()),
            sev: RwSignal::new([true; 3]),
            rule: RwSignal::new(String::new()),
            fix_only: RwSignal::new(false),
            group: RwSignal::new("none"),
            view: RwSignal::new("overview".into()),
        },
        selected: RwSignal::new(None),
        drawer: RwSignal::new(false),
        palette: RwSignal::new(false),
        mobile_nav: RwSignal::new(false),
        cursor: RwSignal::new(0),
        search: NodeRef::new(),
        toasts: use_toast(),
        root: StoredValue::new(absolute_root(&d.scan.workspace)),
    };
    let f = p.f;
    let all = StoredValue::new(d.scan.findings.clone());
    let shown = Memo::new(move |_| filtered(&all, f));
    let fixes = d.scan.findings.iter().filter(|x| x.fix.is_some()).count() as u64;
    let nav = VIEWS
        .iter()
        .map(|(v, label, icon, _)| NavItem {
            value: v,
            label,
            icon,
            count: match *v {
                "findings" => Some(d.scan.findings_total),
                "fixes" => Some(fixes),
                "agents" => Some(d.scan.agents.len() as u64),
                _ => None,
            },
        })
        .collect::<Vec<_>>();
    let palette_items = palette_items(&d);
    let d = StoredValue::new(d);

    // Switching views starts at the top; the cursor starts on the first finding.
    Effect::new(move || {
        f.view.track();
        if let Some(w) = web_sys::window() {
            w.scroll_to_with_x_and_y(0.0, 0.0);
        }
    });
    Effect::new(move || {
        shown.track();
        p.cursor.set(0);
    });

    keys(p, shown);

    let ws = d.with_value(|d| fmt::base(&d.scan.workspace));
    let nav2 = nav.clone();
    view! {
        <div class="flex min-h-svh">
            <Sidenav items=nav active=f.view><Shortcuts /></Sidenav>
            <div class="flex min-w-0 flex-1 flex-col">
                <TopBar p=p d=d ws=ws />
                <main class="mx-auto w-full max-w-[1280px] flex-1 px-4 pt-6 pb-16 sm:px-8">
                    {move || match f.view.get().as_str() {
                        "findings" => findings(d.get_value(), p, shown),
                        "fixes" => fixes_view(d.get_value(), p),
                        "trends" => trends(d.get_value(), f),
                        "usage" => usage(d.get_value()),
                        "agents" => agents(d.get_value().scan.agents, f),
                        _ => overview(d.get_value(), p),
                    }}
                </main>
                <footer class="mx-auto flex w-full max-w-[1280px] flex-col gap-1 border-t px-4 py-6 text-xs text-muted-foreground sm:flex-row sm:justify-between sm:px-8">
                    <span>{d.with_value(|d| format!("Generated by rosfix {} on {}", d.rosfix, fmt::when(d.generated)))}</span>
                    <span>{match source {
                        Source::Address => "Your data is in this page's address after the # sign. Browsers do not send that part to the website, so it was not uploaded",
                        Source::Embedded => "This page is a file on your computer. It makes no network requests",
                    }}</span>
                </footer>
            </div>
        </div>
        <Sheet open=p.drawer label="Finding">
            {move || p.selected.get().map(|x| view! { <Detail x=x p=p /> })}
        </Sheet>
        <Sheet open=p.mobile_nav side=SheetSide::Left label="Views">
            <div class="flex h-14 items-center gap-2.5 px-4 font-semibold">"rosfix"</div>
            <div class="px-2">
                <SidenavItems items=nav2.clone() active=f.view on_pick=Callback::new(move |_| p.mobile_nav.set(false)) />
            </div>
        </Sheet>
        <CommandPalette open=p.palette items=palette_items on_pick=Callback::new(move |v: String| pick(p, v)) />
    }
}

/// The global keys. They do nothing while the focus is in a text field or the palette is open.
fn keys(p: Page, shown: Memo<Vec<Finding>>) {
    let f = p.f;
    let g_pending = RwSignal::new(false);
    let handle = window_event_listener(leptos::ev::keydown, move |e| {
        let k = e.key();
        if (e.ctrl_key() || e.meta_key()) && k.eq_ignore_ascii_case("k") {
            e.prevent_default();
            p.palette.update(|o| *o = !*o);
            return;
        }
        if p.palette.get_untracked() || hooks::typing() || e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        if g_pending.get_untracked() {
            g_pending.set(false);
            if let Some(v) = VIEWS.iter().find(|v| v.3 == k) {
                e.prevent_default();
                p.drawer.set(false);
                f.view.set(v.0.into());
            }
            return;
        }
        let on_findings = f.view.get_untracked() == "findings";
        match k.as_str() {
            "/" => {
                e.prevent_default();
                if !on_findings {
                    f.view.set("findings".into());
                }
                // the search field exists once the view has rendered
                set_timeout(
                    move || {
                        if let Some(el) = p.search.get_untracked() {
                            let _ = el.focus();
                        }
                    },
                    std::time::Duration::from_millis(0),
                );
            }
            "g" => {
                g_pending.set(true);
                set_timeout(move || g_pending.set(false), std::time::Duration::from_millis(1200));
            }
            "j" | "k" | "ArrowDown" | "ArrowUp" if on_findings => {
                let n = shown.with_untracked(|s| s.len());
                if n == 0 {
                    return;
                }
                e.prevent_default();
                let down = k == "j" || k == "ArrowDown";
                p.cursor.update(|c| *c = if down { (*c + 1).min(n - 1) } else { c.saturating_sub(1) });
                let i = p.cursor.get_untracked();
                if p.drawer.get_untracked() {
                    if let Some(x) = shown.with_untracked(|s| s.get(i).cloned()) {
                        p.selected.set(Some(x));
                    }
                }
                scroll_row(i);
            }
            "Enter" if on_findings && !p.drawer.get_untracked() => {
                if let Some(x) = shown.with_untracked(|s| s.get(p.cursor.get_untracked()).cloned()) {
                    e.prevent_default();
                    p.open(x);
                }
            }
            "c" => {
                if let Some(x) = p.selected.get_untracked().filter(|_| p.drawer.get_untracked()) {
                    p.copy(&format!("{}:{}", x.file, x.line), "the location");
                }
            }
            "1" | "2" | "3" => {
                p.drawer.set(false);
                f.only_sev(k.parse::<usize>().unwrap_or(1) - 1);
            }
            _ => {}
        }
    });
    on_cleanup(move || handle.remove());
}

fn scroll_row(i: usize) {
    if let Some(el) = document().get_element_by_id(&format!("finding-{i}")) {
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Nearest);
        el.scroll_into_view_with_scroll_into_view_options(&o);
    }
}

fn palette_items(d: &Dashboard) -> Vec<CommandItem> {
    let mut out: Vec<CommandItem> = VIEWS
        .iter()
        .map(|(v, label, icon, key)| CommandItem {
            group: "Views",
            icon,
            label: (*label).into(),
            detail: format!("g {key}"),
            value: format!("view:{v}"),
        })
        .collect();
    let mut rules: Vec<(&String, &u64)> = d.scan.rules.iter().collect();
    rules.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    out.extend(rules.into_iter().map(|(r, n)| CommandItem {
        group: "Rules",
        icon: "book",
        label: r.clone(),
        detail: count(*n, "finding", "findings"),
        value: format!("rule:{r}"),
    }));
    let mut files: BTreeMap<&str, u64> = BTreeMap::new();
    for x in &d.scan.findings {
        *files.entry(&x.file).or_default() += 1;
    }
    out.extend(files.into_iter().map(|(file, n)| CommandItem {
        group: "Files",
        icon: "file",
        label: file.to_string(),
        detail: count(n, "finding", "findings"),
        value: format!("file:{file}"),
    }));
    out.push(CommandItem {
        group: "Actions",
        icon: "terminal",
        label: "Copy the command that writes every verified fix".into(),
        detail: "rosfix fix --write".into(),
        value: "act:fix".into(),
    });
    out
}

fn pick(p: Page, v: String) {
    let f = p.f;
    p.drawer.set(false);
    if let Some(view) = v.strip_prefix("view:") {
        f.view.set(view.into());
    } else if let Some(r) = v.strip_prefix("rule:") {
        f.clear();
        f.only_rule(r.into());
    } else if let Some(file) = v.strip_prefix("file:") {
        f.clear();
        f.query.set(file.into());
        f.view.set("findings".into());
    } else if v == "act:fix" {
        p.copy("rosfix fix --write", "rosfix fix --write");
    }
}

#[component]
fn Shortcuts() -> impl IntoView {
    let row = |keys: Vec<&'static str>, what: &'static str| {
        view! {
            <div class="flex items-center justify-between gap-2">
                <span>{what}</span>
                <KbdGroup>{keys.into_iter().map(|k| view! { <Kbd>{k}</Kbd> }).collect_view()}</KbdGroup>
            </div>
        }
    };
    view! {
        <div class="mx-1 mb-1 flex flex-col gap-1.5 rounded-md border bg-background/60 p-2.5 text-xs text-sidenav-foreground/70">
            {row(vec!["Ctrl", "K"], "Go to")}
            {row(vec!["/"], "Search")}
            {row(vec!["j", "k"], "Move")}
            {row(vec!["Enter"], "Open")}
            {row(vec!["g", "f"], "Findings")}
        </div>
    }
}

#[component]
fn TopBar(p: Page, d: StoredValue<Dashboard>, ws: String) -> impl IntoView {
    let f = p.f;
    let (distro, generated, period) = d.with_value(|d| (d.scan.distro.clone(), d.generated, d.period.clone()));
    view! {
        <header class="sticky top-0 z-30 flex h-14 shrink-0 items-center gap-3 border-b bg-background/85 px-4 backdrop-blur sm:px-8">
            <Button variant=ButtonVariant::Ghost size=ButtonSize::IconSm class="md:hidden -ml-1.5" attr:aria-label="Views" on:click=move |_| p.mobile_nav.set(true)>
                <Icon name="menu" />
            </Button>
            <Breadcrumb class="min-w-0 flex-1" attr:aria-label="Breadcrumb">
                <BreadcrumbList class="flex-nowrap">
                    <BreadcrumbItem class="hidden sm:inline-flex">"rosfix"</BreadcrumbItem>
                    <BreadcrumbSeparator class="hidden sm:list-item" />
                    <BreadcrumbItem class="font-mono text-xs">
                        <Tooltip>
                            <span class="truncate max-w-[22ch]">{ws}</span>
                            <TooltipContent position=TooltipPosition::Bottom>{d.with_value(|d| d.scan.workspace.clone())}</TooltipContent>
                        </Tooltip>
                    </BreadcrumbItem>
                    <BreadcrumbSeparator />
                    <BreadcrumbItem><BreadcrumbPage>{move || view_label(&f.view.get())}</BreadcrumbPage></BreadcrumbItem>
                </BreadcrumbList>
            </Breadcrumb>
            <div class="hidden items-center gap-2 lg:flex">
                <Badge variant=BadgeVariant::Outline class="font-mono font-normal text-muted-foreground">
                    {format!("ROS {}", distro.unwrap_or_else(|| "?".into()))}
                </Badge>
                <Badge variant=BadgeVariant::Outline class="font-normal text-muted-foreground">{fmt::period(&period)}</Badge>
                <span class="text-xs text-muted-foreground">{format!("scanned {}", fmt::ago(generated))}</span>
            </div>
            <Button variant=ButtonVariant::Outline size=ButtonSize::Sm class="text-muted-foreground sm:w-56 sm:justify-start" attr:aria-label="Go to (Ctrl+K)" on:click=move |_| p.palette.set(true)>
                <Icon name="search" />
                <span class="hidden flex-1 text-left sm:inline">"Go to…"</span>
                <KbdGroup class="hidden sm:inline-flex"><Kbd>"Ctrl"</Kbd><Kbd>"K"</Kbd></KbdGroup>
            </Button>
            <ThemeToggle />
        </header>
    }
}

// ---- Overview

fn overview(d: Dashboard, p: Page) -> AnyView {
    let f = p.f;
    let s = &d.scan;
    let runs = &d.history.runs;
    // The command records the current scan as the last run: compare with the one before.
    let prev = (runs.len() >= 2).then(|| runs[runs.len() - 2].clone());
    let total = s.total();
    let (status, title, sub) = if s.errors > 0 {
        (
            StatusVariant::Bad,
            format!("{} to fix", count(s.errors, "error", "errors")),
            "Errors make a node fail or misbehave at runtime. They are listed first under Findings".to_string(),
        )
    } else if s.warnings > 0 {
        (
            StatusVariant::Warning,
            format!("No errors, {}", count(s.warnings, "warning", "warnings")),
            "Warnings are likely problems: a value that is ignored, or a dependency that installs may miss".to_string(),
        )
    } else if total > 0 {
        (StatusVariant::Good, "No errors or warnings".to_string(), format!("{} for information", count(s.notes, "note", "notes")))
    } else {
        (StatusVariant::Good, "Nothing found".to_string(), "rosfix checked this workspace and found no problems".to_string())
    };
    let counts = [s.errors, s.warnings, s.notes];
    let befores = prev.as_ref().map(|p| [p.errors, p.warnings, p.notes]);
    let figures = SEVS
        .iter()
        .enumerate()
        .map(|(i, (key, _, many, ic))| {
            let pick = Callback::new(move |_| f.only_sev(i));
            view! {
                <Figure label=cap(many) value=num(counts[i]) icon=*ic icon_class=sev_class(key) on_pick=pick>
                    <Change now=counts[i] before=befores.map(|b| b[i]) reference="last run" good=Good::Down />
                </Figure>
            }
        })
        .collect_view();
    let points: Vec<Point> = runs
        .iter()
        .map(|r| Point {
            ts: r.ts,
            value: r.total(),
            title: format!("{}, rosfix {}", fmt::when(r.ts), r.command),
            lines: [
                Some(count(r.total(), "finding", "findings")),
                Some(format!("{} errors, {} warnings, {} notes", num(r.errors), num(r.warnings), num(r.notes))),
                (r.fixes > 0).then(|| format!("{} written", count(r.fixes, "fix", "fixes"))),
                r.ms.map(|m| format!("analysed in {}", fmt::ms(m))),
            ]
            .into_iter()
            .flatten()
            .collect(),
        })
        .collect();
    let mut rules: Vec<(String, u64)> = s.rules.iter().map(|(k, v)| (k.clone(), *v)).collect();
    rules.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let nruns = runs.len();
    let fixable = s.fixable;
    let scope = format!(
        "{} packages · {} files · {} launch graphs · {} nodes",
        num(s.packages),
        num(s.files),
        num(s.launch_graphs),
        num(s.node_instances)
    );
    view! {
        <section class="flex flex-col gap-6">
            <Card class="gap-0 py-0">
                <div class="flex flex-wrap items-center gap-x-4 gap-y-2 px-5 py-4">
                    <StatusDot variant=status class="size-2.5" />
                    <div class="flex min-w-0 flex-1 flex-col gap-0.5">
                        <h1 class="text-xl font-semibold tracking-tight">{title}</h1>
                        <p class="text-sm text-muted-foreground">{sub}</p>
                    </div>
                    {(total > 0).then(|| view! {
                        <Button variant=ButtonVariant::Outline size=ButtonSize::Sm on:click=move |_| { f.clear(); f.view.set("findings".into()); }>
                            "View findings"<Icon name="chev" />
                        </Button>
                    })}
                </div>
                <div class="border-t px-5 py-2.5 font-mono text-xs text-muted-foreground">{scope}</div>
            </Card>
            <div class="grid grid-cols-2 gap-4 lg:grid-cols-4">
                {figures}
                <Figure label="Safe automatic fixes" value=num(s.fixable) icon="zap" icon_class="text-brand" on_pick=Callback::new(move |_| f.view.set("fixes".into()))>
                    {if fixable > 0 {
                        view! { <code class="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">"rosfix fix --write"</code> }.into_any()
                    } else {
                        view! { <span class="text-xs text-muted-foreground">"none available"</span> }.into_any()
                    }}
                </Figure>
            </div>
            <div class="grid gap-4 lg:grid-cols-[minmax(0,1.7fr)_minmax(0,1fr)]">
                <Card>
                    <CardHeader>
                        <CardTitle>"Findings per run"</CardTitle>
                        <CardDescription>{if nruns > 0 { format!("{} recorded in this workspace", count(nruns as u64, "run", "runs")) } else { String::new() }}</CardDescription>
                    </CardHeader>
                    <CardContent>
                        {if nruns >= 2 {
                            view! { <Trace points=points label="Findings per run" /> }.into_any()
                        } else {
                            view! { <EmptyBox text={if nruns == 1 { "One run recorded. The trace starts with your next rosfix check" } else { "No runs recorded yet. Every rosfix check adds a point" }} /> }.into_any()
                        }}
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader>
                        <CardTitle>"Findings by rule"</CardTitle>
                        <CardDescription>"Select a rule to list its findings"</CardDescription>
                    </CardHeader>
                    <CardContent>
                        <Ranked entries=rules active=Signal::from(f.rule) on_pick=Callback::new(move |r| f.only_rule(r)) />
                    </CardContent>
                </Card>
            </div>
        </section>
    }
    .into_any()
}

#[component]
fn EmptyBox(#[prop(into)] text: String) -> impl IntoView {
    view! {
        <Empty class="min-h-48 border-solid bg-muted/40">
            <EmptyHeader><EmptyDescription>{text}</EmptyDescription></EmptyHeader>
        </Empty>
    }
}

// ---- Findings

/// The findings the filter lets through, in the order the list shows them (by the grouping).
fn filtered(all: &StoredValue<Vec<Finding>>, f: Filter) -> Vec<Finding> {
    let q = f.query.get().trim().to_lowercase();
    let sev = f.sev.get();
    let rule = f.rule.get();
    let fix_only = f.fix_only.get();
    let group = f.group.get();
    let mut v: Vec<Finding> = all.with_value(|all| {
        all.iter()
            .filter(|x| {
                sev[sev_rank(&x.severity) as usize]
                    && (rule.is_empty() || x.rule == rule)
                    && (!fix_only || x.fix.is_some())
                    && (q.is_empty()
                        || format!(
                            "{} {} {} {} {}",
                            x.file,
                            x.rule,
                            x.message,
                            x.help.clone().unwrap_or_default(),
                            x.fix.clone().unwrap_or_default()
                        )
                        .to_lowercase()
                        .contains(&q))
            })
            .cloned()
            .collect()
    });
    match group {
        "file" => v.sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line))),
        "rule" => v.sort_by(|a, b| a.rule.cmp(&b.rule).then(a.file.cmp(&b.file)).then(a.line.cmp(&b.line))),
        _ => v.sort_by(|a, b| {
            sev_rank(&a.severity)
                .cmp(&sev_rank(&b.severity))
                .then(a.file.cmp(&b.file))
                .then(a.line.cmp(&b.line))
        }),
    }
    v
}

fn findings(d: Dashboard, p: Page, shown: Memo<Vec<Finding>>) -> AnyView {
    let f = p.f;
    let total = d.scan.findings_total;
    let listed = d.scan.findings.len() as u64;
    let mut sev_counts = [0u64; 3];
    for x in &d.scan.findings {
        sev_counts[sev_rank(&x.severity) as usize] += 1;
    }
    let mut rule_ids: Vec<String> = d.scan.findings.iter().map(|x| x.rule.clone()).collect();
    rule_ids.sort();
    rule_ids.dedup();
    let sev_items = SEVS
        .iter()
        .enumerate()
        .map(|(i, (key, _, many, ic))| {
            view! {
                <ToggleGroupItem title=format!("{} ({})", cap(many), i + 1) pressed=Signal::derive(move || f.sev.get()[i]) on:click=move |_| f.sev.update(|s| s[i] = !s[i])>
                    <Icon name=*ic class=format!("size-4 {}", sev_class(key)) />
                    <span class="hidden sm:inline">{cap(many)}</span>
                    <span class="num text-xs text-muted-foreground">{num(sev_counts[i])}</span>
                </ToggleGroupItem>
            }
        })
        .collect_view();
    let group_item = move |value: &'static str, label: &'static str| {
        view! {
            <ToggleGroupItem title=format!("Group by {label}") pressed=Signal::derive(move || f.group.get() == value) on:click=move |_| f.group.set(value)>
                {label}
            </ToggleGroupItem>
        }
    };
    view! {
        <section>
            <SectionHead title="Findings" note={if total > listed { format!("First {} of {}, errors first. rosfix check lists all", num(listed), num(total)) } else { String::new() }} />
            <div class="mb-3 flex flex-wrap items-center gap-2">
                <label class="relative flex min-w-56 flex-1 items-center">
                    <Icon name="search" class="pointer-events-none absolute left-3 size-4 text-muted-foreground" />
                    <input node_ref=p.search type="search" placeholder="Search files, rules and messages" aria-label="Search findings"
                        class="h-8 w-full rounded-md border border-input bg-transparent pl-9 pr-10 text-sm shadow-xs outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50"
                        prop:value=move || f.query.get() on:input=move |ev| f.query.set(event_target_value(&ev))
                        on:keydown=move |e| if e.key() == "Escape" { if let Some(el) = p.search.get() { let _ = el.blur(); } } />
                    <Kbd class="absolute right-2">"/"</Kbd>
                </label>
                <ToggleGroup label="Severity">{sev_items}</ToggleGroup>
                <select aria-label="Rule" class="h-8 rounded-md border border-input bg-background px-2 text-sm shadow-xs outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
                    prop:value=move || f.rule.get() on:change=move |ev| f.rule.set(event_target_value(&ev))>
                    <option value="">"All rules"</option>
                    {rule_ids.into_iter().map(|r| view! { <option value=r.clone()>{r.clone()}</option> }).collect_view()}
                </select>
                <ToggleGroup label="Fixes">
                    <ToggleGroupItem title="Only findings with a safe fix" pressed=Signal::derive(move || f.fix_only.get()) on:click=move |_| f.fix_only.update(|v| *v = !*v)>
                        <Icon name="zap" class="size-4 text-brand" />"Has fix"
                    </ToggleGroupItem>
                </ToggleGroup>
                <ToggleGroup label="Group by" class="ml-auto">
                    {group_item("none", "Severity")}
                    {group_item("file", "File")}
                    {group_item("rule", "Rule")}
                </ToggleGroup>
            </div>
            <ActiveFilters p=p shown=shown listed=listed />
            {move || {
                if total == 0 {
                    return view! { <EmptyBox text="No findings in this workspace" /> }.into_any();
                }
                let list = shown.get();
                if list.is_empty() {
                    return view! { <EmptyBox text="No finding matches these filters" /> }.into_any();
                }
                view! { <FindingsTable list=list p=p /> }.into_any()
            }}
        </section>
    }
    .into_any()
}

/// The active filters as chips, each removable, and how many findings they leave.
#[component]
fn ActiveFilters(p: Page, shown: Memo<Vec<Finding>>, listed: u64) -> impl IntoView {
    let f = p.f;
    let chip = |label: String, clear: Callback<()>| {
        view! {
            <span class="inline-flex h-6 items-center gap-1 rounded-full border bg-muted/50 pl-2.5 pr-1 text-xs">
                {label}
                <button type="button" class="grid size-4 place-items-center rounded-full text-muted-foreground hover:bg-accent hover:text-foreground" aria-label="Remove this filter" on:click=move |_| clear.run(())>
                    <Icon name="close" class="size-3" />
                </button>
            </span>
        }
    };
    move || {
        let mut chips = Vec::new();
        let q = f.query.get();
        if !q.is_empty() {
            chips.push(chip(format!("“{q}”"), Callback::new(move |_| f.query.set(String::new()))));
        }
        let sev = f.sev.get();
        if sev != [true; 3] {
            let on: Vec<&str> = SEVS.iter().enumerate().filter(|(i, _)| sev[*i]).map(|(_, s)| s.2).collect();
            let label = if on.is_empty() { "no severity".to_string() } else { on.join(" + ") };
            chips.push(chip(label, Callback::new(move |_| f.sev.set([true; 3]))));
        }
        let rule = f.rule.get();
        if !rule.is_empty() {
            chips.push(chip(format!("rule {rule}"), Callback::new(move |_| f.rule.set(String::new()))));
        }
        if f.fix_only.get() {
            chips.push(chip("has fix".into(), Callback::new(move |_| f.fix_only.set(false))));
        }
        let n = shown.with(|s| s.len()) as u64;
        (!chips.is_empty()).then(|| view! {
            <div class="mb-3 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                <span class="num">{format!("{} of {}", num(n), count(listed, "finding", "findings"))}</span>
                {chips}
                <Button variant=ButtonVariant::Link size=ButtonSize::Sm class="h-auto p-0" on:click=move |_| f.clear()>"Clear all"</Button>
            </div>
        })
    }
}

/// Dense rows: severity, rule, message, location, fix. Group headers follow the grouping.
#[component]
fn FindingsTable(list: Vec<Finding>, p: Page) -> impl IntoView {
    let f = p.f;
    let group = f.group.get_untracked();
    let key = move |x: &Finding| match group {
        "file" => Some(x.file.clone()),
        "rule" => Some(x.rule.clone()),
        _ => None,
    };
    let mut groups: BTreeMap<String, u64> = BTreeMap::new();
    for x in &list {
        if let Some(k) = key(x) {
            *groups.entry(k).or_default() += 1;
        }
    }
    let mut last: Option<String> = None;
    let rows = list
        .into_iter()
        .enumerate()
        .map(|(i, x)| {
            let head = key(&x).filter(|k| last.as_ref() != Some(k)).map(|k| {
                last = Some(k.clone());
                let n = groups.get(&k).copied().unwrap_or(0);
                view! {
                    <TableRow class="bg-muted/40 hover:bg-muted/40">
                        <TableCell attr:colspan="5" class="px-4 py-1.5">
                            <span class="flex items-center gap-2 font-mono text-xs">
                                <Icon name={if group == "file" { "file" } else { "book" }} class="size-3.5 text-muted-foreground" />
                                <span class="font-medium">{k}</span>
                                <span class="text-muted-foreground">{count(n, "finding", "findings")}</span>
                            </span>
                        </TableCell>
                    </TableRow>
                }
            });
            let sev = x.severity.clone();
            let has_fix = x.fix.is_some();
            let rule = x.rule.clone();
            let loc = if group == "file" { format!("line {}", x.line) } else { format!("{}:{}", x.file, x.line) };
            let x2 = x.clone();
            let is_open = move || p.drawer.get() && p.selected.with(|s| s.as_ref() == Some(&x2));
            let x3 = x.clone();
            view! {
                {head}
                <TableRow
                    attr:id=format!("finding-{i}")
                    attr:data-selected=move || if p.cursor.get() == i { "true" } else { "false" }
                    attr:aria-selected=move || if is_open() { "true" } else { "false" }
                    class="group/row cursor-pointer transition-colors duration-100 data-[selected=true]:bg-accent/60 aria-selected:bg-brand-soft"
                    on:click=move |_| { p.cursor.set(i); p.open(x3.clone()); }
                >
                    <TableCell class="w-28 py-2 pl-4">
                        <span class=format!("flex items-center gap-1.5 text-xs font-medium {}", sev_class(&sev))>
                            <Icon name=SEVS[sev_rank(&sev) as usize].3 class="size-3.5" />
                            {SEVS[sev_rank(&sev) as usize].1}
                        </span>
                    </TableCell>
                    <TableCell class="w-20 py-2">
                        <button type="button" title=format!("Show only {rule}")
                            class="rounded border px-1.5 font-mono text-[11px] text-muted-foreground transition-colors hover:border-brand hover:text-foreground"
                            on:click=move |e| { e.stop_propagation(); f.only_rule(rule.clone()); }>{x.rule.clone()}</button>
                    </TableCell>
                    <TableCell class="py-2 whitespace-normal">
                        <span class="line-clamp-2 text-sm leading-snug">{x.message.clone()}</span>
                    </TableCell>
                    <TableCell class="hidden py-2 md:table-cell">
                        <span class="block truncate font-mono text-xs text-muted-foreground" title=loc.clone()>{loc.clone()}</span>
                    </TableCell>
                    <TableCell class="w-10 py-2 pr-4 text-right">
                        {has_fix.then(|| view! {
                            <Tooltip>
                                <Icon name="zap" class="size-4 text-brand" />
                                <TooltipContent position=TooltipPosition::Top class="right-0 left-auto translate-x-0">"Has a safe fix"</TooltipContent>
                            </Tooltip>
                        })}
                    </TableCell>
                </TableRow>
            }
        })
        .collect_view();
    view! {
        <Card class="gap-0 overflow-hidden py-0">
            <Table class="table-fixed">
                <TableHeader>
                    <TableRow class="hover:bg-transparent">
                        <TableHead class="w-28 pl-4">"Severity"</TableHead>
                        <TableHead class="w-20">"Rule"</TableHead>
                        <TableHead>"Message"</TableHead>
                        <TableHead class=if group == "file" { "hidden w-24 md:table-cell" } else { "hidden w-[36%] md:table-cell" }>"Location"</TableHead>
                        <TableHead class="w-12 pr-4 text-right"><span class="sr-only">"Fix"</span></TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody>{rows}</TableBody>
            </Table>
        </Card>
    }
}

/// One finding in the sheet: what, where, why, the fix, and the commands around it.
#[component]
fn Detail(x: Finding, p: Page) -> impl IntoView {
    let f = p.f;
    let loc = format!("{}:{}", x.file, x.line);
    let explain = format!("rosfix explain {}", x.rule);
    let vscode = p
        .root
        .get_value()
        .map(|root| format!("vscode://file/{root}/{}:{}", x.file.replace('\\', "/"), x.line));
    let (loc2, explain2, rule) = (loc.clone(), explain.clone(), x.rule.clone());
    let (rule2, rule3) = (rule.clone(), rule.clone());
    let has_fix = x.fix.is_some();
    let (sev, message, help, fix) = (x.severity, x.message, x.help, x.fix);
    view! {
        <SheetHeader>
            <div class="flex flex-wrap items-center gap-2">
                <Badge variant=sev_badge(&sev) size=BadgeSize::Default>{SEVS[sev_rank(&sev) as usize].1}</Badge>
                <Badge variant=BadgeVariant::Outline class="font-mono font-normal">{rule3}</Badge>
                {has_fix.then(|| view! { <Badge variant=BadgeVariant::Info><Icon name="zap" class="mr-1 size-3" />"Safe fix"</Badge> })}
            </div>
            <SheetTitle>{message}</SheetTitle>
            <SheetDescription class="font-mono text-xs break-all">{loc}</SheetDescription>
        </SheetHeader>
        <SheetBody>
            {help.map(|h| view! { <Callout title="Why it matters" variant=CalloutVariant::Default>{h}</Callout> })}
            {fix.map(|h| view! {
                <Callout title="The fix" variant=CalloutVariant::Success>
                    <p>{h}</p>
                    <p class="mt-2 text-muted-foreground">"rosfix verifies every fix against the whole workspace before writing it. "<code>"rosfix fix"</code>" shows the change, "<code>"rosfix fix --write"</code>" applies it."</p>
                </Callout>
            })}
            <Callout title="Learn more">
                <code>{explain}</code>" explains the rule, with what it checks and why."
            </Callout>
            <Button variant=ButtonVariant::Outline size=ButtonSize::Sm on:click=move |_| { p.drawer.set(false); f.clear(); f.only_rule(rule2.clone()); }>
                <Icon name="list" />{format!("All {} findings", rule)}
            </Button>
        </SheetBody>
        <SheetFooter>
            <ButtonGroup label="Copy">
                <Button variant=ButtonVariant::Outline size=ButtonSize::Sm attr:title="Copy file:line (c)" on:click=move |_| p.copy(&loc2, "the location")>
                    <Icon name="copy" />"Location"
                </Button>
                <Button variant=ButtonVariant::Outline size=ButtonSize::Sm on:click=move |_| p.copy(&explain2, "the explain command")>
                    <Icon name="terminal" />"Explain"
                </Button>
                {has_fix.then(|| view! {
                    <Button variant=ButtonVariant::Outline size=ButtonSize::Sm on:click=move |_| p.copy("rosfix fix --write", "rosfix fix --write")>
                        <Icon name="zap" />"Fix command"
                    </Button>
                })}
            </ButtonGroup>
            {vscode.map(|href| view! {
                <a href=href class="ml-auto inline-flex h-8 items-center gap-1.5 rounded-md bg-primary px-3 text-sm font-medium text-primary-foreground shadow-xs hover:bg-primary/90 [&_svg]:size-4">
                    <Icon name="external" />"Open in VS Code"
                </a>
            })}
        </SheetFooter>
    }
}

// ---- Fixes

fn fixes_view(d: Dashboard, p: Page) -> AnyView {
    let mut by_rule: BTreeMap<String, Vec<Finding>> = BTreeMap::new();
    for x in d.scan.findings.iter().filter(|x| x.fix.is_some()) {
        by_rule.entry(x.rule.clone()).or_default().push(x.clone());
    }
    let n: usize = by_rule.values().map(Vec::len).sum();
    let mut groups: Vec<(String, Vec<Finding>)> = by_rule.into_iter().collect();
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    if n == 0 {
        return view! {
            <section>
                <SectionHead title="Fixes" />
                <EmptyBox text="No safe automatic fix for these findings. Each one's sheet says why it matters and how to fix it by hand" />
            </section>
        }
        .into_any();
    }
    let open_first = groups.len() <= 3;
    view! {
        <section class="flex flex-col gap-4">
            <SectionHead title="Fixes" note=format!("{} in {}", count(n as u64, "safe fix", "safe fixes"), count(groups.len() as u64, "rule", "rules")) />
            <Callout variant=CalloutVariant::Info title="Apply them">
                <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
                    <span><code>"rosfix fix"</code>" shows every change; "<code>"rosfix fix --write"</code>" writes them. Each fix is verified against the whole workspace first."</span>
                    <Button variant=ButtonVariant::Outline size=ButtonSize::Sm class="ml-auto" on:click=move |_| p.copy("rosfix fix --write", "rosfix fix --write")>
                        <Icon name="copy" />"Copy rosfix fix --write"
                    </Button>
                </div>
            </Callout>
            <Card class="gap-0 overflow-hidden py-0">
                <Accordion>
                    {groups.into_iter().enumerate().map(|(gi, (rule, xs))| {
                        let k = xs.len() as u64;
                        view! {
                            <AccordionItem>
                                <AccordionTrigger id=format!("fixes-{gi}") open=open_first>
                                    <Icon name="zap" class="size-4 text-brand" />
                                    <span class="font-mono text-sm font-medium">{rule.clone()}</span>
                                    <span class="flex-1 text-sm text-muted-foreground">{count(k, "fix", "fixes")}</span>
                                </AccordionTrigger>
                                <AccordionContent class="flex flex-col gap-1.5">
                                    {xs.into_iter().map(|x| {
                                        let x2 = x.clone();
                                        view! {
                                            <Item variant=ItemVariant::Outline size=ItemSize::Xs class="cursor-pointer hover:bg-accent/50" attr:role="button" attr:tabindex="0"
                                                on:click=move |_| p.open(x2.clone())>
                                                <ItemContent>
                                                    <ItemTitle class="font-mono text-xs text-muted-foreground">{format!("{}:{}", x.file, x.line)}</ItemTitle>
                                                    <ItemDescription class="text-foreground">{x.fix.clone().unwrap_or_default()}</ItemDescription>
                                                </ItemContent>
                                                <ItemActions><Icon name="chev" class="size-4 text-muted-foreground" /></ItemActions>
                                            </Item>
                                        }
                                    }).collect_view()}
                                </AccordionContent>
                            </AccordionItem>
                        }
                    }).collect_view()}
                </Accordion>
            </Card>
        </section>
    }
    .into_any()
}

// ---- Trends, usage, agents

fn trends(d: Dashboard, f: Filter) -> AnyView {
    let runs = &d.history.runs;
    if runs.len() < 2 {
        return view! { <section><SectionHead title="Trends" /><EmptyBox text="Trends need two recorded runs in this workspace" /></section> }.into_any();
    }
    let first = &runs[0];
    let now = &d.scan.rules;
    let mut ids: Vec<&String> = first.rules.keys().chain(now.keys()).collect();
    ids.sort();
    ids.dedup();
    let mut rows: Vec<(String, u64, u64)> = ids
        .iter()
        .map(|r| ((*r).clone(), *first.rules.get(*r).unwrap_or(&0), *now.get(*r).unwrap_or(&0)))
        .filter(|(_, a, b)| a != b || *b > 0)
        .collect();
    rows.sort_by(|p, q| {
        ((q.2 as i64 - q.1 as i64).cmp(&(p.2 as i64 - p.1 as i64)))
            .then(q.2.cmp(&p.2))
            .then(p.0.cmp(&q.0))
    });
    let cleared: Vec<String> = ids
        .iter()
        .filter(|r| first.rules.get(**r).copied().unwrap_or(0) > 0 && now.get(**r).copied().unwrap_or(0) == 0)
        .map(|r| (*r).clone())
        .collect();
    let then = first.total();
    let total = d.scan.total();
    let since = fmt::day(first.ts);
    let since2 = since.clone();
    let since3 = since.clone();
    let bars: Vec<Stack> = runs
        .iter()
        .map(|r| Stack {
            label: fmt::when(r.ts),
            parts: [r.errors, r.warnings, r.notes],
            lines: vec![
                format!("{} errors, {} warnings, {} notes", num(r.errors), num(r.warnings), num(r.notes)),
                format!("rosfix {}", r.command),
            ],
        })
        .collect();
    view! {
        <section class="flex flex-col gap-4">
            <SectionHead title="Trends" note=format!("{} since {since2}", count(runs.len() as u64, "run", "runs")) />
            <div class="grid gap-4 sm:grid-cols-3">
                <Figure label=format!("Findings on {since}") value=num(then) />
                <Figure label="Findings now" value=num(total)><Change now=total before=Some(then) reference=since3 good=Good::Down /></Figure>
                <Figure label="Rules cleared" value=num(cleared.len() as u64)>
                    <span class="font-mono text-xs text-muted-foreground">{if cleared.is_empty() { "none yet".to_string() } else { cleared.iter().take(4).cloned().collect::<Vec<_>>().join(" ") }}</span>
                </Figure>
            </div>
            <Card>
                <CardHeader><CardTitle>"Findings per run, by severity"</CardTitle><CardDescription>"Oldest on the left"</CardDescription></CardHeader>
                <CardContent><StackedBars bars=bars label="Findings per run by severity" /></CardContent>
            </Card>
            <Card class="py-0 overflow-hidden">
                <Table>
                    <TableHeader><TableRow>
                        <TableHead class="px-4">"Rule"</TableHead>
                        <TableHead class="text-right">{format!("On {since}")}</TableHead>
                        <TableHead class="text-right">"Now"</TableHead>
                        <TableHead class="px-4 text-right">"Change"</TableHead>
                    </TableRow></TableHeader>
                    <TableBody>
                        {rows.into_iter().map(|(r, a, b)| {
                            let rule = r.clone();
                            let class = if b > a { "px-4 text-right num text-destructive" } else if b < a { "px-4 text-right num text-success-dark dark:text-success" } else { "px-4 text-right num text-muted-foreground" };
                            view! {
                                <TableRow>
                                    <TableCell class="px-4 py-2"><button type="button" class="rounded border px-1.5 font-mono text-xs hover:border-brand" on:click=move |_| f.only_rule(rule.clone())>{r}</button></TableCell>
                                    <TableCell class="py-2 text-right num">{num(a)}</TableCell>
                                    <TableCell class="py-2 text-right num">{num(b)}</TableCell>
                                    <TableCell class=format!("py-2 {class}")>{if a == b { "0".to_string() } else { format!("{}{}", if b > a { "+" } else { "−" }, num(a.abs_diff(b))) }}</TableCell>
                                </TableRow>
                            }
                        }).collect_view()}
                    </TableBody>
                </Table>
            </Card>
        </section>
    }
    .into_any()
}

fn usage(d: Dashboard) -> AnyView {
    let h = &d.history;
    let mut cmds: Vec<(String, u64)> = h.commands.iter().map(|c| (c.name.clone(), c.count)).collect();
    cmds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let with_fixes: Vec<_> = h.runs.iter().rev().filter(|r| r.fixes > 0).cloned().collect();
    view! {
        <section class="flex flex-col gap-4">
            <SectionHead title="Your use of rosfix" note=format!("{}, recorded on this computer only", cap(&fmt::period(&d.period))) />
            <div class="grid grid-cols-2 gap-4 lg:grid-cols-4">
                <Figure label="Commands run" value=num(h.runs_total) icon="terminal" icon_class="text-brand" />
                <Figure label="Workspaces scanned" value=num(h.workspaces) icon="file" icon_class="text-muted-foreground" />
                <Figure label="Fixes written" value=num(h.fixes_written) icon="zap" icon_class="text-success" />
                <Figure label="First run in this period" value=h.first.map(fmt::day).unwrap_or_else(|| "today".into()) icon="clock" icon_class="text-muted-foreground" />
            </div>
            {match h.duration.clone() {
                Some(t) => view! {
                    <div class="grid gap-4 sm:grid-cols-3">
                        <Figure label="Average analysis time" value=fmt::ms(t.avg_ms)><span class="text-xs text-muted-foreground">{format!("over {}", count(t.runs, "measured run", "measured runs"))}</span></Figure>
                        <Figure label="Fastest" value=fmt::ms(t.min_ms) />
                        <Figure label="Slowest" value=fmt::ms(t.max_ms) />
                    </div>
                }.into_any(),
                None => view! { <EmptyBox text="No analysis times in this period: runs recorded before rosfix measured them have none" /> }.into_any(),
            }}
            <div class="grid gap-4 lg:grid-cols-2">
                <Card>
                    <CardHeader><CardTitle>"Fixes written here"</CardTitle></CardHeader>
                    <CardContent>
                        {if with_fixes.is_empty() {
                            view! { <EmptyBox text="None yet. rosfix fix --write applies verified fixes" /> }.into_any()
                        } else {
                            view! {
                                <Table>
                                    <TableHeader><TableRow><TableHead>"When"</TableHead><TableHead class="text-right">"Fixes"</TableHead></TableRow></TableHeader>
                                    <TableBody>{with_fixes.into_iter().map(|r| view! { <TableRow><TableCell class="py-2">{fmt::when(r.ts)}</TableCell><TableCell class="py-2 text-right num">{num(r.fixes)}</TableCell></TableRow> }).collect_view()}</TableBody>
                                </Table>
                            }.into_any()
                        }}
                    </CardContent>
                </Card>
                <Card>
                    <CardHeader><CardTitle>"Commands"</CardTitle><CardDescription>"How often you ran each one"</CardDescription></CardHeader>
                    <CardContent><Ranked entries=cmds one="run" many="runs" /></CardContent>
                </Card>
            </div>
        </section>
    }
    .into_any()
}

fn agents(list: Vec<Agent>, f: Filter) -> AnyView {
    let mut busy: Vec<&Agent> = list.iter().filter(|a| !a.findings.is_empty()).collect();
    busy.sort_by(|a, b| a.id.cmp(&b.id));
    let ran: Vec<&Agent> = list.iter().filter(|a| a.findings.is_empty() && a.state == "ran").collect();
    let idle: Vec<&Agent> = list.iter().filter(|a| a.findings.is_empty() && a.state != "ran").collect();
    let card = move |a: Agent| {
        let state = a.state.clone();
        let total: u64 = a.findings.values().sum();
        let ran = state == "ran";
        let dot = if total > 0 {
            StatusVariant::Warning
        } else if ran {
            StatusVariant::Good
        } else {
            StatusVariant::Default
        };
        let badge = if ran { BadgeVariant::Success } else { BadgeVariant::Muted };
        view! {
            <Item variant=ItemVariant::Outline size=ItemSize::Sm class="items-start bg-card">
                <ItemContent>
                    <div class="flex items-center justify-between gap-2">
                        <ItemTitle class="font-mono">
                            <StatusDot variant=dot />
                            {a.id.clone()}
                        </ItemTitle>
                        <Badge variant=badge size=BadgeSize::Sm>{state}</Badge>
                    </div>
                    <ItemDescription>{a.title.clone()}</ItemDescription>
                    {(!a.findings.is_empty()).then(|| view! {
                        <div class="flex flex-wrap gap-1.5 pt-1">
                            {a.findings.iter().map(|(r, n)| {
                                let rule = r.clone();
                                view! { <button type="button" class="rounded border px-1.5 font-mono text-[11px] hover:border-brand" title=format!("Show only {r}") on:click=move |_| f.only_rule(rule.clone())>{format!("{r} × {n}")}</button> }
                            }).collect_view()}
                        </div>
                    })}
                    {(!a.checked.is_empty()).then(|| view! { <p class="pt-1 text-xs text-muted-foreground">{a.checked.join(", ")}</p> })}
                </ItemContent>
            </Item>
        }
    };
    let idle_n = idle.len() as u64;
    view! {
        <section>
            <SectionHead title="Agents" note="Analysis modules, each checks one area of the configuration" />
            <div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
                {busy.into_iter().chain(ran).cloned().map(card).collect_view()}
            </div>
            {(idle_n > 0).then(|| view! {
                <details class="mt-4">
                    <summary class="cursor-pointer text-sm text-muted-foreground">{format!("{} had nothing to check here", count(idle_n, "agent", "agents"))}</summary>
                    <div class="mt-3 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">{idle.into_iter().cloned().map(card).collect_view()}</div>
                </details>
            })}
        </section>
    }
    .into_any()
}

pub fn no_data() -> impl IntoView {
    view! {
        <crate::shell::Message title="rosfix dashboard">
            <Empty class="items-start border-0 p-0 text-left">
                <EmptyHeader class="items-start">
                    <EmptyTitle>"There is no data on this page yet"</EmptyTitle>
                    <EmptyDescription>"Run rosfix dashboard in a ROS 2 workspace to open your results here, or rosfix dashboard --web to open them on this website. Your data stays in your browser."</EmptyDescription>
                </EmptyHeader>
            </Empty>
        </crate::shell::Message>
    }
}
