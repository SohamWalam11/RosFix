//! `rosfix dashboard --tui`: the dashboard in the terminal (Ratatui).
//!
//! It shows the same payload as the web page (`crate::dashboard::payload`), so both always
//! agree. Nothing is drawn from anything else.
//! Severity is always a word as well as a colour.

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::symbols::Marker;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Axis, Bar, BarChart, BarGroup, Block, Cell, Chart, Dataset, GraphType, Paragraph, Row,
    Sparkline, Table, TableState, Tabs, Wrap,
};
use ratatui::{DefaultTerminal, Frame};
use serde_json::Value;

const ERR: Color = Color::Red;
const WARN: Color = Color::Yellow;
const NOTE: Color = Color::Cyan;
const ACCENT: Color = Color::Blue;
const DIM: Color = Color::DarkGray;

/// Opens the dashboard for `data` in the terminal until the user quits.
pub fn run(data: Value) -> std::io::Result<()> {
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() {
        return Err(std::io::Error::other(
            "--tui needs a terminal; without one, write the page or use --export",
        ));
    }
    let mut terminal = ratatui::init();
    let result = App::new(data).run(&mut terminal);
    ratatui::restore();
    result
}

pub(crate) struct App {
    d: Value,
    tab: usize,
    /// Severity shown on the Findings tab; `None` shows all.
    only: Option<&'static str>,
    rows: TableState,
    quit: bool,
}

impl App {
    pub(crate) fn new(d: Value) -> Self {
        let mut rows = TableState::default();
        rows.select(Some(0));
        App {
            d,
            tab: 0,
            only: None,
            rows,
            quit: false,
        }
    }

