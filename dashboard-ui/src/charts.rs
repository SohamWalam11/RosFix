//! Charts drawn as SVG in Rust: no chart library, nothing loaded. One y axis per chart,
//! recessive grid, thin marks, a hover layer with a tooltip on every chart.

use crate::fmt;
use leptos::prelude::*;

const W: f64 = 800.0;

/// Up to five "nice" ticks from 0 to at least `max`.
fn ticks(max: u64) -> (u64, u64) {
    let max = max.max(4);
    let raw = (max as f64 / 4.0).ceil() as u64;
    let mag = 10u64.pow(raw.to_string().len() as u32 - 1);
    let step = [1, 2, 5, 10]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(raw);
    (step, step * max.div_ceil(step))
}

/// A tooltip positioned over a chart, in percent of its box.
#[component]
fn Tip(x: f64, y: f64, title: String, lines: Vec<String>) -> impl IntoView {
    let flip = x > 70.0;
    let style = format!(
        "left:{x:.2}%;top:{y:.2}%;transform:translate({},calc(-100% - 10px))",
        if flip { "calc(-100% - 10px)" } else { "10px" }
    );
    view! {
        <div class="pointer-events-none absolute z-20 min-w-40 rounded-md border bg-popover px-3 py-2 text-xs text-popover-foreground shadow-md" style=style role="tooltip">
            <div class="mb-1 font-medium">{title}</div>
            {lines.into_iter().map(|l| view! { <div class="text-muted-foreground">{l}</div> }).collect_view()}
        </div>
    }
}

/// One point per run: its findings, the total as a line over a soft area.
pub struct Point {
    pub ts: u64,
    pub value: u64,
    pub title: String,
    pub lines: Vec<String>,
}

