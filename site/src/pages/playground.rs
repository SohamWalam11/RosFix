use crate::data::{
    choose_folder, copy_text, decode_share, encode_share, location_hash, page_url, render_inline,
    run_in_browser, set_location_hash, Diag, FixEdit, Report, WsFile, BASE,
};
use crate::examples::EXAMPLES;
use leptos::prelude::*;

#[derive(Clone, PartialEq)]
enum RunState {
    Idle,
    Running,
    Done { report: Report, ms: u32 },
    Failed(String),
}

const DISTROS: &[&str] = &["humble", "jazzy", "kilted", "rolling"];

/// Applies a fix's byte-offset edits; false (and no change) if any edit does not fit.
fn apply_edits(files: &mut [WsFile], edits: &[FixEdit]) -> bool {
    let mut sorted: Vec<&FixEdit> = edits.iter().collect();
    sorted.sort_by(|a, b| a.file.cmp(&b.file).then(b.start_byte.cmp(&a.start_byte)));
    let fits = sorted.iter().all(|e| {
        files.iter().any(|f| {
            f.path == e.file
                && e.start_byte <= e.end_byte
                && e.end_byte <= f.text.len()
                && f.text.is_char_boundary(e.start_byte)
                && f.text.is_char_boundary(e.end_byte)
        })
    });
    if !fits {
        return false;
    }
    for e in sorted {
        if let Some(f) = files.iter_mut().find(|f| f.path == e.file) {
            f.text
                .replace_range(e.start_byte..e.end_byte, &e.replacement);
        }
    }
    true
}

fn initial_files() -> (Vec<WsFile>, &'static str) {
    let h = location_hash();
    if let Some(enc) = h.strip_prefix("#ws=") {
        if let Ok(files) = serde_json::from_str::<Vec<WsFile>>(&decode_share(enc)) {
            if !files.is_empty() {
                return (files, "");
            }
        }
    }
    (EXAMPLES[0].files(), EXAMPLES[0].id)
}

fn sev_rank(s: &str) -> u8 {
    match s {
        "error" => 0,
        "warning" => 1,
        _ => 2,
    }
}