    fn tabs(&self) -> &'static [&'static str] {
        &["Overview", "Findings", "Trends", "Usage", "Agents"]
    }

    fn run(mut self, terminal: &mut DefaultTerminal) -> std::io::Result<()> {
        while !self.quit {
            terminal.draw(|f| self.draw(f))?;
            if let Event::Key(k) = event::read()?
                && k.kind == KeyEventKind::Press
            {
                self.key(k.code, k.modifiers);
            }
        }
        Ok(())
    }

    pub(crate) fn key(&mut self, code: KeyCode, mods: KeyModifiers) {
        let n = self.tabs().len();
        match code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char('c') if mods.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => self.go((self.tab + 1) % n),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                self.go((self.tab + n - 1) % n)
            }
            KeyCode::Char(c @ '1'..='9') if (c as usize - '1' as usize) < n => {
                self.go(c as usize - '1' as usize)
            }
            KeyCode::Down | KeyCode::Char('j') => self.rows.select_next(),
            KeyCode::Up | KeyCode::Char('k') => self.rows.select_previous(),
            KeyCode::PageDown => self.rows.scroll_down_by(10),
            KeyCode::PageUp => self.rows.scroll_up_by(10),
            KeyCode::Home | KeyCode::Char('g') => self.rows.select_first(),
            KeyCode::End | KeyCode::Char('G') => self.rows.select_last(),
            KeyCode::Char(c @ ('e' | 'w' | 'n' | 'a')) => {
                self.only = match c {
                    'e' => Some("error"),
                    'w' => Some("warning"),
                    'n' => Some("note"),
                    _ => None,
                };
                self.tab = 1;
                self.rows.select(Some(0));
            }
            _ => {}
        }
    }

    fn go(&mut self, tab: usize) {
        self.tab = tab;
        self.rows.select(Some(0));
    }

    pub(crate) fn draw(&mut self, f: &mut Frame) {
        let [head, tabs, body, foot] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(2),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(f.area());
        let title = "rosfix dashboard";
        let sub = format!(
            "{}  ·  {}",
            base(self.d["scan"]["workspace"].as_str().unwrap_or("")),
            period(&self.d)
        );
        f.render_widget(
            Line::from(vec![
                Span::from(title).bold(),
                Span::from(format!("  {sub}")).fg(DIM),
                Span::from(format!(
                    "  rosfix {}",
                    self.d["rosfix"].as_str().unwrap_or("")
                ))
                .fg(DIM),
            ]),
            head,
        );
        let titles: Vec<Line> = self
            .tabs()
            .iter()
            .enumerate()
            .map(|(i, t)| Line::from(format!(" {} {t} ", i + 1)))
            .collect();
        f.render_widget(
            Tabs::new(titles)
                .select(self.tab)
                .divider("")
                .highlight_style(
                    Style::new()
                        .fg(ACCENT)
                        .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                )
                .block(
                    Block::new()
                        .borders(ratatui::widgets::Borders::BOTTOM)
                        .border_style(Style::new().fg(DIM)),
                ),
            tabs,
        );
        match self.tab {
            0 => self.overview(f, body),
            1 => self.findings(f, body),
            2 => self.trends(f, body),
            3 => self.usage(f, body),
            _ => self.agents(f, body),
        }
        let keys = "←/→ or 1-5 tab  ↑/↓ scroll  e/w/n/a filter findings  q quit";
        f.render_widget(Line::from(keys).fg(DIM), foot);
    }

    // ---- the project dashboard ----

    fn overview(&mut self, f: &mut Frame, area: Rect) {
        let s = &self.d["scan"];
        let h = &self.d["history"];
        let [tiles, rest] =
            Layout::vertical([Constraint::Length(4), Constraint::Fill(1)]).areas(area);
        let fixable = n(&s["fixable"]);
        figures(
            f,
            tiles,
            &[
                ("Errors", num(n(&s["errors"])), ERR),
                ("Warnings", num(n(&s["warnings"])), WARN),
                ("Notes", num(n(&s["notes"])), NOTE),
                ("Safe fixes", num(fixable), ACCENT),
            ],
        );
        let [trend, facts] =
            Layout::horizontal([Constraint::Fill(3), Constraint::Fill(2)]).areas(rest);
        let runs = runs(h);
        let totals: Vec<u64> = runs.iter().map(|r| r.0 + r.1 + r.2).collect();
        let title = format!(" Findings per run, last {} ", totals.len());
        if totals.is_empty() {
            f.render_widget(
                empty(
                    " Findings per run ",
                    "No recorded runs for this workspace yet",
                ),
                trend,
            );
        } else {
            f.render_widget(
                Sparkline::default()
                    .block(Block::bordered().title(title))
                    .data(totals)
                    .style(Style::new().fg(ACCENT)),
                trend,
            );
        }
        let rows = [
            (
                "Distro",
                s["distro"].as_str().unwrap_or("not detected").to_string(),
            ),
            ("Packages", num(n(&s["packages"]))),
            ("Files read", num(n(&s["files"]))),
            ("Launch graphs", num(n(&s["launch_graphs"]))),
            ("Node instances", num(n(&s["node_instances"]))),
            (
                "Rules hit",
                num(s["rules"].as_object().map_or(0, |m| m.len() as u64)),
            ),
            ("Runs recorded", num(n(&h["runs_total"]))),
            ("Fixes written", num(n(&h["fixes_written"]))),
        ];
        let lines: Vec<Line> = rows
            .iter()
            .map(|(k, v)| {
                Line::from(vec![
                    Span::from(format!("{k:<16}")).fg(DIM),
                    Span::from(v.clone()),
                ])
            })
            .collect();
        f.render_widget(
            Paragraph::new(lines).block(Block::bordered().title(" This scan ")),
            facts,
        );
    }

    fn findings(&mut self, f: &mut Frame, area: Rect) {
        let s = &self.d["scan"];
        let all = s["findings"].as_array().cloned().unwrap_or_default();
        let shown: Vec<&Value> = all
            .iter()
            .filter(|x| self.only.is_none_or(|o| x["severity"] == o))
            .collect();
        let total = n(&s["findings_total"]);
        let title = format!(
            " Findings: {} of {}{}{} ",
            shown.len(),
            num(total),
            self.only.map_or(String::new(), |o| format!(", {o}s only")),
            if (all.len() as u64) < total {
                " (the payload lists the first 300)"
            } else {
                ""
            },
        );
        if shown.is_empty() {
            f.render_widget(empty(&title, "Nothing to show: no findings match"), area);
            return;
        }
        let [table, detail] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(5)]).areas(area);
        let rows: Vec<Row> = shown
            .iter()
            .map(|x| {
                let sev = x["severity"].as_str().unwrap_or("");
                Row::new(vec![
                    Cell::from(sev.to_string()).fg(sev_color(sev)),
                    Cell::from(x["rule"].as_str().unwrap_or("").to_string()),
                    Cell::from(format!(
                        "{}:{}",
                        x["file"].as_str().unwrap_or(""),
                        n(&x["line"])
                    ))
                    .fg(DIM),
                    Cell::from(x["message"].as_str().unwrap_or("").to_string()),
                ])
            })
            .collect();
        let widths = [
            Constraint::Length(8),
            Constraint::Length(26),
            Constraint::Length(34),
            Constraint::Fill(1),
        ];
        f.render_stateful_widget(
            Table::new(rows, widths)
                .header(Row::new(["Severity", "Rule", "Where", "Message"]).bold())
                .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
                .block(Block::bordered().title(title)),
            table,
            &mut self.rows,
        );
        let i = self.rows.selected().unwrap_or(0).min(shown.len() - 1);
        let x = shown[i];
        let mut lines = vec![Line::from(x["message"].as_str().unwrap_or("").to_string()).bold()];
        if let Some(h) = x["help"].as_str() {
            lines.push(Line::from(format!("help: {h}")));
        }
        if let Some(fix) = x["fix"]["description"].as_str() {
            lines.push(Line::from(format!("fix: {fix}")).fg(ACCENT));
        }
        f.render_widget(
            Paragraph::new(lines)
                .wrap(Wrap { trim: true })
                .block(Block::bordered()),
            detail,
        );
    }

    fn trends(&mut self, f: &mut Frame, area: Rect) {
        let runs = runs(&self.d["history"]);
        if runs.len() < 2 {
            f.render_widget(
                empty(
                    " Trend ",
                    "A trend needs two recorded runs of this workspace",
                ),
                area,
            );
            return;
        }
        let pts = |k: usize| -> Vec<(f64, f64)> {
            runs.iter()
                .enumerate()
                .map(|(i, r)| (i as f64, [r.0, r.1, r.2][k] as f64))
                .collect()
        };
        let (e, w, no) = (pts(0), pts(1), pts(2));
        let top = runs
            .iter()
            .map(|r| r.0.max(r.1).max(r.2))
            .max()
            .unwrap_or(0)
            .max(1) as f64;
        let last = (runs.len() - 1) as f64;
        let ds = vec![
            Dataset::default()
                .name("errors")
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .fg(ERR)
                .data(&e),
            Dataset::default()
                .name("warnings")
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .fg(WARN)
                .data(&w),
            Dataset::default()
                .name("notes")
                .marker(Marker::Braille)
                .graph_type(GraphType::Line)
                .fg(NOTE)
                .data(&no),
        ];
        let first = runs.first().map_or(0, |r| r.3);
        let latest = runs.last().map_or(0, |r| r.3);
        f.render_widget(
            Chart::new(ds)
                .block(Block::bordered().title(format!(" Findings per run, {} runs ", runs.len())))
                .x_axis(
                    Axis::default()
                        .bounds([0.0, last])
                        .labels(vec![Span::from(day(first)), Span::from(day(latest))])
                        .fg(DIM),
                )
                .y_axis(
                    Axis::default()
                        .bounds([0.0, top])
                        .labels(vec![Span::from("0"), Span::from(num(top as u64))])
                        .fg(DIM),
                )
                .legend_position(Some(ratatui::widgets::LegendPosition::TopLeft)),
            area,
        );
    }

    fn usage(&mut self, f: &mut Frame, area: Rect) {
        let h = &self.d["history"];
        let mut cmds: Vec<(String, u64)> = h["commands"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|c| (c["name"].as_str().unwrap_or("").to_string(), n(&c["count"])))
                    .collect()
            })
            .unwrap_or_default();
        cmds.sort_by_key(|c| std::cmp::Reverse(c.1));
        let [bars, facts] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(5)]).areas(area);
        if cmds.is_empty() {
            f.render_widget(
                empty(" Commands run ", "No recorded runs in this period"),
                bars,
            );
        } else {
            let group: Vec<Bar> = cmds
                .iter()
                .map(|(name, c)| {
                    Bar::default()
                        .value(*c)
                        .label(Line::from(name.clone()))
                        .text_value(num(*c))
                })
                .collect();
            f.render_widget(
                BarChart::default()
                    .block(Block::bordered().title(" Commands run "))
                    .direction(ratatui::layout::Direction::Horizontal)
                    .bar_width(1)
                    .bar_gap(0)
                    .bar_style(Style::new().fg(ACCENT))
                    .data(BarGroup::default().bars(&group)),
                bars,
            );
        }
        let dur = &h["duration"];
        let line = if dur.is_null() {
            "Scan time: not measured in these runs".to_string()
        } else {
            format!(
                "Scan time over {} runs: average {}, fastest {}, slowest {}",
                num(n(&dur["runs"])),
                ms(n(&dur["avg_ms"])),
                ms(n(&dur["min_ms"])),
                ms(n(&dur["max_ms"])),
            )
        };
        let lines = vec![
            Line::from(line),
            Line::from(format!(
                "{} runs in {} workspaces, {} fixes written",
                num(n(&h["runs_total"])),
                num(n(&h["workspaces"])),
                num(n(&h["fixes_written"]))
            )),
            Line::from(h["first"].as_u64().map_or("No runs recorded".into(), |t| {
                format!("First run recorded {}", day(t))
            }))
            .fg(DIM),
        ];
        f.render_widget(Paragraph::new(lines).block(Block::bordered()), facts);
    }

    fn agents(&mut self, f: &mut Frame, area: Rect) {
        let agents = self.d["scan"]["agents"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if agents.is_empty() {
            f.render_widget(empty(" Agents ", "No agent information in this scan"), area);
            return;
        }
        let rows: Vec<Row> = agents
            .iter()
            .map(|a| {
                let found = n(&a["findings"]);
                Row::new(vec![
                    Cell::from(a["id"].as_str().unwrap_or("").to_string()),
                    Cell::from(a["title"].as_str().unwrap_or("").to_string()),
                    Cell::from(a["state"].as_str().unwrap_or("").to_string()).fg(DIM),
                    Cell::from(num(n(&a["checked"]))),
                    Cell::from(num(found)).fg(if found > 0 { WARN } else { Color::Reset }),
                ])
            })
            .collect();
        let widths = [
            Constraint::Length(14),
            Constraint::Fill(1),
            Constraint::Length(13),
            Constraint::Length(9),
            Constraint::Length(9),
        ];
        f.render_stateful_widget(
            Table::new(rows, widths)
                .header(Row::new(["Agent", "Checks", "State", "Checked", "Findings"]).bold())
                .row_highlight_style(Style::new().add_modifier(Modifier::REVERSED))
                .block(Block::bordered().title(format!(" {} agents ", agents.len()))),
            area,
            &mut self.rows,
        );
    }
}

