//! Drawing. Every screen is a pure function of `App`.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};

use crate::app::{App, Overlay, Pane, Screen};
use crate::art;
use crate::listing::{EXAMPLES, FIELDS, Verdict};
use crate::report::{Item, Level, shown_value};
use crate::theme::Theme;

const MIN_W: u16 = 80;
const MIN_H: u16 = 24;

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    f.render_widget(Block::new().style(app.theme.base()), area);
    if area.width < MIN_W || area.height < MIN_H {
        let msg = format!(
            "MachineCheck needs a {MIN_W}x{MIN_H} terminal; this one is {}x{}. Enlarge it, or press q.",
            area.width, area.height
        );
        f.render_widget(
            Paragraph::new(msg)
                .style(app.theme.base())
                .wrap(Wrap { trim: true }),
            area,
        );
        return;
    }
    match app.screen {
        Screen::Start => draw_start(f, app, area),
        Screen::Scan => draw_scan(f, app, area),
        Screen::Dashboard => draw_dashboard(f, app, area),
    }
    match &app.overlay {
        Overlay::Listing(_) => draw_listing_form(f, app, area),
        Overlay::Help => draw_help(f, app, area),
        Overlay::None => {}
    }
}

fn dot(t: &Theme) -> &'static str {
    if t.legacy() { " - " } else { " · " }
}

fn pad(s: &str, width: usize) -> String {
    format!("{s:<width$}")
}

fn block<'a>(t: &Theme, title: impl Into<Line<'a>>) -> Block<'a> {
    Block::new()
        .borders(Borders::ALL)
        .border_type(if t.legacy() {
            BorderType::Plain
        } else {
            BorderType::Rounded
        })
        .border_style(Style::default().fg(t.dim))
        .title(title.into().style(t.title()))
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    }
}

/// Cuts a line to `width` columns, ending with an ellipsis if anything was cut.
fn fit(t: &Theme, line: Line<'static>, width: usize) -> Line<'static> {
    let total: usize = line.spans.iter().map(|s| s.content.chars().count()).sum();
    if total <= width {
        return line;
    }
    let ellipsis = if t.legacy() { "~" } else { "…" };
    let mut left = width.saturating_sub(1);
    let mut spans = Vec::new();
    for span in line.spans {
        let n = span.content.chars().count();
        if n <= left {
            left -= n;
            spans.push(span);
        } else {
            let cut: String = span.content.chars().take(left).collect();
            spans.push(Span::styled(
                format!("{}{ellipsis}", cut.trim_end()),
                span.style,
            ));
            break;
        }
    }
    Line::from(spans)
}

/// Key hints as (key, label, short label); squeezed onto narrow terminals.
fn key_bar(t: &Theme, hints: &[(&str, &str, &str)], width: u16) -> Line<'static> {
    let build = |gap: &str, short: bool| -> Vec<Span<'static>> {
        hints
            .iter()
            .flat_map(|(k, long, brief)| {
                let k = if short && *k == "PgUp/PgDn" {
                    "PgUp/Dn"
                } else {
                    k
                };
                let w = if short { brief } else { long };
                vec![
                    Span::styled(
                        format!(" {k} "),
                        Style::default()
                            .fg(t.bg)
                            .bg(t.accent)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(format!(" {w}{gap}"), Style::default().fg(t.text)),
                ]
            })
            .collect()
    };
    let len = |v: &Vec<Span>| v.iter().map(|s| s.content.chars().count()).sum::<usize>();
    let wide = build("  ", false);
    if len(&wide) <= width as usize {
        return Line::from(wide);
    }
    fit(t, Line::from(build("", true)), width as usize)
}

fn key_hint<'a>(t: &Theme, key: &'a str, what: &'a str) -> Vec<Span<'a>> {
    vec![
        Span::styled(
            format!(" {key} "),
            Style::default()
                .fg(t.bg)
                .bg(t.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {what}  "), Style::default().fg(t.text)),
    ]
}

fn status_line<'a>(app: &'a App) -> Option<Line<'a>> {
    let (level, msg) = app.status.as_ref()?;
    let t = &app.theme;
    Some(Line::from(vec![
        Span::styled(
            format!(" {} ", t.badge(*level)),
            Style::default().fg(t.level_color(*level)),
        ),
        Span::styled(msg.as_str(), Style::default().fg(t.level_color(*level))),
    ]))
}

