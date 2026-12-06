//! Small OS helpers: admin rights, host name, and where reports are saved.

use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Root on Linux/macOS, Administrator on Windows.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        // `net session` only succeeds in an elevated process.
        Command::new("net")
            .arg("session")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        Command::new("id")
            .arg("-u")
            .stderr(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim() == "0")
            .unwrap_or(false)
    }
}

pub fn hostname() -> String {
    for var in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(h) = std::env::var(var)
            && !h.is_empty()
        {
            return h;
        }
    }
    Command::new("hostname")
        .output()
        .ok()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .split('.')
                .next()
                .unwrap_or("")
                .to_string()
        })
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "this machine".into())
}

pub fn os_name() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        other => other,
    }
}

/// Reports go next to the executable, i.e. onto the USB stick it runs from.
pub fn report_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("reports")
}

/// Starts this program again with admin rights. On Linux/macOS this replaces
/// the current process (via sudo) and only returns on failure. On Windows it
/// opens a new elevated window (UAC prompt); the caller should then exit.
pub fn restart_elevated(args: &[String]) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        Err(Command::new("sudo").arg(exe).args(args).exec())
    }
    #[cfg(windows)]
    {
        let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
        let arg_list = if args.is_empty() {
            String::new()
        } else {
            format!(
                " -ArgumentList {}",
                args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(",")
            )
        };
        let status = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command"])
            .arg(format!(
                "Start-Process -FilePath {}{} -Verb RunAs",
                quote(&exe.to_string_lossy()),
                arg_list
            ))
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other("elevation was cancelled"))
        }
    }
}
