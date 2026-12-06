//! "Compare with the listing": what the seller advertised vs. what the
//! machine reports. Matching is by words, so "ThinkPad X390 Yoga",
//! "i7-8665U", "512GB NVMe SSD" or "RTX 3060" all work as typed.

use crate::facts::{Disk, Facts, first_number, parse_size};

pub const FIELDS: [&str; 5] = ["Model", "CPU", "RAM", "Storage", "GPU"];
pub const EXAMPLES: [&str; 5] = [
    "e.g. ThinkPad X390 Yoga",
    "e.g. Core i7-8665U",
    "e.g. 16GB DDR4",
    "e.g. 512GB NVMe SSD  (use + for two drives)",
    "e.g. RTX 3060",
];

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Listing {
    pub values: [String; 5],
}

impl Listing {
    pub fn is_empty(&self) -> bool {
        self.values.iter().all(|v| v.trim().is_empty())
    }
    pub fn filled(&self) -> usize {
        self.values.iter().filter(|v| !v.trim().is_empty()).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Match,
    /// Consistent, but couldn't be confirmed exactly (e.g. RAM without admin rights).
    Likely,
    /// Some words confirmed, some not found.
    Partial,
    Mismatch,
    /// The machine didn't report this value.
    Unknown,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Match => "MATCH",
            Verdict::Likely => "LIKELY",
            Verdict::Partial => "PARTIAL",
            Verdict::Mismatch => "MISMATCH",
            Verdict::Unknown => "UNKNOWN",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    pub field: &'static str,
    pub advertised: String,
    pub detected: String,
    pub verdict: Verdict,
    pub note: String,
}

pub fn compare(listing: &Listing, facts: &Facts) -> Vec<Comparison> {
    FIELDS
        .iter()
        .zip(&listing.values)
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(field, adv)| {
            let adv = adv.trim();
            let (detected, verdict, note) = match *field {
                "Model" => words_vs(
                    adv,
                    &model_text(facts),
                    &facts.identity_text,
                    &["laptop", "notebook", "pc", "computer"],
                ),
                "CPU" => words_vs(
                    adv,
                    facts.cpu.as_deref().unwrap_or(""),
                    facts.cpu.as_deref().unwrap_or(""),
                    &["processor", "cpu", "intel", "amd", "core", "ghz"],
                ),
                "RAM" => ram(adv, facts),
                "Storage" => storage(adv, facts),
                _ => {
                    let gpus = facts.gpus.join(" / ");
                    words_vs(
                        adv,
                        &gpus,
                        &gpus,
                        &[
                            "graphics",
                            "gpu",
                            "laptop",
                            "dedicated",
                            "integrated",
                            "card",
                            "with",
                        ],
                    )
                }
            };
            Comparison {
                field,
                advertised: adv.to_string(),
                detected,
                verdict,
                note,
            }
        })
        .collect()
}

fn model_text(f: &Facts) -> String {
    let mut s = [f.manufacturer.as_deref(), f.model.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(code) = &f.model_code {
        s.push_str(&format!(" ({code})"));
    }
    s
}

fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty() && *t != "r" && *t != "tm")
        .map(str::to_string)
        .collect()
}

/// A word like "8th" or "12th" (a generation), which the hardware never reports.
fn is_generation(t: &str) -> bool {
    let digits = t.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let suffix = &t[digits.len()..];
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit())
        && ["st", "nd", "rd", "th"].contains(&suffix)
}

/// Every advertised word must appear in `haystack`. A missing word containing
/// a digit (a model number) is a mismatch; a missing plain word is partial.
fn words_vs(adv: &str, shown: &str, haystack: &str, ignore: &[&str]) -> (String, Verdict, String) {
    if haystack.trim().is_empty() {
        return (
            "(not reported)".into(),
            Verdict::Unknown,
            "the machine didn't report this; check it manually".into(),
        );
    }
    let have = tokens(haystack);
    let mut skipped = Vec::new();
    let mut missing = Vec::new();
    for t in tokens(adv) {
        if ignore.contains(&t.as_str()) || t == "gen" || is_generation(&t) {
            skipped.push(t);
        } else if !have.contains(&t) {
            missing.push(t);
        }
    }
    let skipped_note = if skipped.iter().any(|t| t == "gen" || is_generation(t)) {
        " (generation isn't reported by the hardware, not checked)"
    } else {
        ""
    };
    let shown = shown.to_string();
    if missing.is_empty() {
        (
            shown,
            Verdict::Match,
            format!("all advertised words found{skipped_note}"),
        )
    } else if missing
        .iter()
        .any(|t| t.chars().any(|c| c.is_ascii_digit()))
    {
        (
            shown,
            Verdict::Mismatch,
            format!("not found: {}{skipped_note}", missing.join(", ")),
        )
    } else {
        (
            shown,
            Verdict::Partial,
            format!("not found: {}{skipped_note}", missing.join(", ")),
        )
    }
}