// ------------------------------------------------------------------ start ---

fn draw_start(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let mut lines: Vec<Line> = Vec::new();
    let show_author = area.height >= 22;

    let title_w = art::TITLE.iter().map(|l| l.len()).max().unwrap_or(0);
    lines.extend(
        art::TITLE
            .iter()
            .map(|l| Line::styled(pad(l, title_w), t.title())),
    );
    lines.push(Line::styled(
        format!(
            "read-only hardware inspection{}v{}",
            dot(t),
            env!("CARGO_PKG_VERSION")
        ),
        t.dim(),
    ));
    lines.push(Line::raw(""));

    lines.push(Line::styled("crafted by", t.dim()));
    if show_author {
        let w = art::AUTHOR.iter().map(|l| l.len()).max().unwrap_or(0);
        lines.extend(
            art::AUTHOR
                .iter()
                .map(|l| Line::styled(pad(l, w), t.title())),
        );
    } else {
        lines.push(Line::styled("A U T M U G", t.title()));
    }
    lines.push(Line::raw(""));

    let admin = if app.elevated {
        Span::styled("admin rights: yes", Style::default().fg(t.ok))
    } else {
        Span::styled(
            "admin rights: no (RAM modules, SMART and serial will be skipped)",
            Style::default().fg(t.warn),
        )
    };
    lines.push(Line::from(vec![
        Span::styled(
            app.host.clone(),
            Style::default().fg(t.text).add_modifier(Modifier::BOLD),
        ),
        Span::styled(dot(t), t.dim()),
        Span::styled(crate::system::os_name(), Style::default().fg(t.text)),
        Span::styled(dot(t), t.dim()),
        admin,
    ]));
    let listing = if app.listing.is_empty() {
        "seller's listing: not entered".to_string()
    } else {
        format!(
            "seller's listing: {} of {} fields entered",
            app.listing.filled(),
            FIELDS.len()
        )
    };
    lines.push(Line::from(vec![
        Span::styled(listing, t.dim()),
        Span::styled(dot(t), t.dim()),
        Span::styled(
            if app.redact {
                "serials hidden"
            } else {
                "serials shown"
            },
            t.dim(),
        ),
    ]));
    lines.push(Line::raw(""));

    let mut hints = vec![("Enter", "start scan", "scan")];
    if !app.elevated {
        hints.push(("a", "run as admin", "admin"));
    }
    hints.extend([
        ("l", "seller's listing", "listing"),
        ("r", "hide serials", "serials"),
        ("?", "help", "help"),
        ("q", "quit", "quit"),
    ]);
    lines.push(key_bar(t, &hints, area.width));
    if let Some(s) = status_line(app) {
        lines.push(Line::raw(""));
        lines.push(s);
    }

    let h = lines.len() as u16;
    let rect = centered(area, area.width, h);
    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), rect);
}

// ------------------------------------------------------------------- scan ---

fn draw_scan(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let [head, body, foot] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(5),
        Constraint::Length(1),
    ])
    .areas(area);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" MachineCheck ", t.title()),
            Span::styled(
                format!("scanning {} {}", app.host, t.spinner(app.tick)),
                Style::default().fg(t.text),
            ),
        ])),
        head,
    );

    let [left, right] =
        Layout::horizontal([Constraint::Length(36), Constraint::Min(20)]).areas(body);
    let n = app.report.sections.len();
    let progress: Vec<Line> = app
        .report
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i + 1 == n {
                Line::from(vec![
                    Span::styled(format!(" {} ", t.spinner(app.tick)), t.accent()),
                    Span::styled(
                        s.title.clone(),
                        Style::default().fg(t.text).add_modifier(Modifier::BOLD),
                    ),
                ])
            } else {
                let lv = s.status();
                Line::from(vec![
                    Span::styled(
                        format!(" {} ", t.badge(lv)),
                        Style::default().fg(t.level_color(lv)),
                    ),
                    Span::styled(s.title.clone(), Style::default().fg(t.text)),
                ])
            }
        })
        .collect();
    f.render_widget(Paragraph::new(progress).block(block(t, " Progress ")), left);

    let findings: Vec<Line> = app
        .report
        .sections
        .iter()
        .flat_map(|s| s.checks().map(move |(l, m)| (l, s.title.as_str(), m)))
        .filter(|(l, _, _)| *l != Level::Skip)
        .map(|(l, sec, m)| {
            Line::from(vec![
                Span::styled(
                    format!(" {} ", t.badge(l)),
                    Style::default().fg(t.level_color(l)),
                ),
                Span::styled(format!("{sec}: "), t.dim()),
                Span::styled(m.to_string(), Style::default().fg(t.text)),
            ])
        })
        .collect();
    let inner_h = right.height.saturating_sub(2) as usize;
    let skip = findings.len().saturating_sub(inner_h);
    f.render_widget(
        Paragraph::new(findings.into_iter().skip(skip).collect::<Vec<_>>())
            .block(block(t, " Findings, live ")),
        right,
    );

    let (ok, warn, fail) = counts(app);
    let mut spans = vec![Span::raw(" ")];
    spans.extend(verdict_spans(t, ok, warn, fail));
    spans.push(Span::raw("   "));
    spans.extend(key_hint(t, "Esc", "cancel"));
    f.render_widget(Paragraph::new(Line::from(spans)), foot);
}

