use crate::charts::{BarChart, Row, StatTile};
use crate::data::{loaded, use_data, Releases, Stats};
use leptos::prelude::*;

#[component]
pub fn Dashboard() -> impl IntoView {
    let d = use_data();
    view! {
        <section class="wrap page">
            <h1>"Results"</h1>
            <p class="lede">
                "Measured numbers only, copied from the project README, where the method of each "
                "measurement is described. Synthetic benchmarks are labelled as such."
            </p>
            {loaded(d.stats, |s| view! { <Headline stats=s/> })}
            <h2>"Growth by version"</h2>
            {loaded(d.releases, |r| view! { <Growth releases=r/> })}
            {loaded(d.stats, |s| view! { <Details stats=s/> })}
        </section>
    }
}

fn int(v: f64) -> String {
    format!("{v:.0}")
}
fn secs(v: f64) -> String {
    format!("{v:.2} s")
}
fn mb(v: f64) -> String {
    format!("{v:.0} MB")
}
fn pct(v: f64) -> String {
    format!("{v:.1}%")
}

#[component]
fn Headline(stats: Stats) -> impl IntoView {
    let injected: u32 = stats.mutation.rows.iter().map(|r| r.injected).sum();
    let detected: u32 = stats.mutation.rows.iter().map(|r| r.detected).sum();
    let nav2 = stats
        .performance
        .repos
        .iter()
        .find(|r| r.name.contains("navigation2"))
        .cloned();
    let field_last = stats.field.runs.last().cloned();
    view! {
        <div class="stats">
            <StatTile
                value=format!("{detected}/{injected}")
                label="injected faults detected"
                note=format!("Mutation benchmark on {} repositories", stats.mutation.repos)
            />
            {nav2.map(|n| view! {
                <StatTile
                    value=secs(n.seconds)
                    label="to analyse Nav2"
                    note=format!("{} files, {} peak RAM, one thread", n.files, mb(n.ram_mb))
                />
            })}
            <StatTile
                value=pct(stats.ranker.held_out.learned_correct_pct)
                label="right fix picked by the ranker"
                note=format!("vs {} lexical; {} wrong picks vs {}", pct(stats.ranker.held_out.lexical_correct_pct), stats.ranker.held_out.learned_wrong, stats.ranker.held_out.lexical_wrong)
            />
            {field_last.map(|f| view! {
                <StatTile
                    value=format!("{}", stats.field.repos)
                    label=format!("{} repositories in the field study", stats.field.distro)
                    note=format!("{} findings on {}", f.findings, f.date)
                />
            })}
        </div>
    }
}

#[component]
fn Growth(releases: Releases) -> impl IntoView {
    let rows: Vec<Row> = releases
        .versions
        .iter()
        .filter_map(|v| {
            v.rules.map(|r| Row {
                label: format!("v{}", v.version),
                values: vec![r as f64],
            })
        })
        .collect();
    if rows.is_empty() {
        return view! { <p class="muted">"No rule counts recorded for the published versions."</p> }.into_any();
    }
    view! {
        <BarChart
            title="Rules per published version"
            caption="From each version's README. Versions before 0.2.3 used an earlier engine without rule IDs."
            series=vec!["Rules"]
            rows=rows
            fmt=int
        />
    }
    .into_any()
}

#[component]
fn Details(stats: Stats) -> impl IntoView {
    let perf = stats.performance.clone();
    let time_rows: Vec<Row> = perf
        .repos
        .iter()
        .map(|r| Row {
            label: r.name.clone(),
            values: vec![r.seconds],
        })
        .collect();
    let ram_rows: Vec<Row> = perf
        .repos
        .iter()
        .map(|r| Row {
            label: r.name.clone(),
            values: vec![r.ram_mb],
        })
        .collect();
    let h = &stats.ranker.held_out;
    let f = &stats.ranker.folds;
    let correct = vec![
        Row {
            label: format!("Shipped model ({} cases)", h.cases),
            values: vec![h.learned_correct_pct, h.lexical_correct_pct],
        },
        Row {
            label: format!("5 package folds ({} cases)", f.cases),
            values: vec![f.learned_correct_pct, f.lexical_correct_pct],
        },
    ];
    let wrong = vec![
        Row {
            label: "Shipped model".into(),
            values: vec![h.learned_wrong as f64, h.lexical_wrong as f64],
        },
        Row {
            label: "5 package folds".into(),
            values: vec![f.learned_wrong as f64, f.lexical_wrong as f64],
        },
    ];
    let field_rows: Vec<Row> = stats
        .field
        .runs
        .iter()
        .map(|r| Row {
            label: r.date.clone(),
            values: vec![r.findings as f64],
        })
        .collect();
    view! {
        <h2>"Speed and memory"</h2>
        <p class="muted small">{perf.method.clone()} " Measured " {perf.measured.clone()} "."</p>
        <div class="chart-grid">
            <BarChart title="Wall time per repository" caption="Lower is better" series=vec!["Time"] rows=time_rows fmt=secs/>
            <BarChart title="Peak memory per repository" caption="Lower is better" series=vec!["Peak RAM"] rows=ram_rows fmt=mb/>
        </div>
        <div class="table-wrap">
            <table>
                <thead><tr><th>"Repository"</th><th class="num">"Files parsed"</th><th>"Findings on the unmodified code"</th></tr></thead>
                <tbody>
                    {perf.repos.into_iter().map(|r| view! {
                        <tr><td>{r.name}</td><td class="num">{r.files}</td><td>{r.findings}</td></tr>
                    }).collect_view()}
                </tbody>
            </table>
        </div>

        <h2>"Mutation benchmark"</h2>
        <p class="muted small">{stats.mutation.note.clone()}</p>
        <div class="table-wrap">
            <table>
                <thead><tr><th>"Injected fault"</th><th>"Rule"</th><th class="num">"Injected"</th><th class="num">"Detected"</th></tr></thead>
                <tbody>
                    {stats.mutation.rows.iter().cloned().map(|r| view! {
                        <tr><td>{r.mutation}</td><td><code>{r.rule}</code></td><td class="num">{r.injected}</td><td class="num">{r.detected}</td></tr>
                    }).collect_view()}
                </tbody>
            </table>
        </div>

        <h2>"Fix ranker"</h2>
        <p class="muted small">
            {format!("{} weights, {}. Held-out cases come from packages and names not seen in training.", stats.ranker.weights, stats.ranker.size)}
        </p>
        <div class="chart-grid">
            <BarChart title="Correct picks" caption="Higher is better" series=vec!["Learned ranker", "Lexical ranking"] rows=correct fmt=pct max=100.0/>
            <BarChart title="Wrong picks" caption="Lower is better" series=vec!["Learned ranker", "Lexical ranking"] rows=wrong fmt=int/>
        </div>

        <h2>"Field study"</h2>
        <p class="muted small">{format!("{} {} repositories from rosdistro. {}", stats.field.repos, stats.field.distro, stats.field.note)}</p>
        <BarChart title="Findings per run" caption="Same commits, more rules in the later run" series=vec!["Findings"] rows=field_rows fmt=int/>
    }
}
