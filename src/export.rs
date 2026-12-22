//! Saving a report: a readable text file and the raw JSON events, side by side.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::facts::Facts;
use crate::listing::Comparison;
use crate::report::{Item, Level, Report, shown_value};

fn badge(level: Level) -> &'static str {
    match level {
        Level::Ok => "[OK]  ",
        Level::Warn => "[WARN]",
        Level::Fail => "[FAIL]",
        Level::Info => "[INFO]",
        Level::Skip => "[SKIP]",
    }
}

pub fn render_text(
    report: &Report,
    facts: &Facts,
    comparisons: &[Comparison],
    redact: bool,
) -> String {
    let mut out = String::new();
    if let Some(m) = &report.meta {
        let _ = writeln!(
            out,
            "MachineCheck report: {} ({}), {}",
            m.host, m.os, m.time
        );
        let _ = writeln!(
            out,
            "machine-check {}, {}",
            m.version,
            if m.elevated {
                "run as admin"
            } else {
                "NOT run as admin: some checks skipped"
            }
        );
    }
    let _ = writeln!(out, "Crafted by Autmug\n");

    let _ = writeln!(out, "== At a glance ==");
    let model = [facts.manufacturer.as_deref(), facts.model.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let _ = writeln!(
        out,
        "  Model     {model}{}",
        facts
            .model_code
            .as_ref()
            .map(|c| format!(" ({c})"))
            .unwrap_or_default()
    );
    let _ = writeln!(
        out,
        "  Serial    {}",
        shown_value(
            "Serial number",
            facts.serial.as_deref().unwrap_or("(unknown)"),
            redact
        )
    );
    let _ = writeln!(
        out,
        "  CPU       {}",
        facts.cpu.as_deref().unwrap_or("(unknown)")
    );
    let ram = match (facts.ram_installed_gb, facts.ram_usable.as_deref()) {
        (Some(gb), Some(u)) => format!("{gb} GB installed, {u} usable"),
        (None, Some(u)) => format!("{u} usable (module details need admin)"),
        (Some(gb), None) => format!("{gb} GB installed"),
        (None, None) => "(unknown)".into(),
    };
    let _ = writeln!(out, "  RAM       {ram}");
    for d in facts.internal_disks() {
        let _ = writeln!(
            out,
            "  Drive     {} {} {}{}",
            d.name,
            d.size.as_deref().unwrap_or("?"),
            d.kind_label(),
            d.hours
                .map(|h| format!(", {h} power-on hours"))
                .unwrap_or_default()
                + &d.cycles
                    .map(|c| format!(", {c} power cycles"))
                    .unwrap_or_default()
        );
    }
    for d in facts.disks.iter().filter(|d| d.is_external()) {
        let _ = writeln!(
            out,
            "  Removable {} {} (not part of the machine)",
            d.name,
            d.size.as_deref().unwrap_or("?"),
        );
    }
    if facts.battery_health.is_some() || facts.battery_cycles.is_some() {
        let _ = writeln!(
            out,
            "  Battery   {} health, {} cycles",
            facts.battery_health.as_deref().unwrap_or("?"),
            facts.battery_cycles.as_deref().unwrap_or("?")
        );
    }
    if let Some(w) = &facts.warranty {
        let _ = writeln!(out, "  Warranty  {w}");
    }

    if !comparisons.is_empty() {
        let _ = writeln!(out, "\n== Seller's listing vs. this machine ==");
        for c in comparisons {
            let _ = writeln!(
                out,
                "  [{:<8}] {:<8} advertised: {}",
                c.verdict.label(),
                c.field,
                c.advertised
            );
            let _ = writeln!(out, "  {:>10} {:<8} detected:   {}", "", "", c.detected);
            if !c.note.is_empty() {
                let _ = writeln!(out, "  {:>10} {:<8} {}", "", "", c.note);
            }
        }
    }

    for item in &report.preamble {
        write_item(&mut out, item, redact);
    }
    for s in &report.sections {
        let _ = writeln!(out, "\n== {} ==", s.title);
        for item in &s.items {
            write_item(&mut out, item, redact);
        }
    }
    if let Some(s) = report.summary {
        let _ = writeln!(
            out,
            "\n== Summary ==\n  {} ok, {} warning(s), {} failure(s)",
            s.ok, s.warn, s.fail
        );
        for (level, section, msg) in report.issues() {
            let _ = writeln!(out, "  {} [{section}] {msg}", badge(level));
        }
    }
    out
}

fn write_item(out: &mut String, item: &Item, redact: bool) {
    let _ = match item {
        Item::Group(t) => writeln!(out, "\n  {t}"),
        Item::Kv { key, value, indent } => {
            let pad = "  ".repeat(*indent as usize);
            writeln!(
                out,
                "  {pad}{:<width$} {}",
                format!("{key}:"),
                shown_value(key, value, redact),
                width = 26 - pad.len()
            )
        }
        Item::Check { level, msg } => writeln!(out, "  {} {msg}", badge(*level)),
        Item::Text(t) => writeln!(out, "{t}"),
    };
}

/// Writes `<host>-<date>.txt` and `.jsonl` into `dir`. Serial numbers are
/// removed from both when `redact` is on.
pub fn save(
    dir: &Path,
    report: &Report,
    raw: &[String],
    text: &str,
    redact: bool,
) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let host = report
        .meta
        .as_ref()
        .map(|m| m.host.as_str())
        .unwrap_or("machine");
    let stamp: String = report
        .meta
        .as_ref()
        .map(|m| {
            m.time
                .chars()
                .take(19)
                .filter(|c| c.is_ascii_digit())
                .collect()
        })
        .unwrap_or_else(|| "report".into());
    let base = dir.join(format!("{}-{}", sanitize(host), stamp));
    let txt = base.with_extension("txt");
    fs::write(&txt, text)?;
    let jsonl: Vec<String> = raw
        .iter()
        .map(|l| {
            if redact {
                redact_json_line(l)
            } else {
                l.clone()
            }
        })
        .collect();
    fs::write(base.with_extension("jsonl"), jsonl.join("\n") + "\n")?;
    Ok(txt)
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn redact_json_line(line: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(line) {
        Ok(mut v)
            if v["type"] == "kv"
                && v["key"]
                    .as_str()
                    .is_some_and(|k| k.to_lowercase().contains("serial")) =>
        {
            v["value"] = "[redacted]".into();
            v.to_string()
        }
        _ => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_serials_in_json() {
        let l = r#"{"type":"kv","key":"Serial number","value":"PF1ABC","indent":0}"#;
        assert!(redact_json_line(l).contains("[redacted]"));
        let m = r#"{"type":"kv","key":"Model","value":"X390","indent":0}"#;
        assert_eq!(redact_json_line(m), m);
    }

    #[test]
    fn removable_drives_listed_apart() {
        let report = Report::from_output(crate::facts::tests::LINUX);
        let facts = Facts::from_report(&report);
        let text = render_text(&report, &facts, &[], false);
        assert!(text.contains("  Drive     /dev/sda 476.9G"), "{text}");
        assert!(
            text.contains("  Removable /dev/mmcblk0 29.7G (not part of the machine)"),
            "{text}"
        );
        assert!(!text.contains("Drive     /dev/mmcblk0"), "{text}");
    }
}
