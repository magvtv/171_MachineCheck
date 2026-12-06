//! MachineCheck: read-only hardware check, one portable binary per OS.
//! Crafted by Autmug.

mod app;
mod art;
mod collector;
mod export;
mod facts;
mod listing;
mod report;
mod system;
mod theme;
mod ui;

use std::io::{self, IsTerminal};
use std::process::ExitCode;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};

use app::{App, Exit};
use report::{Line, Report};

const HELP: &str = "\
MachineCheck: read-only hardware check (crafted by Autmug)

Usage: machinecheck [options]

  --scan      skip the start screen and scan straight away
  --redact    hide serial numbers (screen and saved reports)
  --ascii     plain colours and status names instead of symbols (old consoles)
  --plain     no interface: print the full report as text (also used when piped)
  -h, --help  show this help
  --version   show the version

Exit code: 0 no issues, 1 warnings, 2 failures.";

struct Args {
    scan: bool,
    redact: bool,
    ascii: bool,
    plain: bool,
}

fn main() -> ExitCode {
    let mut args = Args {
        scan: false,
        redact: false,
        ascii: false,
        plain: false,
    };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--scan" => args.scan = true,
            "--redact" => args.redact = true,
            "--ascii" => args.ascii = true,
            "--plain" => args.plain = true,
            "-h" | "--help" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            "--version" => {
                println!("machinecheck {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown option: {other}\n\n{HELP}");
                return ExitCode::from(64);
            }
        }
    }
    if args.plain || !io::stdout().is_terminal() {
        return plain(&args);
    }
    interactive(&args)
}

fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(code.clamp(0, 255) as u8)
}

/// Text report on stdout, progress on stderr.
fn plain(args: &Args) -> ExitCode {
    let mut scan = match collector::Scan::start(collector::Options {
        redact: args.redact,
    }) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("could not run the checks: {e}");
            return ExitCode::from(70);
        }
    };
    let live = io::stderr().is_terminal();
    let mut report = Report::default();
    let mut shown = 0;
    while let Some(raw) = scan.next_line() {
        if let Some(line) = Line::parse(&raw) {
            report.apply(line);
        }
        if live && report.sections.len() != shown {
            shown = report.sections.len();
            eprint!("\r\x1b[2Kchecking: {}", report.sections[shown - 1].title);
        }
    }
    if live {
        eprint!("\r\x1b[2K");
    }
    let code = scan.wait();
    let facts = facts::Facts::from_report(&report);
    print!("{}", export::render_text(&report, &facts, &[], args.redact));
    exit_code(code)
}

fn interactive(args: &Args) -> ExitCode {
    let theme = theme::Theme::detect(args.ascii);
    let mut app = App::new(theme, args.redact, args.scan);
    let mut terminal = ratatui::init();
    let result = run(&mut terminal, &mut app);
    // Leaves the alternate screen: the terminal looks as it did before.
    ratatui::restore();
    if let Err(e) = result {
        eprintln!("MachineCheck stopped: {e}");
        return ExitCode::from(70);
    }

    if app.exit == Some(Exit::Elevate) {
        let mut again = vec!["--scan".to_string()];
        if app.redact {
            again.push("--redact".into());
        }
        if args.ascii {
            again.push("--ascii".into());
        }
        println!("Restarting MachineCheck with admin rights...");
        return match system::restart_elevated(&again) {
            Ok(()) => {
                println!("It continues in the new administrator window.");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("could not restart with admin rights: {e}");
                ExitCode::from(77)
            }
        };
    }
    if let Some(path) = &app.saved {
        println!("MachineCheck report saved: {}", path.display());
    }
    exit_code(app.exit_code.unwrap_or(0))
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> io::Result<()> {
    loop {
        app.tick();
        terminal.draw(|f| ui::draw(f, app))?;
        if app.exit.is_some() {
            return Ok(());
        }
        if event::poll(Duration::from_millis(80))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            app.on_key(key);
        }
    }
}
