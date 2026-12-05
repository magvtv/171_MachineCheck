//! MachineCheck: read-only hardware check, one portable binary per OS.
//!
//! Phase 1 (this file): run the embedded script and print a compact summary.
//! The terminal interface replaces this output once its design is agreed.

mod collector;
mod report;

use std::io::IsTerminal;
use std::process::ExitCode;

use report::{Level, Report};

fn main() -> ExitCode {
    let mut opts = collector::Options::default();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--redact" => opts.redact = true,
            "-h" | "--help" => {
                println!(
                    "machinecheck {}\n\nUsage: machinecheck [--redact]",
                    env!("CARGO_PKG_VERSION")
                );
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown option: {other}");
                return ExitCode::from(64);
            }
        }
    }

    let mut report = Report::default();
    let live = std::io::stderr().is_terminal();
    let mut shown = 0;
    let result = collector::run(opts, |line| {
        report.apply(line);
        if live && report.sections.len() != shown {
            shown = report.sections.len();
            eprint!("\r\x1b[2Kchecking: {}", report.sections[shown - 1].title);
        }
    });
    if live {
        eprint!("\r\x1b[2K");
    }
    let code = match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("could not run the checks: {e}");
            return ExitCode::from(70);
        }
    };

    if let Some(meta) = &report.meta {
        println!(
            "{} · {} · machine-check {}{}",
            meta.host,
            meta.os,
            meta.version,
            if meta.elevated {
                ""
            } else {
                " · not elevated, some checks skipped"
            }
        );
    }
    for section in &report.sections {
        println!("  {} {}", icon(section.status()), section.title);
    }
    if let Some(s) = report.summary {
        println!(
            "\n  {} ok · {} warning(s) · {} failure(s)",
            s.ok, s.warn, s.fail
        );
    }
    for (level, section, msg) in report.issues() {
        println!("  {} [{section}] {msg}", icon(level));
    }
    ExitCode::from(code.clamp(0, 255) as u8)
}

fn icon(level: Level) -> &'static str {
    match level {
        Level::Fail => "✖",
        Level::Warn => "!",
        Level::Ok => "✔",
        Level::Info | Level::Skip => "·",
    }
}
