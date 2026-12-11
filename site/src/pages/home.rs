use crate::data::{loaded, use_data, CopyLine, BASE};
use leptos::prelude::*;
use leptos_router::components::A;

const SAMPLE: &str = r#"$ rosfix check .
warning[P003]: `max_velocty` is not declared by node `/talker`, so this value is silently ignored
  --> demo_py/config/params.yaml:3:5
     3 |     max_velocty: 2.0
  note: demo_py/launch/demo.launch.py:8:31: node launched here
  help: Did you mean `max_velocity`?
  fix (auto): Rename `max_velocty` to `max_velocity`"#;

#[component]
pub fn Home() -> impl IntoView {
    let d = use_data();
    view! {
        <section class="hero">
            <div class="wrap hero-grid">
                <div>
                    <p class="eyebrow">"Static checker for ROS 2"</p>
                    <h1>"Catch the misconfigurations ROS 2 ignores without a word."</h1>
                    <p class="lede">
                        "A parameter with a typo, an integer where the node wants a double, a plugin name "
                        "one letter off: ROS 2 starts anyway and the value never arrives. rosfix reads your "
                        "launch files, parameter YAML, nodes, URDF and package manifests together and tells "
                        "you before you launch."
                    </p>
                    <div class="cta">
                        <A href=format!("{BASE}/playground") attr:class="btn primary">"Try it in the browser"</A>
                        <A href=format!("{BASE}/download") attr:class="btn">"Install"</A>
                    </div>
                    {loaded(d.catalog, |c| view! {
                        <p class="muted small">
                            "Version " {c.version.clone()} ": " {c.rules.len()} " rules in "
                            {c.agents.len()} " agents. No ROS installation needed."
                        </p>
                    })}
                </div>
                <pre class="terminal" aria-label="Example rosfix output">{SAMPLE}</pre>
            </div>
        </section>

        <section class="wrap band">
            <h2>"Install"</h2>
            <div class="install-grid">
                <div class="card">
                    <h3>"Python"</h3>
                    <CopyLine text="pip install rosfix"/>
                    <p class="muted small">"Also adds " <code>"ros2 rosfix"</code> "."</p>
                </div>
                <div class="card">
                    <h3>"Rust"</h3>
                    <CopyLine text="cargo install rosfix --locked"/>
                    <p class="muted small">"Needs Rust 1.88 or newer."</p>
                </div>
                <div class="card">
                    <h3>"Docker"</h3>
                    <CopyLine text="docker run --rm -v \"$PWD:/ws\" ghcr.io/sohamwalam11/rosfix:jazzy-lite /ws"/>
                    <p class="muted small">"Images for humble, jazzy and kilted."</p>
                </div>
            </div>
            <p><A href=format!("{BASE}/download")>"Binaries for Linux, macOS and Windows, and every earlier version →"</A></p>
        </section>

        <section class="wrap band">
            <h2>"What it checks"</h2>
            <p class="muted">"Each agent covers one problem area and runs only when your workspace has something it checks."</p>
            {loaded(d.catalog, |c| view! {
                <div class="agent-grid">
                    {c.agents.into_iter().filter(|a| a.rules > 0).map(|a| {
                        let href = format!("{BASE}/rules?agent={}", a.id);
                        view! {
                            <A href=href attr:class="agent-card">
                                <span class="agent-id">{a.id.clone()}</span>
                                <span class="agent-title">{a.title.clone()}</span>
                                <span class="agent-count">{a.rules} " rules"</span>
                            </A>
                        }
                    }).collect_view()}
                </div>
            })}
        </section>

        <section class="wrap band two-col">
            <div>
                <h2>"Fixes you can trust"</h2>
                <p>
                    "Every automatic fix is re-checked against the whole workspace before rosfix offers it. "
                    "When a name is wrong and there is no mechanical fix, a 1.3 KB learned ranker picks among "
                    "the names that really exist, and abstains when no option is clearly right."
                </p>
                <A href=format!("{BASE}/dashboard")>"See the measured results →"</A>
            </div>
            <div>
                <h2>"Runs where you work"</h2>
                <p>
                    "On the command line, in CI with SARIF or reviewdog output, in your editor through the "
                    "language server, and in this browser. It is single-threaded by default and typically "
                    "uses 10–50 MB of memory."
                </p>
                <A href=format!("{BASE}/docs/ci")>"Set it up in CI →"</A>
            </div>
        </section>
    }
}