// ---- pieces ----

fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

fn num(v: u64) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn ms(v: u64) -> String {
    if v >= 1000 {
        format!("{:.1} s", v as f64 / 1000.0)
    } else {
        format!("{v} ms")
    }
}

fn base(p: &str) -> &str {
    p.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("workspace")
}

fn period(d: &Value) -> String {
    match d["period"].as_str() {
        None | Some("all") => "all recorded time".into(),
        Some(p) => format!("last {} days", p.trim_end_matches('d')),
    }
}

/// A UTC date for a Unix time (civil-from-days).
fn day(ts: u64) -> String {
    let z = (ts / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn sev_color(s: &str) -> Color {
    match s {
        "error" => ERR,
        "warning" => WARN,
        _ => NOTE,
    }
}

/// (errors, warnings, notes, time) of each recorded run of this workspace, oldest first.
fn runs(h: &Value) -> Vec<(u64, u64, u64, u64)> {
    h["runs"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| {
                    (
                        n(&r["errors"]),
                        n(&r["warnings"]),
                        n(&r["notes"]),
                        n(&r["ts"]),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn empty<'a>(title: &'a str, why: &'a str) -> Paragraph<'a> {
    Paragraph::new(why)
        .fg(DIM)
        .block(Block::bordered().title(title))
}

/// A row of labelled figures, each in its own box.
fn figures(f: &mut Frame, area: Rect, items: &[(&str, String, Color)]) {
    let cells = Layout::horizontal(vec![Constraint::Fill(1); items.len()]).split(area);
    for ((label, value, color), r) in items.iter().zip(cells.iter()) {
        f.render_widget(
            Paragraph::new(Line::from(value.clone()).bold().fg(*color)).block(
                Block::bordered()
                    .title(format!(" {label} "))
                    .border_style(Style::new().fg(DIM)),
            ),
            *r,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use serde_json::json;

    fn screen(app: &mut App) -> String {
        let mut t = Terminal::new(TestBackend::new(120, 32)).unwrap();
        t.draw(|f| app.draw(f)).unwrap();
        let buf = t.backend().buffer().clone();
        buf.content()
            .iter()
            .map(|c| c.symbol())
            .collect::<Vec<_>>()
            .chunks(120)
            .map(|l| l.concat())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn user() -> Value {
        json!({
            "v": 1, "rosfix": "0.0.0", "generated": 1_765_000_000u64, "period": "30d",
            "scan": {
                "workspace": "/ws/robot", "distro": "jazzy", "errors": 2, "warnings": 1, "notes": 0,
                "fixable": 1, "packages": 3, "files": 9, "launch_graphs": 1, "node_instances": 4,
                "rules": {"param-unknown": 2}, "findings_total": 3,
                "findings": [
                    {"file": "a.yaml", "line": 3, "rule": "param-unknown", "severity": "error", "message": "unknown parameter max_vel", "help": "did you mean max_vel_x?", "fix": {"description": "rename", "safe": true}},
                    {"file": "b.py", "line": 7, "rule": "qos-mismatch", "severity": "warning", "message": "QoS differs", "help": null, "fix": null}
                ],
                "agents": [{"id": "params", "title": "Parameters", "state": "ran", "findings": 2, "checked": 10}]
            },
            "history": {
                "runs_total": 3, "first": 1_764_000_000u64, "workspaces": 1, "fixes_written": 1,
                "duration": {"runs": 2, "avg_ms": 1500, "min_ms": 900, "max_ms": 2100},
                "commands": [{"name": "check", "count": 2, "last": 1}, {"name": "dashboard", "count": 1, "last": 2}],
                "runs": [
                    {"ts": 1_764_000_000u64, "errors": 4, "warnings": 2, "notes": 1},
                    {"ts": 1_765_000_000u64, "errors": 2, "warnings": 1, "notes": 0}
                ]
            }
        })
    }

    #[test]
    fn every_user_tab_draws_its_data() {
        let mut app = App::new(user());
        let s = screen(&mut app);
        assert!(
            s.contains("Errors") && s.contains("robot") && s.contains("jazzy"),
            "{s}"
        );
        app.key(KeyCode::Char('2'), KeyModifiers::NONE);
        let s = screen(&mut app);
        assert!(
            s.contains("unknown parameter max_vel") && s.contains("did you mean"),
            "{s}"
        );
        app.key(KeyCode::Char('w'), KeyModifiers::NONE);
        let s = screen(&mut app);
        assert!(
            s.contains("QoS differs") && !s.contains("unknown parameter"),
            "{s}"
        );
        for (k, want) in [('3', "2 runs"), ('4', "average 1.5 s"), ('5', "Parameters")] {
            app.key(KeyCode::Char(k), KeyModifiers::NONE);
            let s = screen(&mut app);
            assert!(s.contains(want), "{want}\n{s}");
        }
        app.key(KeyCode::Char('q'), KeyModifiers::NONE);
        assert!(app.quit);
    }

    #[test]
    fn an_empty_history_says_so() {
        let mut d = user();
        d["history"]["runs"] = json!([]);
        d["history"]["commands"] = json!([]);
        d["history"]["duration"] = Value::Null;
        let mut app = App::new(d);
        app.key(KeyCode::Char('3'), KeyModifiers::NONE);
        assert!(screen(&mut app).contains("needs two recorded runs"));
        app.key(KeyCode::Char('4'), KeyModifiers::NONE);
        let s = screen(&mut app);
        assert!(
            s.contains("No recorded runs") && s.contains("not measured"),
            "{s}"
        );
    }

    #[test]
    fn dates_are_utc_calendar_days() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(1_765_411_200), "2025-12-11");
        assert_eq!(num(1_234_567), "1,234,567");
        assert_eq!(base("/ws/robot/"), "robot");
    }
}
