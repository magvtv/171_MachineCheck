//! Runs the embedded check script for this OS and streams its output.
//!
//! The scripts are compiled into the binary, so the flash drive only needs
//! the one executable. On Linux/macOS the script is passed to `bash -c`
//! directly, so no file is written. On Windows, PowerShell needs a file:
//! it goes to %TEMP% and is deleted as soon as the run ends.

use std::io::{self, BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

#[cfg(not(windows))]
const SCRIPT: &str = include_str!("../machine-check.sh");
#[cfg(windows)]
const SCRIPT: &str = include_str!("../machine-check.ps1");

#[derive(Debug, Default, Clone, Copy)]
pub struct Options {
    pub redact: bool,
}

/// A running scan. Lines arrive on a background thread, so the UI never blocks.
pub struct Scan {
    child: Child,
    lines: Receiver<String>,
    exit: Option<i32>,
}

impl Scan {
    pub fn start(opts: Options) -> io::Result<Scan> {
        let mut cmd = command(opts)?;
        // The scripts can't see where the app lives (they run from memory or
        // %TEMP%), so tell them, to recognise the stick or card we run from.
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        {
            cmd.env("MC_RUN_FROM", dir);
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdout = child.stdout.take().expect("stdout is piped");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            // Read raw bytes: a device name in a non-UTF-8 code page (common on
            // Windows) must not end the report early, so decode lossily.
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match reader.read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buf)
                            .trim_end_matches(['\r', '\n'])
                            .to_string();
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Ok(Scan {
            child,
            lines: rx,
            exit: None,
        })
    }

    /// New lines since the last call, and the exit code once the script has finished.
    pub fn poll(&mut self) -> (Vec<String>, Option<i32>) {
        let mut out = Vec::new();
        loop {
            match self.lines.try_recv() {
                Ok(line) => out.push(line),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if self.exit.is_none() {
                        let code = self
                            .child
                            .wait()
                            .map(|s| s.code().unwrap_or(-1))
                            .unwrap_or(-1);
                        cleanup();
                        self.exit = Some(code);
                    }
                    break;
                }
            }
        }
        (out, self.exit)
    }

    /// Blocks until the next line; `None` when the script has finished.
    pub fn next_line(&mut self) -> Option<String> {
        self.lines.recv().ok()
    }

    pub fn wait(mut self) -> i32 {
        while self.next_line().is_some() {}
        self.poll().1.unwrap_or(-1)
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        if self.exit.is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
            cleanup();
        }
    }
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
