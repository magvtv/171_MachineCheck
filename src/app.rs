//! Application state and keyboard handling. Drawing lives in `ui.rs`.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::collector::{Options, Scan};
use crate::export;
use crate::facts::Facts;
use crate::listing::{self, Comparison, Listing};
use crate::report::{Level, Line, Report};
use crate::system;
use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Start,
    Scan,
    Dashboard,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListingForm {
    pub draft: Listing,
    pub field: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Overlay {
    None,
    Listing(ListingForm),
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Quit,
    Elevate,
}

/// What the dashboard's left-hand menu points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Issues,
    Listing,
    Section(usize),
}

pub struct App {
    pub theme: Theme,
    pub screen: Screen,
    pub overlay: Overlay,
    pub redact: bool,
    pub elevated: bool,
    pub host: String,
    pub report: Report,
    pub raw: Vec<String>,
    pub facts: Facts,
    pub listing: Listing,
    pub comparisons: Vec<Comparison>,
    pub scan: Option<Scan>,
    pub exit_code: Option<i32>,
    pub selected: usize,
    pub scroll: u16,
    pub status: Option<(Level, String)>,
    pub tick: u64,
    pub saved: Option<PathBuf>,
    quit_armed: bool,
    pub exit: Option<Exit>,
}

impl App {
    pub fn new(theme: Theme, redact: bool, autoscan: bool) -> App {
        let mut app = App {
            theme,
            screen: Screen::Start,
            overlay: Overlay::None,
            redact,
            elevated: system::is_elevated(),
            host: system::hostname(),
            report: Report::default(),
            raw: Vec::new(),
            facts: Facts::default(),
            listing: Listing::default(),
            comparisons: Vec::new(),
            scan: None,
            exit_code: None,
            selected: 0,
            scroll: 0,
            status: None,
            tick: 0,
            saved: None,
            quit_armed: false,
            exit: None,
        };
        if autoscan {
            app.start_scan();
        }
        app
    }

    pub fn pane(&self) -> Pane {
        match self.selected {
            0 => Pane::Issues,
            1 => Pane::Listing,
            n => Pane::Section(n - 2),
        }
    }

    fn menu_len(&self) -> usize {
        2 + self.report.sections.len()
    }

    fn start_scan(&mut self) {
        self.report = Report::default();
        self.raw.clear();
        self.saved = None;
        self.exit_code = None;
        match Scan::start(Options {
            redact: self.redact,
        }) {
            Ok(scan) => {
                self.scan = Some(scan);
                self.screen = Screen::Scan;
                self.status = None;
            }
            Err(e) => self.status = Some((Level::Fail, format!("could not start the checks: {e}"))),
        }
    }