fn ram(adv: &str, f: &Facts) -> (String, Verdict, String) {
    let Some(mut want) = first_number(adv) else {
        return (
            "".into(),
            Verdict::Unknown,
            "no size found in the listing text".into(),
        );
    };
    if adv.to_lowercase().contains("tb") {
        want *= 1024.0;
    }
    // Memory type ("DDR4", "LPDDR5") if the listing names one.
    let adv_type = tokens(adv).into_iter().find(|t| t.contains("ddr"));
    let mem = f.memory_text.to_lowercase();
    let type_note = match &adv_type {
        Some(t) if tokens(&mem).contains(t) => format!(", {} confirmed", t.to_uppercase()),
        Some(t) if mem.contains("ddr") => {
            return (
                f.ram_installed_gb
                    .map(|g| format!("{g} GB"))
                    .unwrap_or_default(),
                Verdict::Mismatch,
                format!(
                    "advertised {}, modules report a different type",
                    t.to_uppercase()
                ),
            );
        }
        Some(t) => format!(
            ", {} not checked (module details need admin)",
            t.to_uppercase()
        ),
        None => String::new(),
    };

    if let Some(have) = f.ram_installed_gb {
        let detected = format!("{have} GB installed");
        return if (have - want).abs() < 0.5 {
            (
                detected,
                Verdict::Match,
                format!("installed memory matches{type_note}"),
            )
        } else {
            (
                detected,
                Verdict::Mismatch,
                format!("advertised {want} GB, firmware reports {have} GB"),
            )
        };
    }
    if let Some(usable) = f.ram_usable_gib {
        let detected = format!("{usable} GiB usable");
        // Firmware and integrated graphics keep some memory back, so usable is a bit under installed.
        return if usable <= want && usable >= want * 0.8 {
            (
                detected,
                Verdict::Likely,
                format!("consistent with {want} GB; run as admin to read the modules{type_note}"),
            )
        } else {
            (
                detected,
                Verdict::Mismatch,
                format!("{usable} GiB usable doesn't fit {want} GB installed"),
            )
        };
    }
    ("(not reported)".into(), Verdict::Unknown, String::new())
}