fn counts(app: &App) -> (usize, usize, usize) {
    let mut c = (0, 0, 0);
    for s in &app.report.sections {
        for (l, _) in s.checks() {
            match l {
                Level::Ok => c.0 += 1,
                Level::Warn => c.1 += 1,
                Level::Fail => c.2 += 1,
                _ => {}
            }
        }
    }
    c
}

fn verdict_spans(t: &Theme, ok: usize, warn: usize, fail: usize) -> Vec<Span<'static>> {
    let bold = |c| Style::default().fg(c).add_modifier(Modifier::BOLD);
    vec![
        Span::styled(
            format!("{} {fail} fail", t.badge(Level::Fail).trim()),
            bold(t.fail),
        ),
        Span::raw("   "),
        Span::styled(
            format!("{} {warn} warn", t.badge(Level::Warn).trim()),
            bold(t.warn),
        ),
        Span::raw("   "),
        Span::styled(format!("{} {ok} ok", t.badge(Level::Ok).trim()), bold(t.ok)),
    ]
}

// -------------------------------------------------------------- dashboard ---

fn draw_dashboard(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let [head, glance, body, status, keys] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(7),
        Constraint::Min(6),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area);

    // Header
    let meta = app.report.meta.as_ref();
    let mut head_spans = vec![
        Span::styled(
            " MachineCheck ",
            Style::default()
                .fg(t.bg)
                .bg(t.accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {}", app.host),
            Style::default().fg(t.text).add_modifier(Modifier::BOLD),
        ),
        Span::styled(dot(&t), t.dim()),
        Span::styled(
            meta.map(|m| m.os.clone()).unwrap_or_default(),
            Style::default().fg(t.text),
        ),
        Span::styled(dot(&t), t.dim()),
    ];
    head_spans.push(if meta.is_some_and(|m| m.elevated) {
        Span::styled("full scan (admin)", Style::default().fg(t.ok))
    } else {
        Span::styled("limited scan: no admin rights", Style::default().fg(t.warn))
    });
    head_spans.push(Span::styled(dot(&t), t.dim()));
    head_spans.push(Span::styled(
        if app.redact {
            "serials hidden"
        } else {
            "serials shown"
        },
        t.dim(),
    ));
    if area.width >= 100 {
        head_spans.push(Span::styled(format!("{}by Autmug", dot(&t)), t.dim()));
    }
    f.render_widget(Paragraph::new(Line::from(head_spans)), head);

    draw_glance(f, app, glance);

    // Menu + detail
    let [menu_area, detail_area] =
        Layout::horizontal([Constraint::Length(30), Constraint::Min(30)]).areas(body);
    let issues = app.report.issues();
    let worst = issues.first().map(|i| i.0).unwrap_or(Level::Ok);
    let mut items = vec![
        menu_item(&t, worst, &format!("Issues ({})", issues.len())),
        listing_menu_item(&t, app),
    ];
    items.extend(app.report.sections.iter().map(|s| {
        menu_item(
            &t,
            s.status(),
            s.title.split(" (").next().unwrap_or(&s.title),
        )
    }));
    let mut state = ListState::default().with_selected(Some(app.selected));
    f.render_stateful_widget(
        List::new(items)
            .block(block(&t, " Sections "))
            .highlight_style(
                Style::default()
                    .fg(t.bg)
                    .bg(t.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        menu_area,
        &mut state,
    );

    let width = detail_area.width.saturating_sub(2);
    let (title, lines) = match app.pane() {
        Pane::Issues => (" Issues, worst first ".to_string(), issue_lines(app, width)),
        Pane::Listing => (
            " Seller's listing vs. this machine ".to_string(),
            listing_lines(app, width),
        ),
        Pane::Section(i) => match app.report.sections.get(i) {
            Some(s) => (
                format!(" {} ", s.title),
                section_lines(&t, &s.items, app.redact, width),
            ),
            None => (String::new(), Vec::new()),
        },
    };
    let max_scroll = (lines.len() as u16).saturating_sub(detail_area.height.saturating_sub(2) / 2);
    app.scroll = app.scroll.min(max_scroll);
    f.render_widget(
        Paragraph::new(lines)
            .block(block(&t, title))
            .wrap(Wrap { trim: false })
            .scroll((app.scroll, 0)),
        detail_area,
    );

    if let Some(s) = status_line(app) {
        f.render_widget(Paragraph::new(s), status);
    }
    let arrows = if t.legacy() { "Up/Dn" } else { "↑↓" };
    let mut hints = vec![
        (arrows, "section", "move"),
        ("PgUp/PgDn", "scroll", "scroll"),
        ("l", "listing", "list"),
        ("s", "save", "save"),
        ("r", "serials", "serial"),
    ];
    if meta.is_some_and(|m| !m.elevated) {
        hints.push(("a", "admin", "admin"));
    }
    hints.extend([("?", "help", "help"), ("q", "quit", "quit")]);
    f.render_widget(Paragraph::new(key_bar(&t, &hints, keys.width)), keys);
}

fn menu_item<'a>(t: &Theme, level: Level, title: &str) -> ListItem<'a> {
    ListItem::new(Line::from(vec![
        Span::styled(
            format!(" {} ", t.badge(level)),
            Style::default().fg(t.level_color(level)),
        ),
        Span::styled(title.to_string(), Style::default().fg(t.text)),
    ]))
}

fn listing_menu_item<'a>(t: &Theme, app: &App) -> ListItem<'a> {
    let level = if app.listing.is_empty() {
        Level::Skip
    } else if app
        .comparisons
        .iter()
        .any(|c| c.verdict == Verdict::Mismatch)
    {
        Level::Fail
    } else if app
        .comparisons
        .iter()
        .any(|c| matches!(c.verdict, Verdict::Partial | Verdict::Unknown))
    {
        Level::Warn
    } else {
        Level::Ok
    };
    menu_item(t, level, "Seller's listing")
}

/// Shortens "Intel(R) Core(TM) i7-8665U CPU @ 1.90GHz" to "Intel Core i7-8665U @ 1.90GHz".
fn short_cpu(s: &str) -> String {
    s.replace("(R)", "")
        .replace("(TM)", "")
        .replace(" CPU", "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// "4 / 8" -> "4C/8T"
fn cores_short(c: &str) -> String {
    match c.split_once('/') {
        Some((cores, threads)) => format!("{}C/{}T", cores.trim(), threads.trim()),
        None => c.to_string(),
    }
}

fn draw_glance(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let fx = &app.facts;
    let outer = block(t, " At a glance ");
    let inner = outer.inner(area);
    f.render_widget(outer, area);
    let [l, r] = Layout::horizontal([Constraint::Percentage(52), Constraint::Percentage(48)])
        .spacing(2)
        .areas(inner);

    let row = |label: &str, value: Vec<Span<'static>>| {
        let mut spans = vec![Span::styled(format!("{label:<9}"), t.dim())];
        spans.extend(value);
        Line::from(spans)
    };
    let plain = |s: String| vec![Span::styled(s, Style::default().fg(t.text))];
    let unknown = |why: &str| vec![Span::styled(why.to_string(), Style::default().fg(t.warn))];

    let model = [fx.manufacturer.as_deref(), fx.model.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let model = format!(
        "{model}{}",
        fx.model_code
            .as_ref()
            .map(|c| format!(" ({c})"))
            .unwrap_or_default()
    );
    let serial = match fx.serial.as_deref() {
        Some(s) if !s.starts_with('(') => {
            plain(shown_value("Serial number", s, app.redact).to_string())
        }
        _ => unknown("needs admin rights"),
    };
    let ram = match (fx.ram_installed_gb, fx.ram_usable.as_deref()) {
        (Some(gb), Some(u)) => plain(format!("{gb} GB installed{}{u} usable", dot(t))),
        (None, Some(u)) => {
            let mut v = plain(format!("{u} usable"));
            v.extend(unknown(&format!("{}modules: admin", dot(t))));
            v
        }
        (Some(gb), None) => plain(format!("{gb} GB")),
        _ => unknown("not reported"),
    };
    let warranty = match fx.warranty.as_deref() {
        Some(w) => vec![Span::styled(
            w.split_whitespace().next().unwrap_or(w).to_string(),
            t.accent(),
        )],
        None => plain("check the maker's support site with the serial".into()),
    };
    let left = vec![
        row(
            "Model",
            plain(if model.trim().is_empty() {
                "(not reported)".into()
            } else {
                model
            }),
        ),
        row("Serial", serial),
        row(
            "CPU",
            plain(format!(
                "{}{}",
                fx.cpu.as_deref().map(short_cpu).unwrap_or_default(),
                fx.cores
                    .as_deref()
                    .map(|c| format!("{}{}", dot(t), cores_short(c)))
                    .unwrap_or_default()
            )),
        ),
        row("RAM", ram),
        row("Warranty", warranty),
    ];

    let disks: Vec<_> = fx.internal_disks().collect();
    let drive = match disks.first() {
        Some(d) => {
            let mut v = plain(format!(
                "{} {}",
                d.size.as_deref().unwrap_or("?"),
                d.kind_label()
            ));
            // Green only when the hours look new AND nothing about the drive
            // was flagged: low hours alone don't make a drive new.
            let flagged = d.worst.filter(|l| *l >= Level::Warn);
            let usage = match flagged {
                Some(l) => t.level_color(l),
                None if d.hours.is_some_and(|h| h <= 50) => t.ok,
                None => t.text,
            };
            match d.hours {
                Some(h) => {
                    let cycles = d
                        .cycles
                        .map(|c| format!("{}{c} cycles", dot(t)))
                        .unwrap_or_default();
                    v.push(Span::styled(
                        format!("{}{h} h{cycles}", dot(t)),
                        Style::default().fg(usage),
                    ));
                }
                None => v.extend(unknown(&format!("{}hours: admin", dot(t)))),
            }
            if disks.len() > 1 {
                v.push(Span::styled(format!(" +{} more", disks.len() - 1), t.dim()));
            }
            v
        }
        None => unknown("no drives reported"),
    };
    let battery = match (&fx.battery_health, &fx.battery_cycles) {
        (None, None) => vec![Span::styled("none (desktop?)", t.dim())],
        (h, c) => plain(format!(
            "{} health{}{} cycles",
            h.as_deref().unwrap_or("?"),
            dot(t),
            c.as_deref().unwrap_or("?")
        )),
    };
    let (ok, warn, fail) = counts(app);
    let listing = if app.listing.is_empty() {
        vec![Span::styled("not entered, press l", t.dim())]
    } else {
        let n = |v: Verdict| app.comparisons.iter().filter(|c| c.verdict == v).count();
        let mut v = vec![Span::styled(
            format!("{} match", n(Verdict::Match) + n(Verdict::Likely)),
            Style::default().fg(t.ok),
        )];
        if n(Verdict::Mismatch) > 0 {
            v.push(Span::styled(
                format!("{}{} MISMATCH", dot(t), n(Verdict::Mismatch)),
                Style::default().fg(t.fail).add_modifier(Modifier::BOLD),
            ));
        }
        let unsure = n(Verdict::Partial) + n(Verdict::Unknown);
        if unsure > 0 {
            v.push(Span::styled(
                format!("{}{unsure} unsure", dot(t)),
                Style::default().fg(t.warn),
            ));
        }
        v
    };
    let right = vec![
        row("Drive", drive),
        row("Battery", battery),
        row("Verdict", verdict_spans(t, ok, warn, fail)),
        row("Listing", listing),
        row(
            "Exit",
            plain(match app.exit_code {
                Some(0) => "0, no issues".into(),
                Some(1) => "1, warnings".into(),
                Some(2) => "2, failures".into(),
                Some(c) => c.to_string(),
                None => "-".into(),
            }),
        ),
    ];
    let fit_all = |lines: Vec<Line<'static>>, w: u16| {
        lines
            .into_iter()
            .map(|x| fit(t, x, w as usize))
            .collect::<Vec<_>>()
    };
    f.render_widget(Paragraph::new(fit_all(left, l.width)), l);
    f.render_widget(Paragraph::new(fit_all(right, r.width)), r);
}

/// Greedy word wrap: the first row holds `first` columns, later rows `rest`.
fn wrap(text: &str, first: usize, rest: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut cur = String::new();
    let mut budget = first.max(10);
    for word in text.split_whitespace() {
        let len = cur.chars().count();
        if len == 0 {
            cur.push_str(word);
        } else if len + 1 + word.chars().count() <= budget {
            cur.push(' ');
            cur.push_str(word);
        } else {
            rows.push(std::mem::take(&mut cur));
            cur.push_str(word);
            budget = rest.max(10);
        }
    }
    if !cur.is_empty() || rows.is_empty() {
        rows.push(cur);
    }
    rows
}

/// A finding with its marker; wrapped lines are indented under the text.
fn check_lines(
    t: &Theme,
    level: Level,
    prefix: Option<&str>,
    msg: &str,
    width: u16,
) -> Vec<Line<'static>> {
    let color = t.level_color(level);
    let msg_style = match level {
        Level::Warn | Level::Fail => Style::default().fg(color),
        _ => Style::default().fg(t.text),
    };
    let badge = format!(" {} ", t.badge(level));
    let indent = badge.chars().count();
    let prefix = prefix.map(|p| format!("{p}: ")).unwrap_or_default();
    let avail = (width as usize).saturating_sub(indent + 1);
    let rows = wrap(msg, avail.saturating_sub(prefix.chars().count()), avail);
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.into_iter().enumerate() {
        let mut spans = Vec::new();
        if i == 0 {
            spans.push(Span::styled(
                badge.clone(),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ));
            if !prefix.is_empty() {
                spans.push(Span::styled(prefix.clone(), t.dim()));
            }
        } else {
            spans.push(Span::raw(" ".repeat(indent)));
        }
        spans.push(Span::styled(row, msg_style));
        out.push(Line::from(spans));
    }
    out
}

/// The scripts' "not running as root/Administrator" note, reworded for the app.
fn app_wording(msg: &str) -> &str {
    if msg.starts_with("Not running as") {
        "Not running with admin rights: RAM modules, SMART data, drive hours and the serial number were skipped. Press a to restart as admin."
    } else {
        msg
    }
}

fn issue_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let t = &app.theme;
    let mut lines: Vec<Line> = app
        .report
        .preamble
        .iter()
        .filter_map(|i| match i {
            Item::Check { level, msg } => {
                Some(check_lines(t, *level, None, app_wording(msg), width))
            }
            _ => None,
        })
        .flatten()
        .collect();
    let issues = app.report.issues();
    if issues.is_empty() {
        lines.extend(check_lines(
            t,
            Level::Ok,
            None,
            "no warnings or failures",
            width,
        ));
    }
    for (level, section, msg) in issues {
        lines.extend(check_lines(
            t,
            level,
            Some(section.split(" (").next().unwrap_or(section)),
            msg,
            width,
        ));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        " Open a section on the left for every value behind these findings.",
        t.dim(),
    ));
    lines
}