#[component]
pub fn Playground() -> impl IntoView {
    let (start, start_example) = initial_files();
    let files = RwSignal::new(start);
    let selected = RwSignal::new(0usize);
    let example = RwSignal::new(start_example.to_string());
    let distro = RwSignal::new("jazzy".to_string());
    let state = RwSignal::new(RunState::Idle);
    let stale = RwSignal::new(false);
    let note = RwSignal::new(String::new());
    let new_path = RwSignal::new(String::new());

    let run = move || {
        if state.get_untracked() == RunState::Running {
            return;
        }
        state.set(RunState::Running);
        stale.set(false);
        let fs = files.get_untracked();
        let args: Vec<String> = [
            "check",
            "/ws",
            "--no-ros",
            "--fail-on",
            "never",
            "--format",
            "json",
            "--distro",
        ]
        .iter()
        .map(|s| s.to_string())
        .chain([distro.get_untracked()])
        .collect();
        leptos::task::spawn_local(async move {
            let next = match run_in_browser(&fs, &args).await {
                Ok(r) => match serde_json::from_str::<Report>(&r.stdout) {
                    Ok(mut report) => {
                        report.diagnostics.sort_by(|a, b| {
                            sev_rank(&a.severity)
                                .cmp(&sev_rank(&b.severity))
                                .then(a.location.file.cmp(&b.location.file))
                                .then(a.location.line.cmp(&b.location.line))
                        });
                        RunState::Done { report, ms: r.ms }
                    }
                    Err(_) => RunState::Failed(if r.stderr.trim().is_empty() {
                        format!("rosfix exited with code {} and no report", r.code)
                    } else {
                        r.stderr
                    }),
                },
                Err(e) => RunState::Failed(e),
            };
            state.set(next);
        });
    };

    let load_example = move |id: String| {
        if let Some(ex) = EXAMPLES.iter().find(|e| e.id == id) {
            files.set(ex.files());
            selected.set(0);
            example.set(id);
            set_location_hash("");
            run();
        }
    };

    let apply = move |edits: Vec<FixEdit>| {
        let mut ok = false;
        files.update(|fs| ok = apply_edits(fs, &edits));
        if ok {
            note.set(String::new());
            run();
        } else {
            note.set(
                "That fix no longer matches the file (it was edited). Run again first.".into(),
            );
        }
    };

    let apply_all = move || {
        let RunState::Done { report, .. } = state.get_untracked() else {
            return;
        };
        // Take every safe fix whose edits do not overlap one already taken (two fixes for the
        // same text), apply them in one pass, and let the next run report what remains.
        let span = |e: &FixEdit| (e.start_byte, e.end_byte.max(e.start_byte + 1));
        let mut taken: Vec<FixEdit> = Vec::new();
        for f in report
            .diagnostics
            .iter()
            .filter_map(|d| d.fix.as_ref())
            .filter(|f| f.safety == "safe")
        {
            let overlaps = f.edits.iter().any(|e| {
                taken
                    .iter()
                    .any(|t| t.file == e.file && span(e).0 < span(t).1 && span(t).0 < span(e).1)
            });
            if !overlaps {
                taken.extend(f.edits.iter().cloned());
            }
        }
        let mut fs = files.get_untracked();
        if !taken.is_empty() && apply_edits(&mut fs, &taken) {
            files.set(fs);
            run();
        }
    };

    let share = move || {
        let json = serde_json::to_string(&files.get_untracked()).unwrap_or_default();
        let enc = encode_share(&json);
        if enc.len() > 60_000 {
            note.set("These files are too large for a link; share the folder instead.".into());
            return;
        }
        set_location_hash(&format!("ws={enc}"));
        copy_text(&format!("{}#ws={enc}", page_url()));
        note.set("Link copied. It contains the files themselves; no server stores them.".into());
    };

    let open_folder = move || {
        leptos::task::spawn_local(async move {
            let picked = choose_folder().await;
            if picked.is_empty() {
                note.set(
                    "No ROS files found in that folder (C++ sources are not read in the browser)."
                        .into(),
                );
                return;
            }
            note.set(format!("Loaded {} files.", picked.len()));
            files.set(picked);
            selected.set(0);
            example.set(String::new());
            set_location_hash("");
            run();
        });
    };

    let goto = move |file: String| {
        if let Some(i) = files.with_untracked(|fs| fs.iter().position(|f| f.path == file)) {
            selected.set(i);
        }
    };

    // First analysis on load.
    Effect::new(move |prev: Option<()>| {
        if prev.is_none() {
            run();
        }
    });

    let current_text = move || {
        files.with(|fs| {
            fs.get(selected.get())
                .map(|f| f.text.clone())
                .unwrap_or_default()
        })
    };
    let current_path = move || {
        files.with(|fs| {
            fs.get(selected.get())
                .map(|f| f.path.clone())
                .unwrap_or_default()
        })
    };

    view! {
        <section class="wrap page wide">
            <div class="play-head">
                <div>
                    <h1>"Playground"</h1>
                    <p class="muted">
                        "The real rosfix, compiled to WebAssembly, runs in this tab. Your files never leave the browser. "
                        "C++ sources are not analysed here; use the command line for those."
                    </p>
                </div>
                <div class="play-controls">
                    <label class="field">
                        <span>"Example"</span>
                        <select prop:value=move || example.get() on:change=move |ev| load_example(event_target_value(&ev))>
                            <option value="" disabled=true>"Your files"</option>
                            {EXAMPLES.iter().map(|e| view! { <option value=e.id>{e.title}</option> }).collect_view()}
                        </select>
                    </label>
                    <label class="field">
                        <span>"ROS 2"</span>
                        <select prop:value=move || distro.get() on:change=move |ev| { distro.set(event_target_value(&ev)); run(); }>
                            {DISTROS.iter().map(|d| view! { <option value=*d>{*d}</option> }).collect_view()}
                        </select>
                    </label>
                    <button class="btn" on:click=move |_| open_folder()>"Open a folder…"</button>
                    <button class="btn" on:click=move |_| share()>"Copy share link"</button>
                    <button class="btn primary" on:click=move |_| run() disabled=move || state.get() == RunState::Running>
                        {move || if state.get() == RunState::Running { "Checking…" } else { "Check" }}
                    </button>
                </div>
            </div>
            {move || {
                let id = example.get();
                EXAMPLES.iter().find(|e| e.id == id).map(|e| view! { <p class="small">{render_inline(e.blurb)}</p> })
            }}
            <p class="note small" aria-live="polite">{move || note.get()}</p>

            <div class="play">
                <div class="files" aria-label="Workspace files">
                    <ul>
                        {move || files.with(|fs| fs.iter().enumerate().map(|(i, f)| {
                            let path = f.path.clone();
                            view! {
                                <li class:active=move || selected.get() == i>
                                    <button class="file-btn" on:click=move |_| selected.set(i) title=path.clone()>{path.clone()}</button>
                                    <button class="icon-btn" aria-label=format!("Remove {}", f.path) on:click=move |_| {
                                        files.update(|fs| { if i < fs.len() { fs.remove(i); } });
                                        selected.set(0);
                                        stale.set(true);
                                    }>"×"</button>
                                </li>
                            }
                        }).collect_view())}
                    </ul>
                    <form class="add-file" on:submit=move |ev| {
                        ev.prevent_default();
                        let p = new_path.get_untracked().trim().trim_start_matches('/').to_string();
                        if p.is_empty() || files.with_untracked(|fs| fs.iter().any(|f| f.path == p)) { return; }
                        files.update(|fs| fs.push(WsFile { path: p, text: String::new() }));
                        selected.set(files.with_untracked(|fs| fs.len() - 1));
                        new_path.set(String::new());
                    }>
                        <input type="text" placeholder="pkg/config/new.yaml" aria-label="New file path"
                            prop:value=move || new_path.get() on:input=move |ev| new_path.set(event_target_value(&ev))/>
                        <button class="btn small-btn" type="submit">"Add"</button>
                    </form>
                </div>

                <div class="editor">
                    <div class="editor-path"><code>{current_path}</code></div>
                    <textarea
                        spellcheck="false"
                        aria-label="File contents"
                        prop:value=current_text
                        on:input=move |ev| {
                            let v = event_target_value(&ev);
                            let i = selected.get_untracked();
                            files.update(|fs| if let Some(f) = fs.get_mut(i) { f.text = v; });
                            stale.set(true);
                        }
                    ></textarea>
                </div>

                <div class="results" aria-live="polite">
                    {move || match state.get() {
                        RunState::Idle => view! { <p class="muted">"Press Check to analyse these files."</p> }.into_any(),
                        RunState::Running => view! { <p class="muted">"Checking… (the first run downloads rosfix, about 3 MB)"</p> }.into_any(),
                        RunState::Failed(e) => view! { <div class="error-box"><strong>"rosfix could not run"</strong><pre>{e}</pre></div> }.into_any(),
                        RunState::Done { report, ms } => {
                            let n = report.diagnostics.len();
                            let fixable = report.diagnostics.iter().filter(|d| d.fix.as_ref().is_some_and(|f| f.safety == "safe")).count();
                            let ran: Vec<String> = report.agents.iter().filter(|a| a.ran).map(|a| a.id.clone()).collect();
                            view! {
                                <div class="results-head">
                                    <strong>{if n == 0 { "No findings".to_string() } else { format!("{n} finding{}", if n == 1 { "" } else { "s" }) }}</strong>
                                    <span class="muted small">{format!("rosfix {} · {ms} ms", report.tool.version)}</span>
                                    {(fixable > 1).then(|| view! { <button class="btn small-btn" on:click=move |_| apply_all()>{format!("Apply {fixable} fixes")}</button> })}
                                </div>
                                {move || stale.get().then(|| view! { <p class="note small">"Files changed since this run. Press Check to update."</p> })}
                                <p class="muted small">"Agents that ran: " {if ran.is_empty() { "none".to_string() } else { ran.join(", ") }}</p>
                                <ol class="findings">
                                    {report.diagnostics.into_iter().map(|d| view! { <Finding d=d files=files goto=goto apply=apply/> }).collect_view()}
                                </ol>
                            }.into_any()
                        }
                    }}
                </div>
            </div>
        </section>
    }
}

