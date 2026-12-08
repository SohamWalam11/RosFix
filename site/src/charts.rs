//! Horizontal bar charts in HTML/CSS: one value axis, direct value labels on every bar,
//! a legend when there is more than one series, hover titles, and a table view.

use leptos::prelude::*;

#[derive(Clone)]
pub struct Row {
    pub label: String,
    pub values: Vec<f64>,
}

/// `series`: names in fixed order; slot n gets the CSS color `--series-{n+1}`.
#[component]
pub fn BarChart(
    #[prop(into)] title: String,
    #[prop(into)] caption: String,
    series: Vec<&'static str>,
    rows: Vec<Row>,
    /// Formats a value for labels and the table.
    fmt: fn(f64) -> String,
    /// Upper end of the value axis (defaults to the largest value).
    #[prop(optional)]
    max: Option<f64>,
) -> impl IntoView {
    let top = max
        .unwrap_or_else(|| {
            rows.iter()
                .flat_map(|r| r.values.iter().copied())
                .fold(0.0, f64::max)
        })
        .max(f64::MIN_POSITIVE);
    let multi = series.len() > 1;
    let legend = multi.then(|| {
        view! {
            <ul class="legend">
                {series.iter().enumerate().map(|(i, s)| view! {
                    <li><span class=format!("swatch s{}", i + 1) aria-hidden="true"></span>{*s}</li>
                }).collect_view()}
            </ul>
        }
    });
    let bars = rows
        .iter()
        .map(|r| {
            let group = r
                .values
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let pct = (v / top * 100.0).clamp(0.0, 100.0);
                    let tip = if multi {
                        format!("{} · {}: {}", r.label, series[i], fmt(*v))
                    } else {
                        format!("{}: {}", r.label, fmt(*v))
                    };
                    view! {
                        <div class="bar-line" title=tip>
                            <div class=format!("bar s{}", i + 1) style=format!("width: {pct:.2}%")></div>
                            <span class="bar-value">{fmt(*v)}</span>
                        </div>
                    }
                })
                .collect_view();
            view! {
                <div class="bar-row">
                    <div class="bar-label">{r.label.clone()}</div>
                    <div class="bar-group">{group}</div>
                </div>
            }
        })
        .collect_view();
    let table_rows = rows
        .iter()
        .map(|r| {
            view! {
                <tr>
                    <th scope="row">{r.label.clone()}</th>
                    {r.values.iter().map(|v| view! { <td class="num">{fmt(*v)}</td> }).collect_view()}
                </tr>
            }
        })
        .collect_view();
    let head = series
        .iter()
        .map(|s| view! { <th class="num">{*s}</th> })
        .collect_view();
    view! {
        <figure class="chart">
            <figcaption>
                <span class="chart-title">{title}</span>
                <span class="muted small">{caption}</span>
            </figcaption>
            {legend}
            <div class="bars" role="img" aria-label="Bar chart; the same data is in the table below">{bars}</div>
            <details class="chart-table">
                <summary>"Show as table"</summary>
                <div class="table-wrap">
                    <table>
                        <thead><tr><th></th>{head}</tr></thead>
                        <tbody>{table_rows}</tbody>
                    </table>
                </div>
            </details>
        </figure>
    }
}

/// A headline number with its label and context.
#[component]
pub fn StatTile(
    #[prop(into)] value: String,
    #[prop(into)] label: String,
    #[prop(into)] note: String,
) -> impl IntoView {
    view! {
        <div class="stat">
            <div class="stat-value">{value}</div>
            <div class="stat-label">{label}</div>
            <div class="stat-note muted small">{note}</div>
        </div>
    }
}