#[component]
pub fn Trace(points: Vec<Point>, #[prop(into)] label: String) -> impl IntoView {
    let h = 260.0;
    let (l, r, t, b) = (44.0, 36.0, 14.0, 30.0);
    let n = points.len();
    let (step, top) = ticks(points.iter().map(|p| p.value).max().unwrap_or(0));
    let x = move |i: usize| {
        if n <= 1 {
            l
        } else {
            l + i as f64 * (W - l - r) / (n - 1) as f64
        }
    };
    let y = move |v: u64| t + (h - t - b) * (1.0 - v as f64 / top as f64);
    let short = n > 1 && points[n - 1].ts - points[0].ts < 36 * 3600;
    let tick_label = move |ts: u64| if short { fmt::time(ts) } else { fmt::day(ts) };
    let line: String = points
        .iter()
        .enumerate()
        .map(|(i, p)| format!("{:.1},{:.1}", x(i), y(p.value)))
        .collect::<Vec<_>>()
        .join(" ");
    let area = if n > 1 {
        format!("{:.1},{:.1} {line} {:.1},{:.1}", x(0), y(0), x(n - 1), y(0))
    } else {
        String::new()
    };
    let hover = RwSignal::new(None::<usize>);
    let nt = (n.min(((W - l - r) / 110.0) as usize)).max(2).min(n.max(1));
    // Runs minutes apart share a label: show each label once, at its first run.
    let mut xticks: Vec<usize> = (0..nt)
        .map(|k| {
            if nt <= 1 {
                0
            } else {
                (k * (n - 1) + (nt - 1) / 2) / (nt - 1)
            }
        })
        .collect();
    xticks.dedup_by_key(|i| tick_label(points[*i].ts));
    let last = points.last().map(|p| p.value).unwrap_or(0);
    let aria = format!(
        "{label}, oldest first: {}",
        points
            .iter()
            .map(|p| p.value.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let pts = StoredValue::new(points);
    view! {
        <div class="relative" on:mouseleave=move |_| hover.set(None)>
            <svg viewBox=format!("0 0 {W} {h}") class="block h-auto w-full overflow-visible" role="img" aria-label=aria>
                {(0..=top / step).map(|k| {
                    let v = k * step;
                    view! {
                        <line x1=l x2=W - r y1=y(v) y2=y(v) class={if v == 0 { "stroke-border" } else { "stroke-chart-grid" }} stroke-width="1" />
                        <text x=l - 8.0 y=y(v) + 4.0 text-anchor="end" class="fill-muted-foreground font-mono text-[11px]">{fmt::num(v)}</text>
                    }
                }).collect_view()}
                {xticks.iter().enumerate().map(|(k, &i)| {
                    let anchor = if k == 0 { "start" } else if k == xticks.len() - 1 { "end" } else { "middle" };
                    let ts = pts.with_value(|p| p[i].ts);
                    view! { <text x=x(i) y=h - 8.0 text-anchor=anchor class="fill-muted-foreground font-mono text-[11px]">{tick_label(ts)}</text> }
                }).collect_view()}
                {(n > 1).then(|| view! { <polygon points=area.clone() class="fill-brand-soft" /> })}
                <polyline points=line fill="none" class="stroke-brand" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" />
                <circle cx=x(n.saturating_sub(1)) cy=y(last) r="4" class="fill-brand stroke-card" stroke-width="2" />
                <text x=x(n.saturating_sub(1)) + 8.0 y=y(last) + 4.0 class="fill-foreground font-mono text-[12px] font-semibold">{fmt::num(last)}</text>
                {move || hover.get().map(|i| {
                    let v = pts.with_value(|p| p[i].value);
                    view! {
                        <line x1=x(i) x2=x(i) y1=t y2=h - b class="stroke-muted-foreground/50" stroke-width="1" stroke-dasharray="3 3" />
                        <circle cx=x(i) cy=y(v) r="4.5" class="fill-brand stroke-card" stroke-width="2" />
                    }
                })}
                // hit targets wider than the marks
                {(0..n).map(|i| {
                    let half = if n <= 1 { W } else { (W - l - r) / (n - 1) as f64 / 2.0 };
                    view! { <rect x=x(i) - half y=t width=half * 2.0 height=h - t - b fill="transparent" on:mouseenter=move |_| hover.set(Some(i)) /> }
                }).collect_view()}
            </svg>
            {move || hover.get().map(|i| pts.with_value(|p| {
                let q = &p[i];
                view! { <Tip x=100.0 * x(i) / W y=100.0 * y(q.value) / h title=q.title.clone() lines=q.lines.clone() /> }
            }))}
        </div>
    }
}

/// Findings of each run stacked by severity: errors, warnings, notes.
pub struct Stack {
    pub label: String,
    pub parts: [u64; 3],
    pub lines: Vec<String>,
}

#[component]
pub fn StackedBars(bars: Vec<Stack>, #[prop(into)] label: String) -> impl IntoView {
    let h = 200.0;
    let (l, r, t, b) = (44.0, 8.0, 10.0, 4.0);
    let n = bars.len().max(1);
    let (step, top) = ticks(
        bars.iter()
            .map(|s| s.parts.iter().sum::<u64>())
            .max()
            .unwrap_or(0),
    );
    let bw = (W - l - r) / n as f64;
    let y = move |v: u64| t + (h - t - b) * (1.0 - v as f64 / top as f64);
    let hover = RwSignal::new(None::<usize>);
    let classes = [
        "fill-destructive",
        "fill-warning",
        "fill-muted-foreground/45",
    ];
    let first = bars.first().map(|s| s.label.clone()).unwrap_or_default();
    let last = bars.last().map(|s| s.label.clone()).unwrap_or_default();
    let bars = StoredValue::new(bars);
    view! {
        <div class="relative" on:mouseleave=move |_| hover.set(None)>
            <svg viewBox=format!("0 0 {W} {h}") class="block h-auto w-full overflow-visible" role="img" aria-label=label>
                {(0..=top / step).map(|k| {
                    let v = k * step;
                    view! {
                        <line x1=l x2=W - r y1=y(v) y2=y(v) class={if v == 0 { "stroke-border" } else { "stroke-chart-grid" }} stroke-width="1" />
                        <text x=l - 8.0 y=y(v) + 4.0 text-anchor="end" class="fill-muted-foreground font-mono text-[11px]">{fmt::num(v)}</text>
                    }
                }).collect_view()}
                {bars.with_value(|bs| bs.iter().enumerate().map(|(i, s)| {
                    let mut base = 0;
                    let w = (bw - 2.0).clamp(1.0, 36.0);
                    let x0 = l + i as f64 * bw + (bw - w) / 2.0;
                    let segs = s.parts.iter().enumerate().filter(|(_, v)| **v > 0).map(|(k, v)| {
                        let (y1, y0) = (y(base + v), y(base));
                        base += v;
                        // a 1px surface gap between stacked segments
                        view! { <rect x=x0 y=y1 width=w height=(y0 - y1 - 1.0).max(1.0) rx="2" class=classes[k] /> }
                    }).collect_view();
                    view! {
                        <g class=move || if hover.get().is_some_and(|h| h != i) { "opacity-50" } else { "" }>{segs}</g>
                        <rect x=l + i as f64 * bw y=t width=bw height=h - t - b fill="transparent" on:mouseenter=move |_| hover.set(Some(i)) />
                    }
                }).collect_view())}
            </svg>
            <Ends first=first last=last l=l r=r />
            {move || hover.get().map(|i| bars.with_value(|bs| {
                let s = &bs[i];
                let total: u64 = s.parts.iter().sum();
                view! { <Tip x=100.0 * (l + (i as f64 + 0.5) * bw) / W y=100.0 * y(total) / h title=s.label.clone() lines=s.lines.clone() /> }
            }))}
            <div class="mt-3 flex flex-wrap gap-4 text-xs text-muted-foreground">
                <span class="flex items-center gap-1.5"><i class="size-2.5 rounded-sm bg-destructive"></i>"Errors"</span>
                <span class="flex items-center gap-1.5"><i class="size-2.5 rounded-sm bg-warning"></i>"Warnings"</span>
                <span class="flex items-center gap-1.5"><i class="size-2.5 rounded-sm bg-muted-foreground/45"></i>"Notes"</span>
            </div>
        </div>
    }
}

/// The first and last label under a chart. In HTML, not SVG: the chart scales with its card
/// and the dates should not.
#[component]
fn Ends(first: String, last: String, l: f64, r: f64) -> impl IntoView {
    let same = first == last;
    view! {
        <div class="mt-1 flex justify-between font-mono text-[11px] text-muted-foreground" style=format!("padding-left:{:.2}%;padding-right:{:.2}%", 100.0 * l / W, 100.0 * r / W)>
            <span>{first}</span>
            {(!same).then(|| view! { <span>{last}</span> })}
        </div>
    }
}

/// A ranked list with thin bars; the leader carries the accent. Rows can be picked.
#[component]
pub fn Ranked(
    entries: Vec<(String, u64)>,
    #[prop(optional)] active: Option<Signal<String>>,
    #[prop(optional)] on_pick: Option<Callback<String>>,
    #[prop(default = 8)] limit: usize,
    #[prop(into, default = "finding".into())] one: String,
    #[prop(into, default = "findings".into())] many: String,
) -> impl IntoView {
    if entries.is_empty() {
        return view! { <p class="py-8 text-center text-sm text-muted-foreground">"Nothing yet"</p> }.into_any();
    }
    let more = entries.len().saturating_sub(limit);
    let max = entries[0].1.max(1);
    let rows = entries.into_iter().take(limit).enumerate().map(|(i, (k, n))| {
        let pct = 100.0 * n as f64 / max as f64;
        let key = k.clone();
        let is_on = move || active.is_some_and(|a| a.get() == key);
        let label = format!("{k}, {}", fmt::count(n, &one, &many));
        let inner = view! {
            <span class="truncate font-mono text-xs">{k.clone()}</span>
            <span class="h-1.5 rounded-full bg-muted">
                <span class={if i == 0 { "block h-full rounded-full bg-brand" } else { "block h-full rounded-full bg-muted-foreground/40" }} style=format!("width:{pct:.1}%")></span>
            </span>
            <span class="num text-right text-xs text-muted-foreground">{fmt::num(n)}</span>
        };
        let grid = "grid w-full grid-cols-[minmax(0,9rem)_1fr_3.5rem] items-center gap-3 rounded-md px-2 py-1.5";
        match on_pick {
            Some(cb) => {
                let is_on2 = is_on.clone();
                view! {
                    <button type="button" aria-label=label aria-pressed=move || if is_on2() { "true" } else { "false" }
                        class=move || format!("{grid} text-left transition-colors hover:bg-accent {}", if is_on() { "bg-brand-soft" } else { "" })
                        on:click=move |_| cb.run(k.clone())>{inner}</button>
                }.into_any()
            }
            None => view! { <div class=grid aria-label=label>{inner}</div> }.into_any(),
        }
    }).collect_view();
    view! {
        <div class="flex flex-col gap-0.5">
            {rows}
            {(more > 0).then(|| view! { <p class="px-2 pt-1 text-xs text-muted-foreground">{format!("{more} more")}</p> })}
        </div>
    }.into_any()
}
