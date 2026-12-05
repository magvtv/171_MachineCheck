//! Colours and status markers.
//!
//! Tiffany blue on black. Warnings dull yellow, failures crimson, info blue.
//! Three tiers, picked from what the terminal supports:
//! - true colour (most modern terminals)
//! - 256 colours (e.g. macOS Terminal.app)
//! - legacy (old Windows console, Linux text console): 16 colours, and
//!   status *names* ("WARN") instead of symbols that may not render.

use ratatui::style::{Color, Modifier, Style};

use crate::listing::Verdict;
use crate::report::Level;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    TrueColor,
    Indexed,
    Legacy,
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub tier: Tier,
    pub accent: Color,
    pub ok: Color,
    pub warn: Color,
    pub fail: Color,
    pub info: Color,
    pub text: Color,
    pub dim: Color,
    pub bg: Color,
    pub panel: Color,
}

impl Theme {
    pub fn new(tier: Tier) -> Theme {
        match tier {
            Tier::TrueColor => Theme {
                tier,
                accent: Color::Rgb(10, 186, 181), // Tiffany blue #0ABAB5
                ok: Color::Rgb(10, 186, 181),
                warn: Color::Rgb(196, 166, 72), // dull yellow
                fail: Color::Rgb(220, 20, 60),  // crimson #DC143C
                info: Color::Rgb(74, 136, 230), // blue
                text: Color::Rgb(226, 230, 230),
                dim: Color::Rgb(118, 130, 130),
                bg: Color::Black,
                panel: Color::Rgb(14, 20, 20),
            },
            Tier::Indexed => Theme {
                tier,
                accent: Color::Indexed(37),
                ok: Color::Indexed(37),
                warn: Color::Indexed(143),
                fail: Color::Indexed(161),
                info: Color::Indexed(68),
                text: Color::Indexed(253),
                dim: Color::Indexed(244),
                bg: Color::Black,
                panel: Color::Indexed(233),
            },
            Tier::Legacy => Theme {
                tier,
                accent: Color::Cyan,
                ok: Color::Cyan,
                warn: Color::Yellow,
                fail: Color::Red,
                info: Color::Blue,
                text: Color::White,
                dim: Color::Gray,
                bg: Color::Black,
                panel: Color::Black,
            },
        }
    }

    /// Picks the tier from the environment; `--ascii` forces legacy.
    pub fn detect(force_legacy: bool) -> Theme {
        let var = |k: &str| std::env::var(k).unwrap_or_default().to_lowercase();
        let tier = if force_legacy || var("TERM") == "linux" {
            Tier::Legacy
        } else if cfg!(windows) {
            // Windows Terminal, VS Code and ConEmu handle colour and symbols; the old console doesn't.
            if !var("WT_SESSION").is_empty()
                || !var("TERM_PROGRAM").is_empty()
                || var("ConEmuANSI") == "on"
            {
                Tier::TrueColor
            } else {
                Tier::Legacy
            }
        } else if matches!(var("COLORTERM").as_str(), "truecolor" | "24bit") {
            Tier::TrueColor
        } else {
            Tier::Indexed
        };
        Theme::new(tier)
    }

    pub fn legacy(&self) -> bool {
        self.tier == Tier::Legacy
    }

    pub fn base(&self) -> Style {
        Style::default().fg(self.text).bg(self.bg)
    }
    pub fn dim(&self) -> Style {
        Style::default().fg(self.dim)
    }
    pub fn accent(&self) -> Style {
        Style::default().fg(self.accent)
    }
    pub fn title(&self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }

    pub fn level_color(&self, level: Level) -> Color {
        match level {
            Level::Ok => self.ok,
            Level::Warn => self.warn,
            Level::Fail => self.fail,
            Level::Info => self.info,
            Level::Skip => self.dim,
        }
    }

    /// Short marker shown before a finding: a symbol, or a name on legacy consoles.
    pub fn badge(&self, level: Level) -> &'static str {
        match (self.legacy(), level) {
            (false, Level::Ok) => "✔",
            (false, Level::Warn) => "▲",
            (false, Level::Fail) => "✖",
            (false, Level::Info) => "●",
            (false, Level::Skip) => "○",
            (true, Level::Ok) => "[OK]  ",
            (true, Level::Warn) => "[WARN]",
            (true, Level::Fail) => "[FAIL]",
            (true, Level::Info) => "[INFO]",
            (true, Level::Skip) => "[SKIP]",
        }
    }

    pub fn verdict_color(&self, v: Verdict) -> Color {
        match v {
            Verdict::Match => self.ok,
            Verdict::Likely => self.info,
            Verdict::Partial | Verdict::Unknown => self.warn,
            Verdict::Mismatch => self.fail,
        }
    }

    pub fn spinner(&self, tick: u64) -> &'static str {
        const UNICODE: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        const ASCII: [&str; 4] = ["|", "/", "-", "\\"];
        if self.legacy() {
            ASCII[(tick as usize) % 4]
        } else {
            UNICODE[(tick as usize) % 10]
        }
    }
}