#[component]
fn Finding(
    d: Diag,
    files: RwSignal<Vec<WsFile>>,
    goto: impl Fn(String) + Copy + Send + Sync + 'static,
    apply: impl Fn(Vec<FixEdit>) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    let line_text = files.with_untracked(|fs| {
        fs.iter().find(|f| f.path == d.location.file).and_then(|f| {
            f.text
                .lines()
                .nth(d.location.line.saturating_sub(1))
                .map(str::to_string)
        })
    });
    let file = d.location.file.clone();
    let where_ = format!(
        "{}:{}:{}",
        d.location.file, d.location.line, d.location.column
    );
    let rule_href = format!("{BASE}/rules?q={}", d.rule);
    view! {
        <li class=format!("finding sev-border-{}", d.severity)>
            <div class="finding-head">
                <span class=format!("sev sev-{}", d.severity)>{d.severity.clone()}</span>
                <a class="rule-id" href=rule_href title=d.name.clone()>{d.rule.clone()}</a>
                <button class="loc" on:click=move |_| goto(file.clone())>{where_}</button>
            </div>
            <p>{render_inline(&d.message)}</p>
            {line_text.map(|l| view! { <pre class="src"><span class="ln">{d.location.line}</span>{l}</pre> })}
            {d.help.clone().map(|h| view! { <p class="help">{render_inline(&h)}</p> })}
            {(!d.related.is_empty()).then(|| view! {
                <ul class="related">
                    {d.related.iter().map(|r| view! {
                        <li class="muted small">{format!("{}:{}: ", r.location.file, r.location.line)}{render_inline(&r.message)}</li>
                    }).collect_view()}
                </ul>
            })}
            {d.fix.clone().map(|f| {
                let safe = f.safety == "safe";
                let edits = f.edits.clone();
                view! {
                    <div class="fix">
                        <span>{render_inline(&f.description)}</span>
                        {safe.then(|| view! { <button class="btn small-btn" on:click=move |_| apply(edits.clone())>"Apply fix"</button> })}
                        {(!safe).then(|| view! { <span class="tag">{f.safety.clone()}</span> })}
                    </div>
                }
            })}
        </li>
    }
}