/// Each "+"-separated item ("512GB SSD + 1TB HDD") must match a different drive.
fn storage(adv: &str, f: &Facts) -> (String, Verdict, String) {
    let disks: Vec<&Disk> = f.internal_disks().collect();
    let detected = disks
        .iter()
        .map(|d| format!("{} {}", d.size.as_deref().unwrap_or("?"), d.kind_label()))
        .collect::<Vec<_>>()
        .join(" + ");
    if disks.is_empty() {
        return (
            "(no drives reported)".into(),
            Verdict::Unknown,
            String::new(),
        );
    }
    let mut used = vec![false; disks.len()];
    let mut notes = Vec::new();
    let mut verdict = Verdict::Match;
    for part in adv
        .split(['+', ',', '&'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        // A bare number ("512") means GB.
        let Some(bytes) =
            parse_size(part, "decimal").or_else(|| first_number(part).map(|n| n * 1e9))
        else {
            notes.push(format!("\"{part}\": no size found"));
            verdict = verdict.max_with(Verdict::Partial);
            continue;
        };
        let words = tokens(part);
        let found = disks.iter().enumerate().find(|(i, d)| {
            !used[*i]
                && d.size_bytes
                    .is_some_and(|b| (b - bytes).abs() / bytes <= 0.05)
        });
        let Some((i, d)) = found else {
            notes.push(format!("no {} drive found", human_gb(bytes)));
            verdict = Verdict::Mismatch;
            continue;
        };
        used[i] = true;
        let kind_ok = if words.iter().any(|w| w == "nvme") {
            d.is_nvme()
                .then_some("NVMe")
                .ok_or_else(|| format!("advertised NVMe, {} is {}", d.name, d.kind_label()))
        } else if words.iter().any(|w| w == "ssd") {
            d.is_ssd()
                .then_some("SSD")
                .ok_or_else(|| format!("advertised SSD, {} is {}", d.name, d.kind_label()))
        } else if words.iter().any(|w| w == "hdd") {
            d.is_hdd()
                .then_some("HDD")
                .ok_or_else(|| format!("advertised HDD, {} is {}", d.name, d.kind_label()))
        } else {
            Ok("")
        };
        match kind_ok {
            Ok(k) => notes.push(format!(
                "{} {k} = {} ({})",
                human_gb(bytes),
                d.name,
                d.size.as_deref().unwrap_or("?")
            )),
            Err(e) => {
                notes.push(e);
                verdict = Verdict::Mismatch;
            }
        }
    }
    (detected, verdict, notes.join("; "))
}

fn human_gb(bytes: f64) -> String {
    if bytes >= 1e12 {
        format!("{:.1} TB", bytes / 1e12)
    } else {
        format!("{:.0} GB", bytes / 1e9)
    }
}

impl Verdict {
    fn rank(self) -> u8 {
        match self {
            Verdict::Match => 0,
            Verdict::Likely => 1,
            Verdict::Unknown => 2,
            Verdict::Partial => 3,
            Verdict::Mismatch => 4,
        }
    }
    fn max_with(self, other: Verdict) -> Verdict {
        if other.rank() > self.rank() {
            other
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Report;

    fn facts() -> Facts {
        Facts::from_report(&Report::from_output(crate::facts::tests::LINUX))
    }

    fn one(field: usize, value: &str) -> Comparison {
        let mut l = Listing::default();
        l.values[field] = value.into();
        compare(&l, &facts()).remove(0)
    }

    #[test]
    fn model_and_cpu() {
        assert_eq!(
            one(0, "Lenovo ThinkPad X390 Yoga laptop").verdict,
            Verdict::Match
        );
        assert_eq!(one(0, "ThinkPad X390").verdict, Verdict::Match);
        assert_eq!(one(0, "ThinkPad X1 Carbon").verdict, Verdict::Mismatch);
        assert_eq!(one(1, "Core i7-8665U").verdict, Verdict::Match);
        let c = one(1, "Intel Core i7 8th Gen");
        assert_eq!(c.verdict, Verdict::Match, "{c:?}");
        assert!(c.note.contains("generation"));
        assert_eq!(one(1, "i5-8365U").verdict, Verdict::Mismatch);
    }

    #[test]
    fn ram_sizes_and_types() {
        assert_eq!(one(2, "16GB DDR4").verdict, Verdict::Match);
        assert_eq!(one(2, "32 GB").verdict, Verdict::Mismatch);
        assert_eq!(one(2, "16GB LPDDR5").verdict, Verdict::Mismatch);
        let mut f = facts();
        f.ram_installed_gb = None;
        let mut l = Listing::default();
        l.values[2] = "16GB".into();
        assert_eq!(compare(&l, &f)[0].verdict, Verdict::Likely);
    }

    #[test]
    fn storage_size_and_bus() {
        assert_eq!(one(3, "512GB SSD").verdict, Verdict::Match);
        let c = one(3, "512GB NVMe SSD");
        assert_eq!(c.verdict, Verdict::Mismatch);
        assert!(c.note.contains("advertised NVMe"), "{}", c.note);
        assert_eq!(one(3, "1TB SSD").verdict, Verdict::Mismatch);
        assert_eq!(one(3, "512GB SSD + 1TB HDD").verdict, Verdict::Mismatch);
        // The SD card in the fixture is ignored: detected shows only the internal drive.
        assert_eq!(one(3, "512GB SSD").detected, "476.9G SATA SSD");
        assert_eq!(one(3, "512GB SSD + 32GB").verdict, Verdict::Mismatch);
    }

    #[test]
    fn gpu_words() {
        assert_eq!(one(4, "Intel UHD Graphics 620").verdict, Verdict::Match);
        assert_eq!(one(4, "RTX 3060").verdict, Verdict::Mismatch);
    }
}