fn listing_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let t = &app.theme;
    if app.listing.is_empty() {
        return vec![
            Line::styled(
                " Press l and type what the seller advertised:",
                Style::default().fg(t.text),
            ),
            Line::styled(
                " model, CPU, RAM, storage, GPU. Fill only what you know.",
                Style::default().fg(t.text),
            ),
            Line::raw(""),
            Line::styled(
                " Each value is checked against what this machine reports:",
                t.dim(),
            ),
            Line::from(vec![
                Span::styled(" MATCH ", Style::default().fg(t.ok)),
                Span::styled(" LIKELY ", Style::default().fg(t.info)),
                Span::styled(" PARTIAL ", Style::default().fg(t.warn)),
                Span::styled(" MISMATCH ", Style::default().fg(t.fail)),
            ]),
        ];
    }
    let mut lines = Vec::new();
    for c in &app.comparisons {
        let color = t.verdict_color(c.verdict);
        lines.push(Line::from(vec![
            Span::styled(
                format!(" {:<9}", c.verdict.label()),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                c.field,
                Style::default().fg(t.text).add_modifier(Modifier::BOLD),
            ),
        ]));
        let mut row = |label: &str, value: &str, style: Style| {
            let label = format!("   {label:<12}");
            let avail = (width as usize).saturating_sub(label.len() + 1);
            for (i, part) in wrap(value, avail, avail).into_iter().enumerate() {
                let lead = if i == 0 {
                    Span::styled(label.clone(), t.dim())
                } else {
                    Span::raw(" ".repeat(label.len()))
                };
                lines.push(Line::from(vec![lead, Span::styled(part, style)]));
            }
        };
        row("advertised", &c.advertised, Style::default().fg(t.text));
        row("detected", &c.detected, Style::default().fg(t.text));
        if !c.note.is_empty() {
            row("why", &c.note, Style::default().fg(color));
        }
        lines.push(Line::raw(""));
    }
    lines.push(Line::styled(" Press l to edit the listing.", t.dim()));
    lines
}

