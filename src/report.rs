//! The report model, built from the event stream the check scripts print
//! with `--json` / `-Json`: one JSON object per line, plus occasional plain
//! text lines (tables such as `df` or `lspci`) that belong to the current section.

use serde::Deserialize;

/// Severity of a single finding. Ordered so that `max()` gives the worst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Skip,
    Info,
    Ok,
    Warn,
    Fail,
}

/// One line of script output, as emitted.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Start {
        version: String,
        os: String,
        host: String,
        time: String,
        root: bool,
        #[serde(default)]
        redacted: bool,
    },
    Section {
        title: String,
    },
    Group {
        title: String,
    },
    Kv {
        key: String,
        value: String,
        #[serde(default)]
        indent: u8,
    },
    Check {
        level: Level,
        msg: String,
    },
    Summary {
        ok: u32,
        warn: u32,
        fail: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Event(Event),
    Text(String),
}

impl Line {
    /// Parses one output line. Anything that isn't a known JSON event is kept as text.
    pub fn parse(raw: &str) -> Option<Line> {
        let trimmed = raw.trim_end_matches(['\r', '\n']);
        if trimmed.trim().is_empty() {
            return None;
        }
        if trimmed.starts_with('{')
            && let Ok(event) = serde_json::from_str::<Event>(trimmed)
        {
            return Some(Line::Event(event));
        }
        Some(Line::Text(trimmed.to_string()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Group(String),
    Kv {
        key: String,
        value: String,
        indent: u8,
    },
    Check {
        level: Level,
        msg: String,
    },
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub title: String,
    pub items: Vec<Item>,
}

impl Section {
    /// Worst verdict in the section; `Info` when it has no verdicts at all.
    pub fn status(&self) -> Level {
        self.checks()
            .map(|(level, _)| level)
            .filter(|l| matches!(l, Level::Ok | Level::Warn | Level::Fail))
            .max()
            .unwrap_or(Level::Info)
    }

    pub fn checks(&self) -> impl Iterator<Item = (Level, &str)> {
        self.items.iter().filter_map(|i| match i {
            Item::Check { level, msg } => Some((*level, msg.as_str())),
            _ => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub version: String,
    pub os: String,
    pub host: String,
    pub time: String,
    pub elevated: bool,
    pub redacted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub ok: u32,
    pub warn: u32,
    pub fail: u32,
}

/// Built up line by line, so a UI can show sections as they finish.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Report {
    pub meta: Option<Meta>,
    /// Items printed before the first section (e.g. "not running as root").
    pub preamble: Vec<Item>,
    pub sections: Vec<Section>,
    pub summary: Option<Summary>,
}

impl Report {
    #[cfg(test)]
    pub fn from_output(output: &str) -> Report {
        let mut report = Report::default();
        output
            .lines()
            .filter_map(Line::parse)
            .for_each(|l| report.apply(l));
        report
    }

    pub fn apply(&mut self, line: Line) {
        let item = match line {
            Line::Text(t) => Item::Text(t),
            Line::Event(event) => match event {
                Event::Start {
                    version,
                    os,
                    host,
                    time,
                    root,
                    redacted,
                } => {
                    self.meta = Some(Meta {
                        version,
                        os,
                        host,
                        time,
                        elevated: root,
                        redacted,
                    });
                    return;
                }
                Event::Section { title } => {
                    self.sections.push(Section {
                        title,
                        items: Vec::new(),
                    });
                    return;
                }
                Event::Summary { ok, warn, fail } => {
                    self.summary = Some(Summary { ok, warn, fail });
                    return;
                }
                Event::Group { title } => Item::Group(title),
                Event::Kv { key, value, indent } => Item::Kv { key, value, indent },
                Event::Check { level, msg } => Item::Check { level, msg },
            },
        };
        match self.sections.last_mut() {
            Some(section) => section.items.push(item),
            None => self.preamble.push(item),
        }
    }

    /// Every warning and failure, worst first, with the section it came from.
    pub fn issues(&self) -> Vec<(Level, &str, &str)> {
        let mut out: Vec<_> = self
            .sections
            .iter()
            .flat_map(|s| s.checks().map(move |(l, m)| (l, s.title.as_str(), m)))
            .filter(|(l, _, _)| matches!(l, Level::Warn | Level::Fail))
            .collect();
        out.sort_by_key(|(level, _, _)| std::cmp::Reverse(*level));
        out
    }
}

/// The value to display for a key/value pair: serial numbers are hidden when
/// `redact` is on.
pub fn shown_value<'a>(key: &str, value: &'a str, redact: bool) -> &'a str {
    if redact && key.to_lowercase().contains("serial") && !value.starts_with('(') {
        "[redacted]"
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"type":"start","tool":"machine-check","version":"0.2.0-dev","os":"Linux","host":"box","time":"2026-12-06T00:00:00+0300","root":false,"redacted":true}
{"type":"check","level":"info","msg":"Not running as root"}
{"type":"section","title":"Storage"}
{"type":"group","title":"/dev/sda"}
{"type":"kv","key":"Model","value":"M.2 512G","indent":1}
{"type":"check","level":"warn","msg":"generic drive"}
{"type":"check","level":"ok","msg":"SMART PASSED"}

  Mounted filesystems:
{"type":"section","title":"Disk error history"}
{"type":"check","level":"fail","msg":"the drive stopped responding 53 times"}
{"type":"section","title":"Operating system"}
{"type":"kv","key":"Kernel","value":"7.0.0","indent":0}
{"type":"summary","ok":1,"warn":1,"fail":1}
"#;

    #[test]
    fn builds_sections_and_meta() {
        let r = Report::from_output(SAMPLE);
        let meta = r.meta.as_ref().unwrap();
        assert_eq!(meta.os, "Linux");
        assert!(!meta.elevated && meta.redacted);
        assert_eq!(r.preamble.len(), 1);
        assert_eq!(r.sections.len(), 3);
        assert_eq!(r.sections[0].items.len(), 5); // group, kv, 2 checks, text
        assert!(matches!(&r.sections[0].items[4], Item::Text(t) if t.contains("Mounted")));
        assert_eq!(
            r.summary,
            Some(Summary {
                ok: 1,
                warn: 1,
                fail: 1
            })
        );
    }

    #[test]
    fn section_status_is_worst_verdict() {
        let r = Report::from_output(SAMPLE);
        assert_eq!(r.sections[0].status(), Level::Warn);
        assert_eq!(r.sections[1].status(), Level::Fail);
        assert_eq!(r.sections[2].status(), Level::Info);
    }

    #[test]
    fn issues_are_worst_first() {
        let r = Report::from_output(SAMPLE);
        let issues = r.issues();
        assert_eq!(issues.len(), 2);
        assert_eq!(
            issues[0],
            (
                Level::Fail,
                "Disk error history",
                "the drive stopped responding 53 times"
            )
        );
        assert_eq!(issues[1].0, Level::Warn);
    }

    #[test]
    fn unknown_json_and_crlf_are_handled() {
        assert_eq!(
            Line::parse("{\"type\":\"future\"}"),
            Some(Line::Text("{\"type\":\"future\"}".into()))
        );
        assert!(matches!(
            Line::parse("{\"type\":\"section\",\"title\":\"CPU\"}\r\n"),
            Some(Line::Event(Event::Section { .. }))
        ));
        assert_eq!(Line::parse("   \r\n"), None);
    }
}
