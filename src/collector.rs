//! Runs the embedded check script for this OS and streams its output.
//!
//! The scripts are compiled into the binary, so the flash drive only needs
//! the one executable. On Linux/macOS the script is passed to `bash -c`
//! directly, so no file is written. On Windows, PowerShell needs a file:
//! it goes to %TEMP% and is deleted as soon as the run ends.

use std::io::{self, BufRead, BufReader};
use std::process::{Command, Stdio};

use crate::report::Line;

#[cfg(not(windows))]
const SCRIPT: &str = include_str!("../machine-check.sh");
#[cfg(windows)]
const SCRIPT: &str = include_str!("../machine-check.ps1");

#[derive(Debug, Default, Clone, Copy)]
pub struct Options {
    pub redact: bool,
}

/// Runs the checks, calling `on_line` for every line as it arrives.
/// Returns the script's exit code (0 clean, 1 warnings, 2 failures).
pub fn run(opts: Options, mut on_line: impl FnMut(Line)) -> io::Result<i32> {
    let mut child = command(opts)?
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;

    let stdout = child.stdout.take().expect("stdout is piped");
    for raw in BufReader::new(stdout).lines() {
        if let Some(line) = Line::parse(&raw?) {
            on_line(line);
        }
    }
    let status = child.wait()?;
    cleanup();
    Ok(status.code().unwrap_or(-1))
}

#[cfg(not(windows))]
fn command(opts: Options) -> io::Result<Command> {
    let mut cmd = Command::new("bash");
    // `bash -c SCRIPT NAME ARGS...`: NAME becomes $0 inside the script.
    cmd.arg("-c").arg(SCRIPT).arg("machine-check").arg("--json");
    if opts.redact {
        cmd.arg("--redact");
    }
    Ok(cmd)
}

#[cfg(windows)]
fn script_path() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("machinecheck-{}.ps1", std::process::id()))
}

#[cfg(windows)]
fn command(opts: Options) -> io::Result<Command> {
    let path = script_path();
    std::fs::write(&path, SCRIPT)?;
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ])
    .arg(&path)
    .arg("-Json");
    if opts.redact {
        cmd.arg("-Redact");
    }
    Ok(cmd)
}

#[cfg(windows)]
fn cleanup() {
    let _ = std::fs::remove_file(script_path());
}

#[cfg(not(windows))]
fn cleanup() {}