fn section_lines(t: &Theme, items: &[Item], redact: bool, width: u16) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for item in items {
        match item {
            Item::Group(g) => {
                lines.push(Line::raw(""));
                lines.push(Line::styled(
                    format!(" {} {g}", if t.legacy() { ">" } else { "▸" }),
                    t.title(),
                ));
            }
            Item::Kv { key, value, indent } => {
                let pad = "  ".repeat(*indent as usize);
                let key_w = 26usize.saturating_sub(pad.len());
                let label = format!(" {pad}{key:<key_w$} ");
                let lead = label.chars().count();
                let value = shown_value(key, value, redact);
                let rows = wrap(
                    value,
                    (width as usize).saturating_sub(lead + 1),
                    (width as usize).saturating_sub(lead + 1),
                );
                for (i, row) in rows.into_iter().enumerate() {
                    let first = if i == 0 {
                        Span::styled(label.clone(), t.dim())
                    } else {
                        Span::raw(" ".repeat(lead))
                    };
                    lines.push(Line::from(vec![
                        first,
                        Span::styled(row, Style::default().fg(t.text)),
                    ]));
                }
            }
            Item::Check { level, msg } => lines.extend(check_lines(t, *level, None, msg, width)),
            Item::Text(s) => lines.push(Line::styled(s.clone(), Style::default().fg(t.dim))),
        }
    }
    lines
}