    /// Called every frame: advances the spinner and collects scan output.
    pub fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let Some(scan) = self.scan.as_mut() else {
            return;
        };
        let (lines, exit) = scan.poll();
        for raw in lines {
            if let Some(line) = Line::parse(&raw) {
                self.report.apply(line);
            }
            self.raw.push(raw);
        }
        if let Some(code) = exit {
            self.scan = None;
            self.exit_code = Some(code);
            self.facts = Facts::from_report(&self.report);
            self.comparisons = listing::compare(&self.listing, &self.facts);
            self.screen = Screen::Dashboard;
            self.selected = if self.listing.is_empty() { 0 } else { 1 };
            self.scroll = 0;
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.exit = Some(Exit::Quit);
            return;
        }
        match &mut self.overlay {
            Overlay::Help => {
                self.overlay = Overlay::None;
                return;
            }
            Overlay::Listing(_) => {
                self.listing_key(key);
                return;
            }
            Overlay::None => {}
        }
        if key.code != KeyCode::Char('q') {
            self.quit_armed = false;
        }
        match self.screen {
            Screen::Start => self.start_key(key),
            Screen::Scan => {
                if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                    self.scan = None; // dropping the scan stops the script
                    self.screen = Screen::Start;
                    self.status = Some((Level::Info, "scan cancelled".into()));
                }
            }
            Screen::Dashboard => self.dashboard_key(key),
        }
    }

    fn start_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter | KeyCode::Char(' ') => self.start_scan(),
            KeyCode::Char('a') if !self.elevated => self.exit = Some(Exit::Elevate),
            KeyCode::Char('l') => self.open_listing(),
            KeyCode::Char('r') => self.toggle_redact(),
            KeyCode::Char('?') => self.overlay = Overlay::Help,
            KeyCode::Char('q') | KeyCode::Esc => self.exit = Some(Exit::Quit),
            _ => {}
        }
    }

    fn dashboard_key(&mut self, key: KeyEvent) {
        let last = self.menu_len() - 1;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.select(self.selected.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => self.select((self.selected + 1).min(last)),
            KeyCode::Home => self.select(0),
            KeyCode::End => self.select(last),
            KeyCode::Char(c @ '1'..='9') => self.select((c as usize - '1' as usize + 2).min(last)),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll = self.scroll.saturating_add(10),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
            KeyCode::Char('J') => self.scroll = self.scroll.saturating_add(1),
            KeyCode::Char('K') => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Char('i') => self.select(0),
            KeyCode::Char('c') => self.select(1),
            KeyCode::Char('l') => self.open_listing(),
            KeyCode::Char('s') => self.save(),
            KeyCode::Char('r') => self.toggle_redact(),
            KeyCode::Char('n') => self.start_scan(),
            KeyCode::Char('a') if !self.elevated => self.exit = Some(Exit::Elevate),
            KeyCode::Char('?') => self.overlay = Overlay::Help,
            KeyCode::Char('q') | KeyCode::Esc => {
                if self.saved.is_some() || self.quit_armed {
                    self.exit = Some(Exit::Quit);
                } else {
                    self.quit_armed = true;
                    self.status = Some((
                        Level::Warn,
                        "report not saved: press s to save it, or q again to quit".into(),
                    ));
                }
            }
            _ => {}
        }
    }

    fn select(&mut self, index: usize) {
        if index != self.selected {
            self.selected = index;
            self.scroll = 0;
        }
    }

    fn toggle_redact(&mut self) {
        self.redact = !self.redact;
        self.status = Some((
            Level::Info,
            if self.redact {
                "serial numbers hidden (screen and saved reports)".into()
            } else {
                "serial numbers shown".into()
            },
        ));
    }

    fn open_listing(&mut self) {
        self.overlay = Overlay::Listing(ListingForm {
            draft: self.listing.clone(),
            field: 0,
        });
    }

    fn listing_key(&mut self, key: KeyEvent) {
        let Overlay::Listing(form) = &mut self.overlay else {
            return;
        };
        let n = listing::FIELDS.len();
        let value = &mut form.draft.values[form.field];
        match key.code {
            KeyCode::Esc => {
                self.overlay = Overlay::None;
            }
            KeyCode::Tab | KeyCode::Down => form.field = (form.field + 1) % n,
            KeyCode::BackTab | KeyCode::Up => form.field = (form.field + n - 1) % n,
            KeyCode::Enter if form.field + 1 < n => form.field += 1,
            KeyCode::Enter => {
                self.listing = form.draft.clone();
                self.overlay = Overlay::None;
                self.comparisons = listing::compare(&self.listing, &self.facts);
                self.status = Some((
                    Level::Info,
                    format!("listing saved ({} of {} fields)", self.listing.filled(), n),
                ));
                if self.screen == Screen::Dashboard {
                    self.select(1);
                }
            }
            KeyCode::Backspace => {
                value.pop();
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => value.clear(),
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL) && value.chars().count() < 80 =>
            {
                value.push(c)
            }
            _ => {}
        }
    }

    fn save(&mut self) {
        let text = export::render_text(&self.report, &self.facts, &self.comparisons, self.redact);
        match export::save(
            &system::report_dir(),
            &self.report,
            &self.raw,
            &text,
            self.redact,
        ) {
            Ok(path) => {
                self.status = Some((Level::Ok, format!("saved {} (+ .jsonl)", path.display())));
                self.saved = Some(path);
            }
            Err(e) => {
                self.status = Some((
                    Level::Fail,
                    format!("could not save next to the program: {e}"),
                ))
            }
        }
    }
}
