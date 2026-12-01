use crate::data::{
    human_size, loaded, use_data, user_platform, Asset, CopyLine, Releases, Version, REPO,
};
use leptos::prelude::*;

#[component]
pub fn Download() -> impl IntoView {
    let d = use_data();
    view! {
        <section class="wrap page">
            <h1>"Download"</h1>
            <p class="lede">
                "Every published version of rosfix, newest first. Binaries need nothing else installed; "
                "check them against the SHA-256 shown here or in " <code>"SHA256SUMS"</code> "."
            </p>
            {loaded(d.releases, |r| view! { <Versions releases=r/> })}
        </section>
    }
}

/// The asset that fits this browser's platform, if any.
fn asset_for(platform: &str, assets: &[Asset]) -> Option<Asset> {
    let target = match platform {
        "windows" => "x86_64-pc-windows-msvc",
        "macos" => "aarch64-apple-darwin",
        "linux-arm" => "aarch64-unknown-linux-gnu",
        "linux" => "x86_64-unknown-linux-gnu",
        _ => return None,
    };
    assets.iter().find(|a| a.name.contains(target)).cloned()
}

fn platform_name(asset: &str) -> &'static str {
    [
        ("x86_64-unknown-linux-gnu", "Linux x86_64"),
        ("aarch64-unknown-linux-gnu", "Linux ARM64"),
        ("x86_64-apple-darwin", "macOS Intel"),
        ("aarch64-apple-darwin", "macOS Apple silicon"),
        ("x86_64-pc-windows-msvc", "Windows x86_64"),
        ("win_amd64", "Windows x86_64 (wheel)"),
        ("macosx_11_0_arm64", "macOS Apple silicon (wheel)"),
        ("macosx_10_12_x86_64", "macOS Intel (wheel)"),
        ("manylinux_2_28_aarch64", "Linux ARM64 (wheel)"),
        ("manylinux_2_17_x86_64", "Linux x86_64 (wheel)"),
        (".tar.gz", "Source (sdist)"),
        ("SHA256SUMS", "Checksums"),
    ]
    .iter()
    .find(|(k, _)| asset.contains(k))
    .map(|(_, v)| *v)
    .unwrap_or("")
}

fn is_binary(a: &Asset) -> bool {
    !a.name.ends_with(".whl")
        && ["-unknown-linux-", "-apple-darwin", "-pc-windows-"]
            .iter()
            .any(|t| a.name.contains(t))
}

#[component]
fn Versions(releases: Releases) -> impl IntoView {
    let mut versions = releases.versions;
    versions.reverse();
    let latest = versions
        .iter()
        .find(|v| !v.yanked)
        .map(|v| v.version.clone())
        .unwrap_or_default();
    let with_binaries = versions
        .iter()
        .find(|v| {
            v.github
                .as_ref()
                .is_some_and(|g| g.assets.iter().any(is_binary))
        })
        .cloned();
    let platform = user_platform();

    let recommended = with_binaries.map(|v| {
        let g = v.github.clone().unwrap();
        let mine = asset_for(&platform, &g.assets);
        let binaries: Vec<Asset> = g.assets.iter().filter(|a| is_binary(a)).cloned().collect();
        view! {
            <div class="card feature">
                <h2>"Prebuilt binary, v" {v.version.clone()}</h2>
                {match mine {
                    Some(a) => view! {
                        <p>"For your system (" {platform_name(&a.name)} "):"</p>
                        <a class="btn primary" href=a.url.clone()>"Download " {a.name.clone()} " · " {human_size(a.size)}</a>
                    }.into_any(),
                    None => view! { <p>"Choose the archive for your system:"</p> }.into_any(),
                }}
                <ul class="asset-links">
                    {binaries.into_iter().map(|a| view! {
                        <li><a href=a.url.clone()>{platform_name(&a.name)}</a> <span class="muted small">{human_size(a.size)}</span></li>
                    }).collect_view()}
                </ul>
                <p class="muted small">
                    "Unpack it and put " <code>"rosfix"</code> " on your " <code>"PATH"</code> ". "
                    {(v.version != latest).then(|| format!("Newer versions ({latest}) are on crates.io and PyPI; their binaries appear here once their GitHub release is published."))}
                </p>
            </div>
        }
    });

    let channels = view! {
        <div class="install-grid">
            <div class="card">
                <h3>"PyPI"</h3>
                <CopyLine text=format!("pip install rosfix=={latest}")/>
            </div>
            <div class="card">
                <h3>"crates.io"</h3>
                <CopyLine text=format!("cargo install rosfix --version {latest} --locked")/>
            </div>
            <div class="card">
                <h3>"Docker"</h3>
                <CopyLine text="docker pull ghcr.io/sohamwalam11/rosfix:jazzy-lite"/>
            </div>
        </div>
    };

    view! {
        {recommended}
        <h2>"Install the latest version (" {latest.clone()} ")"</h2>
        {channels}
        <h2 id="all">"All versions"</h2>
        <ol class="timeline">
            {versions.into_iter().map(|v| {
                let is_latest = v.version == latest;
                view! { <VersionCard v=v latest=is_latest/> }
            }).collect_view()}
        </ol>
    }
}