// --------------------------------------------------------------- overlays ---

fn draw_listing_form(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let Overlay::Listing(form) = &app.overlay else {
        return;
    };
    let rect = centered(area, 78, 17);
    f.render_widget(Clear, rect);
    let b = block(t, " What did the seller advertise? ").style(Style::default().bg(t.panel));
    let inner = b.inner(rect);
    f.render_widget(b, rect);

    let cursor = if t.legacy() { "_" } else { "▏" };
    let mut lines = vec![
        Line::styled(
            " Fill in what you know; leave the rest empty.",
            Style::default().fg(t.text),
        ),
        Line::raw(""),
    ];
    for (i, field) in FIELDS.iter().enumerate() {
        let active = i == form.field;
        let value = &form.draft.values[i];
        let label = Span::styled(
            format!(" {:<9}", field),
            if active {
                t.title()
            } else {
                Style::default().fg(t.text)
            },
        );
        let marker = Span::styled(if active { "> " } else { "  " }, t.accent());
        let content = if value.is_empty() && !active {
            Span::styled(EXAMPLES[i], t.dim())
        } else {
            Span::styled(
                format!("{value}{}", if active { cursor } else { "" }),
                Style::default().fg(t.text),
            )
        };
        lines.push(Line::from(vec![marker, label, content]));
        if active && value.is_empty() {
            lines.push(Line::styled(
                format!("             {}", EXAMPLES[i]),
                t.dim(),
            ));
        } else {
            lines.push(Line::raw(""));
        }
    }
    let mut keys = key_hint(t, "Tab", "next");
    keys.extend(key_hint(
        t,
        "Enter",
        if form.field + 1 == FIELDS.len() {
            "save"
        } else {
            "next"
        },
    ));
    keys.extend(key_hint(t, "Ctrl-U", "clear"));
    keys.extend(key_hint(t, "Esc", "cancel"));
    lines.push(Line::from(keys));
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let rect = centered(area, 76, 22);
    f.render_widget(Clear, rect);
    let k = |key: &str, what: &str| {
        Line::from(vec![
            Span::styled(format!("  {key:<14}"), t.accent()),
            Span::styled(what.to_string(), Style::default().fg(t.text)),
        ])
    };
    let legend = |level: Level, what: &str| {
        Line::from(vec![
            Span::styled(
                format!("  {:<8}", t.badge(level)),
                Style::default()
                    .fg(t.level_color(level))
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(what.to_string(), Style::default().fg(t.text)),
        ])
    };
    let lines = vec![
        k("Up/Down, j/k", "choose a section"),
        k("1-9", "jump to a hardware section"),
        k("PgUp/PgDn", "scroll the details (J/K one line)"),
        k("i / c", "issues / seller's listing comparison"),
        k("l", "enter or edit the seller's listing"),
        k("s", "save report (.txt + .jsonl) next to the program"),
        k("r", "hide or show serial numbers"),
        k("a", "restart with admin rights"),
        k("n", "scan again"),
        k("q", "quit (asks once if the report isn't saved)"),
        Line::raw(""),
        legend(
            Level::Fail,
            "failure: a real problem, or the machine isn't what it claims",
        ),
        legend(Level::Warn, "warning: worth asking the seller about"),
        legend(Level::Ok, "check passed"),
        legend(Level::Info, "information"),
        legend(Level::Skip, "skipped (usually needs admin rights)"),
        Line::raw(""),
        Line::styled("  Read-only: nothing on this machine is changed.", t.dim()),
        Line::styled(
            "  MachineCheck, crafted by Autmug. Any key closes this.",
            t.dim(),
        ),
    ];
    f.render_widget(
        Paragraph::new(lines).block(block(t, " Help ").style(Style::default().bg(t.panel))),
        rect,
    );
}

#[cfg(test)]
mod tests {
    //! Renders screens into an in-memory terminal so the layout can be checked
    //! as text. `MC_FIXTURE=events.jsonl cargo test snapshot -- --ignored --nocapture`
    use super::*;
    use crate::app::{App, Screen};
    use crate::facts::Facts;
    use crate::report::{Line as RLine, Report};
    use crate::theme::{Theme, Tier};
    use ratatui::{Terminal, backend::TestBackend};

    fn render(app: &mut App, w: u16, h: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| draw(f, app)).unwrap();
        let buf = term.backend().buffer();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn app_with(fixture: &str, tier: Tier) -> App {
        let mut app = App::new(Theme::new(tier), false, false);
        app.host = "box".into();
        let mut report = Report::default();
        for raw in fixture.lines() {
            if let Some(l) = RLine::parse(raw) {
                report.apply(l);
            }
            app.raw.push(raw.to_string());
        }
        app.facts = Facts::from_report(&report);
        app.report = report;
        app.exit_code = Some(2);
        app
    }

    #[test]
    fn screens_render_without_panicking() {
        for tier in [Tier::TrueColor, Tier::Legacy] {
            let mut app = app_with(crate::facts::tests::LINUX, tier);
            for (w, h) in [(80, 24), (120, 40), (60, 20)] {
                app.screen = Screen::Start;
                render(&mut app, w, h);
                app.screen = Screen::Dashboard;
                for sel in 0..app.report.sections.len() + 2 {
                    app.selected = sel;
                    render(&mut app, w, h);
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn snapshot() {
        let fixture = std::env::var("MC_FIXTURE")
            .map(|p| std::fs::read_to_string(p).unwrap())
            .unwrap_or_else(|_| crate::facts::tests::LINUX.to_string());
        let tier = if std::env::var("MC_LEGACY").is_ok() {
            Tier::Legacy
        } else {
            Tier::TrueColor
        };
        let (w, h): (u16, u16) = (
            std::env::var("MC_W")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(100),
            std::env::var("MC_H")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(38),
        );
        let mut app = app_with(&fixture, tier);
        app.screen = Screen::Start;
        println!("{}\n{}", render(&mut app, w, h), "=".repeat(w as usize));
        app.screen = Screen::Dashboard;
        for sel in std::env::var("MC_SEL").unwrap_or("0".into()).split(',') {
            app.selected = sel.parse().unwrap();
            if let Ok(l) = std::env::var("MC_LISTING") {
                for (i, v) in l.split('|').enumerate() {
                    app.listing.values[i] = v.to_string();
                }
                app.comparisons = crate::listing::compare(&app.listing, &app.facts);
            }
            println!("{}\n{}", render(&mut app, w, h), "=".repeat(w as usize));
        }
    }
}
