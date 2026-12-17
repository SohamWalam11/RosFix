//! Display parts the views share: a sparkline, a code excerpt with the finding marked, a fix
//! as a line diff, and the agent × package grid. All plain SVG and HTML, drawn from the data.

use crate::data::{Code, Hunk};
use crate::fmt::num;
use leptos::prelude::*;

/// A small line of values, newest on the right, with a dot on the last one. Nothing when
/// there are fewer than two values.
#[component]
pub fn Spark(values: Vec<u64>, #[prop(into, optional)] class: String) -> impl IntoView {
    if values.len() < 2 {
        return ().into_any();
    }
    let (w, h, pad) = (120.0_f64, 28.0_f64, 3.0_f64);
    let max = values.iter().copied().max().unwrap_or(0).max(1) as f64;
    let step = (w - 2.0 * pad) / (values.len() - 1) as f64;
    let pts: Vec<(f64, f64)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            (
                pad + i as f64 * step,
                h - pad - (*v as f64 / max) * (h - 2.0 * pad),
            )
        })
        .collect();
    let line = pts
        .iter()
        .map(|(x, y)| format!("{x:.1},{y:.1}"))
        .collect::<Vec<_>>()
        .join(" ");
    let (lx, ly) = *pts.last().unwrap_or(&(0.0, 0.0));
    view! {
        <svg viewBox=format!("0 0 {w} {h}") class=format!("h-7 w-full overflow-visible {class}") preserveAspectRatio="none" aria-hidden="true">
            <polyline points=line fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
            <circle cx=format!("{lx:.1}") cy=format!("{ly:.1}") r="2.5" fill="currentColor" />
        </svg>
    }
    .into_any()
}

/// The code around a finding, with line numbers; the finding's lines are tinted and, on one
/// line, its exact span is underlined.
#[component]
pub fn CodeBlock(code: Code) -> impl IntoView {
    let m = code.mark.clone();
    let rows = code
        .lines
        .into_iter()
        .enumerate()
        .map(|(i, text)| {
            let n = code.first + i as u64;
            let marked = n >= m.line && n <= m.end_line.max(m.line);
            let body = if marked && m.line == m.end_line && m.end_col > m.col {
                let chars: Vec<char> = text.chars().collect();
                let a = (m.col as usize).saturating_sub(1).min(chars.len());
                let b = (m.end_col as usize).saturating_sub(1).clamp(a, chars.len());
                let part = |r: std::ops::Range<usize>| chars[r].iter().collect::<String>();
                view! {
                    {part(0..a)}
                    <span class="underline decoration-warning decoration-wavy decoration-1 underline-offset-4">{part(a..b)}</span>
                    {part(b..chars.len())}
                }
                .into_any()
            } else {
                text.into_any()
            };
            view! {
                <tr class=if marked { "bg-warning/10" } else { "" }>
                    <td class=if marked { "w-10 border-l-2 border-warning pr-3 pl-2 text-right align-top text-warning-dark select-none dark:text-warning" } else { "w-10 border-l-2 border-transparent pr-3 pl-2 text-right align-top text-muted-foreground/70 select-none" }>{n}</td>
                    <td class="pr-4 whitespace-pre">{body}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <div class="overflow-x-auto rounded-lg border bg-muted/40 py-2 font-mono text-xs leading-5">
            <table class="min-w-full border-collapse"><tbody>{rows}</tbody></table>
        </div>
    }
}

/// A fix as removed and added lines, one block per edit.
#[component]
pub fn DiffView(hunks: Vec<Hunk>, #[prop(optional)] show_file: bool) -> impl IntoView {
    let blocks = hunks
        .into_iter()
        .map(|h| {
            let removed = h.removed.into_iter().map(|l| view! {
                <div class="flex bg-destructive/10"><span class="w-6 shrink-0 text-center text-destructive select-none">"−"</span><span class="pr-4 whitespace-pre">{l}</span></div>
            });
            let added = h.added.into_iter().map(|l| view! {
                <div class="flex bg-success/15"><span class="w-6 shrink-0 text-center text-success-dark select-none dark:text-success">"+"</span><span class="pr-4 whitespace-pre">{l}</span></div>
            });
            view! {
                <div class="overflow-x-auto rounded-lg border font-mono text-xs leading-5">
                    {show_file.then(|| view! { <div class="border-b bg-muted/50 px-3 py-1 text-muted-foreground">{format!("{}:{}", h.file, h.line)}</div> })}
                    <div class="py-1">{removed.collect_view()}{added.collect_view()}</div>
                </div>
            }
        })
        .collect_view();
    view! { <div class="flex flex-col gap-2">{blocks}</div> }
}

/// Open findings per agent (rows) and package (columns). A cell's tint grows with its count;
/// the number is always written, so the grid reads without colour. Picking a cell filters.
#[component]
pub fn Heatmap(
    rows: Vec<String>,
    cols: Vec<String>,
    /// counts[row][col]
    counts: Vec<Vec<u64>>,
    on_pick: Callback<(String, String)>,
) -> impl IntoView {
    let max = counts.iter().flatten().copied().max().unwrap_or(0).max(1);
    let head = cols
        .iter()
        .map(|c| view! { <th scope="col" class="px-1 pb-2 text-center font-mono text-[11px] font-normal text-muted-foreground"><span class="block max-w-[11ch] truncate" title=c.clone()>{c.clone()}</span></th> })
        .collect_view();
    let body = rows
        .into_iter()
        .zip(counts)
        .map(|(r, cells)| {
            let cells = cells
                .into_iter()
                .zip(cols.clone())
                .map(|(n, c)| {
                    if n == 0 {
                        return view! { <td class="p-0.5"><div class="h-8 rounded-md bg-muted/40"></div></td> }.into_any();
                    }
                    // 15% to 85% of the warning tint, by share of the largest cell.
                    let pct = 15 + (70 * n / max);
                    let (r2, c2) = (r.clone(), c.clone());
                    view! {
                        <td class="p-0.5">
                            <button type="button" title=format!("{n} in {c} from {r}: show them")
                                class="num grid h-8 w-full place-items-center rounded-md text-xs font-medium text-foreground outline-none transition-transform hover:scale-[1.04] focus-visible:ring-[3px] focus-visible:ring-ring/50"
                                style=format!("background: color-mix(in oklab, var(--color-warning) {pct}%, transparent)")
                                on:click=move |_| on_pick.run((r2.clone(), c2.clone()))>{num(n)}</button>
                        </td>
                    }
                    .into_any()
                })
                .collect_view();
            view! {
                <tr>
                    <th scope="row" class="pr-3 text-right font-mono text-xs font-normal whitespace-nowrap text-muted-foreground">{r}</th>
                    {cells}
                </tr>
            }
        })
        .collect_view();
    view! {
        <div class="overflow-x-auto">
            <table class="w-full border-separate border-spacing-0 text-sm">
                <thead><tr><th></th>{head}</tr></thead>
                <tbody>{body}</tbody>
            </table>
        </div>
    }
}
