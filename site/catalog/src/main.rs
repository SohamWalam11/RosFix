//! `site-catalog OUT.json`: the rules, agents and manual of this rosfix build, for the
//! website. Generated from the registries, so the site cannot drift from the tool.

use rosfix::agents::all_agents;
use rosfix::rules::RULES;
use serde_json::{json, Value};

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "public/data/catalog.json".into());
    let agents: Vec<Value> = all_agents()
        .iter()
        .map(|a| {
            json!({
                "id": a.id(),
                "title": a.title(),
                "rules": RULES.iter().filter(|r| r.agent == a.id()).count(),
            })
        })
        .collect();
    let rules: Vec<Value> = RULES
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "name": r.name,
                "agent": r.agent,
                "severity": r.severity.as_str(),
                "enabled": r.enabled_by_default,
                "summary": r.summary,
                "explanation": r.explanation,
            })
        })
        .collect();
    let docs: Vec<Value> = rosfix::docs::topics()
        .map(|(name, about)| {
            json!({
                "name": name,
                "about": about,
                "markdown": rosfix::docs::render(Some(name)).unwrap_or_default(),
            })
        })
        .collect();
    let catalog = json!({
        "version": rosfix::VERSION,
        "agents": agents,
        "rules": rules,
        "docs": docs,
    });
    if let Some(dir) = std::path::Path::new(&out).parent() {
        std::fs::create_dir_all(dir).expect("create output directory");
    }
    std::fs::write(&out, serde_json::to_string(&catalog).unwrap()).expect("write catalog");
    eprintln!(
        "site-catalog: {} rules, {} agents, {} topics -> {out}",
        RULES.len(),
        agents.len(),
        docs.len()
    );
}