#[component]
fn VersionCard(v: Version, latest: bool) -> impl IntoView {
    let ver = v.version.clone();
    let legacy = ver.starts_with("0.1.") || matches!(ver.as_str(), "0.2.0" | "0.2.1" | "0.2.2");
    let gh = v.github.clone();
    let pip = (!v.pypi.is_empty()).then(|| format!("pip install rosfix=={ver}"));
    let cargo = v
        .crates_io
        .then(|| format!("cargo install rosfix --version {ver} --locked"));
    let docker = v
        .docker
        .first()
        .cloned()
        .map(|t| format!("docker pull {t}"));
    let assets: Vec<Asset> = gh.as_ref().map(|g| g.assets.clone()).unwrap_or_default();
    let changes = v.changes.clone();
    view! {
        <li class="version" id=format!("v{ver}")>
            <div class="version-head">
                <h3>"v" {ver.clone()}</h3>
                <span class="muted">{v.date.clone()}</span>
                {latest.then(|| view! { <span class="badge good">"latest"</span> })}
                {(!latest).then(|| view! { <span class="badge">"unsupported"</span> })}
                {v.yanked.then(|| view! { <span class="badge bad">"yanked"</span> })}
                {legacy.then(|| view! { <span class="badge">"earlier engine"</span> })}
            </div>
            <dl class="facts">
                {v.msrv.clone().map(|m| view! { <div><dt>"Rust"</dt><dd>{m} "+"</dd></div> })}
                {v.rules.map(|r| view! { <div><dt>"Rules"</dt><dd>{r}</dd></div> })}
                {v.agents.map(|a| view! { <div><dt>"Agents"</dt><dd>{a}</dd></div> })}
                <div>
                    <dt>"Published on"</dt>
                    <dd class="links">
                        {v.crates_io.then(|| view! { <a href=format!("https://crates.io/crates/rosfix/{ver}")>"crates.io"</a> })}
                        {(!v.pypi.is_empty()).then(|| view! { <a href=format!("https://pypi.org/project/rosfix/{ver}/")>"PyPI"</a> })}
                        {gh.as_ref().map(|g| view! { <a href=g.url.clone()>"GitHub release"</a> })}
                    </dd>
                </div>
            </dl>
            {pip.map(|c| view! { <CopyLine text=c/> })}
            {cargo.map(|c| view! { <CopyLine text=c/> })}
            {docker.map(|c| view! { <CopyLine text=c/> })}
            {(!assets.is_empty()).then(|| view! {
                <details>
                    <summary>{format!("Files ({})", assets.len())}</summary>
                    <div class="table-wrap">
                        <table class="assets">
                            <thead><tr><th>"File"</th><th>"For"</th><th class="num">"Size"</th><th>"SHA-256"</th></tr></thead>
                            <tbody>
                                {assets.into_iter().map(|a| view! {
                                    <tr>
                                        <td><a href=a.url.clone()>{a.name.clone()}</a></td>
                                        <td>{platform_name(&a.name)}</td>
                                        <td class="num">{human_size(a.size)}</td>
                                        <td><code class="hash" title=a.sha256.clone().unwrap_or_default()>{a.sha256.clone().map(|h| format!("{}…", &h[..16.min(h.len())])).unwrap_or_else(|| "—".into())}</code></td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                </details>
            })}
            {(!changes.is_empty()).then(|| view! {
                <details>
                    <summary>{format!("Changes ({})", changes.len())}</summary>
                    <ul class="changes">
                        {changes.into_iter().map(|c| view! { <li>{c}</li> }).collect_view()}
                    </ul>
                </details>
            })}
            {(!v.crates_io && v.pypi.is_empty() && gh.is_none()).then(|| view! {
                <p class="muted small">"Source only: " <a href=format!("{REPO}/tree/v{ver}")>"v" {ver.clone()}</a></p>
            })}
        </li>
    }
}
