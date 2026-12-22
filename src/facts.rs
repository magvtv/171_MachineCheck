//! Key facts pulled out of a report for the at-a-glance card and the
//! listing comparison. The scripts print human-readable values, and each OS
//! words them differently, so parsing here is deliberately tolerant.

use crate::report::{Item, Level, Report, Section};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Disk {
    pub name: String,
    pub model: Option<String>,
    pub size: Option<String>,
    pub size_bytes: Option<f64>,
    pub interface: Option<String>,
    pub kind: Option<String>,
    pub hours: Option<u64>,
    pub cycles: Option<u64>,
    /// Worst finding the scan made about this drive (e.g. Warn for a "new"
    /// drive whose history says otherwise).
    pub worst: Option<Level>,
    /// USB stick, SD card or the drive MachineCheck runs from: not part of the machine.
    pub removable: bool,
}

impl Disk {
    pub fn is_external(&self) -> bool {
        self.removable
            || self
                .interface
                .as_deref()
                .is_some_and(|i| i.eq_ignore_ascii_case("usb"))
    }
    pub fn is_nvme(&self) -> bool {
        let i = self.interface.as_deref().unwrap_or("").to_lowercase();
        i.contains("nvme") || i.contains("pci") || i.contains("apple fabric")
    }
    pub fn is_ssd(&self) -> bool {
        let k = self.kind.as_deref().unwrap_or("").to_lowercase();
        self.is_nvme() || k.contains("ssd") || k.contains("solid") || k == "yes"
    }
    pub fn is_hdd(&self) -> bool {
        let k = self.kind.as_deref().unwrap_or("").to_lowercase();
        k.contains("hdd") || k.contains("spinning")
    }
    /// "SATA SSD", "NVMe SSD", "HDD"...
    pub fn kind_label(&self) -> String {
        let bus = self.interface.as_deref().unwrap_or("").trim();
        let bus = if bus.eq_ignore_ascii_case("nvme") {
            "NVMe".to_string()
        } else {
            bus.to_uppercase()
        };
        let kind = if self.is_hdd() {
            "HDD"
        } else if self.is_ssd() {
            "SSD"
        } else {
            ""
        };
        format!("{bus} {kind}").trim().to_string()
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Facts {
    pub os: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    /// Machine type / model identifier / model number, shown in brackets.
    pub model_code: Option<String>,
    /// Everything that identifies the model, for listing comparison.
    pub identity_text: String,
    pub serial: Option<String>,
    pub cpu: Option<String>,
    pub cores: Option<String>,
    pub ram_installed_gb: Option<f64>,
    pub ram_usable: Option<String>,
    pub ram_usable_gib: Option<f64>,
    /// Module lines (type, speed, part numbers), for checking "DDR4" etc.
    pub memory_text: String,
    pub disks: Vec<Disk>,
    pub gpus: Vec<String>,
    pub battery_health: Option<String>,
    pub battery_cycles: Option<String>,
    pub warranty: Option<String>,
}

fn section<'a>(report: &'a Report, title: &str) -> Option<&'a Section> {
    let title = title.to_lowercase();
    report
        .sections
        .iter()
        .find(|s| s.title.to_lowercase().starts_with(&title))
}

fn kv<'a>(section: Option<&'a Section>, key: &str) -> Option<&'a str> {
    section?.items.iter().find_map(|i| match i {
        Item::Kv { key: k, value, .. } if k == key && useful(value) => Some(value.as_str()),
        _ => None,
    })
}

fn useful(v: &str) -> bool {
    let v = v.trim();
    !v.is_empty() && v != "(unknown)" && v != "?" && v != "?%"
}

/// First number in a string: "16 GB in 2 module(s)" -> 16.0, "1,234" -> 1234.0
pub fn first_number(s: &str) -> Option<f64> {
    let mut num = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || (c == '.' && !num.is_empty() && !num.contains('.')) {
            num.push(c);
        } else if c == ',' && !num.is_empty() {
            continue;
        } else if !num.is_empty() {
            break;
        }
    }
    num.trim_end_matches('.').parse().ok()
}

/// Disk size string to bytes. Linux lsblk ("476.9G") and Windows ("476.94 GB",
/// computed with 1GB = 2^30) are binary; macOS diskutil ("500.3 GB") and
/// sellers' listings (pass os = "decimal") are decimal.
pub fn parse_size(s: &str, os: &str) -> Option<f64> {
    let n = first_number(s)?;
    let unit: String = s
        .trim()
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ',')
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect::<String>()
        .to_uppercase();
    // "decimal" is what sellers use: 512 GB = 512 x 10^9 bytes.
    let decimal = os.eq_ignore_ascii_case("darwin") || os == "decimal";
    let base: f64 = if decimal { 1000.0 } else { 1024.0 };
    let exp = match unit.chars().next() {
        Some('K') => 1,
        Some('M') => 2,
        Some('G') => 3,
        Some('T') => 4,
        Some('P') => 5,
        _ => return None,
    };
    Some(n * base.powi(exp))
}

impl Facts {
    pub fn from_report(report: &Report) -> Facts {
        let os = report
            .meta
            .as_ref()
            .map(|m| m.os.clone())
            .unwrap_or_default();
        let id = section(report, "System identity");
        let mut f = Facts {
            os: os.clone(),
            ..Facts::default()
        };

        f.manufacturer = kv(id, "Manufacturer").map(str::to_string);
        f.model = kv(id, "Model")
            .or_else(|| kv(id, "Product"))
            .map(str::to_string);
        f.model_code = kv(id, "Machine type (MTM)")
            .or_else(|| kv(id, "Model identifier"))
            .or_else(|| kv(id, "Model number"))
            .map(str::to_string);
        f.identity_text = [
            "Manufacturer",
            "Model",
            "Product",
            "Version",
            "Family",
            "Machine type (MTM)",
            "Model identifier",
            "Model number",
            "SKU",
        ]
        .iter()
        .filter_map(|k| kv(id, k))
        .collect::<Vec<_>>()
        .join(" ");
        f.serial = kv(id, "Serial number").map(str::to_string);
        f.warranty = id.and_then(|s| {
            s.checks().find_map(|(l, m)| {
                (l == Level::Info)
                    .then(|| m.strip_prefix("Verify at the manufacturer: "))
                    .flatten()
                    .map(str::to_string)
            })
        });

        let cpu = section(report, "CPU");
        f.cpu = kv(cpu, "Model").map(str::to_string);
        f.cores = kv(cpu, "Cores / threads").map(str::to_string);

        let mem = section(report, "Memory");
        f.ram_installed_gb = kv(mem, "Installed (firmware)")
            .or_else(|| kv(mem, "Installed"))
            .and_then(first_number);
        f.ram_usable = kv(mem, "Usable by OS (MemTotal)")
            .or_else(|| kv(mem, "Usable by Windows"))
            .map(str::to_string);
        f.ram_usable_gib = f.ram_usable.as_deref().and_then(first_number);
        f.memory_text = mem.map(section_text).unwrap_or_default();

        if let Some(storage) = section(report, "Storage") {
            let mut current: Option<Disk> = None;
            for item in &storage.items {
                match item {
                    Item::Group(name) => {
                        f.disks.extend(current.take());
                        current = Some(Disk {
                            name: name.clone(),
                            ..Disk::default()
                        });
                    }
                    Item::Kv { key, value, .. } if useful(value) => {
                        let Some(d) = current.as_mut() else { continue };
                        match key.as_str() {
                            "Model" => d.model = Some(value.clone()),
                            "Size" => {
                                d.size = Some(value.clone());
                                d.size_bytes = parse_size(value, &os);
                            }
                            "Interface" => d.interface = Some(value.clone()),
                            "Removable" => d.removable = value.starts_with("yes"),
                            "Type" | "Solid state" => d.kind = Some(value.clone()),
                            "Power-on hours" => d.hours = first_number(value).map(|h| h as u64),
                            "Power cycles" => d.cycles = first_number(value).map(|c| c as u64),
                            _ => {}
                        }
                    }
                    // Findings printed under a drive belong to that drive.
                    Item::Check { level, msg } => {
                        if let Some(d) = current.as_mut()
                            && msg.starts_with(&format!("{}:", d.name))
                        {
                            d.worst = d.worst.max(Some(*level));
                        }
                    }
                    _ => {}
                }
            }
            f.disks.extend(current);
        }

        if let Some(gfx) = section(report, "Graphics") {
            f.gpus = gfx
                .items
                .iter()
                .filter_map(|i| match i {
                    Item::Text(t) => clean_gpu_line(t),
                    _ => None,
                })
                .collect();
        }

        let bat = section(report, "Battery");
        f.battery_health = kv(bat, "Health")
            .or_else(|| kv(bat, "Maximum capacity"))
            .map(str::to_string);
        f.battery_cycles = kv(bat, "Charge cycles").map(str::to_string);
        f
    }

    pub fn internal_disks(&self) -> impl Iterator<Item = &Disk> {
        self.disks.iter().filter(|d| !d.is_external())
    }
}

fn section_text(s: &Section) -> String {
    s.items
        .iter()
        .map(|i| match i {
            Item::Kv { key, value, .. } => format!("{key} {value}"),
            Item::Text(t) | Item::Group(t) => t.clone(),
            Item::Check { msg, .. } => msg.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Turns one GPU line from any OS into just the GPU's name.
fn clean_gpu_line(raw: &str) -> Option<String> {
    let t = raw.trim();
    // macOS system_profiler: keep only the chipset line.
    if let Some(rest) = t.strip_prefix("Chipset Model:") {
        return Some(rest.trim().to_string());
    }
    for skip in [
        "Type:",
        "Bus:",
        "VRAM",
        "Vendor:",
        "Device ID:",
        "Total Number of Cores:",
        "NVIDIA driver:",
    ] {
        if t.starts_with(skip) {
            return None;
        }
    }
    // Linux lspci: "00:02.0 VGA compatible controller [0300]: Intel ... [8086:3ea0] (rev 02)"
    if let Some(idx) = t.find("]: ") {
        let name = &t[idx + 3..];
        let name = name.split(" (rev").next().unwrap_or(name);
        return Some(name.trim().to_string());
    }
    // Windows: "Name [10de:2520]  VRAM 6.00 GB  driver ..."
    if let Some(idx) = t.find("  VRAM") {
        return Some(t[..idx].trim().to_string());
    }
    (!t.is_empty()).then(|| t.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const LINUX: &str = r#"{"type":"start","tool":"machine-check","version":"0.2.0-dev","os":"Linux","host":"box","time":"t","root":true,"redacted":false}
{"type":"section","title":"System identity"}
{"type":"kv","key":"Manufacturer","value":"LENOVO","indent":0}
{"type":"kv","key":"Model","value":"ThinkPad X390 Yoga","indent":0}
{"type":"kv","key":"Machine type (MTM)","value":"20NQS4MH00","indent":0}
{"type":"kv","key":"Serial number","value":"PF1ABCDE","indent":0}
{"type":"check","level":"info","msg":"Verify at the manufacturer: https://pcsupport.lenovo.com  (enter the serial number)"}
{"type":"section","title":"CPU"}
{"type":"kv","key":"Model","value":"Intel(R) Core(TM) i7-8665U CPU @ 1.90GHz","indent":0}
{"type":"kv","key":"Cores / threads","value":"4 / 8","indent":0}
{"type":"section","title":"Memory"}
{"type":"kv","key":"Usable by OS (MemTotal)","value":"14.78 GiB","indent":0}
  Module 1 (ChannelA-DIMM0): 8 GB DDR4, rated 2667 MT/s, running 2400 MT/s, Samsung M471A1K43BB1-CTD [SODIMM]
{"type":"kv","key":"Installed (firmware)","value":"16 GB in 2 module(s)","indent":0}
{"type":"section","title":"Storage"}
{"type":"group","title":"/dev/sda"}
{"type":"kv","key":"Model","value":"M.2 512G","indent":1}
{"type":"kv","key":"Size","value":"476.9G","indent":1}
{"type":"kv","key":"Interface","value":"sata","indent":1}
{"type":"kv","key":"Type","value":"solid-state (SSD)","indent":1}
{"type":"kv","key":"Power-on hours","value":"4112","indent":1}
{"type":"group","title":"/dev/mmcblk0"}
{"type":"kv","key":"Model","value":"SD32G","indent":1}
{"type":"kv","key":"Size","value":"29.7G","indent":1}
{"type":"kv","key":"Interface","value":"mmc","indent":1}
{"type":"kv","key":"Removable","value":"yes, SD card","indent":1}
{"type":"check","level":"info","msg":"/dev/mmcblk0: SD card, not part of this machine, so its health isn't checked"}
{"type":"section","title":"Graphics"}
  00:02.0 VGA compatible controller [0300]: Intel Corporation WhiskeyLake-U GT2 [UHD Graphics 620] [8086:3ea0] (rev 02)
{"type":"section","title":"Battery"}
{"type":"group","title":"BAT0"}
{"type":"kv","key":"Health","value":"101%","indent":1}
{"type":"kv","key":"Charge cycles","value":"725","indent":1}
{"type":"summary","ok":2,"warn":1,"fail":2}
"#;

    #[test]
    fn linux_facts() {
        let f = Facts::from_report(&Report::from_output(LINUX));
        assert_eq!(f.manufacturer.as_deref(), Some("LENOVO"));
        // The SD card is listed but isn't one of the machine's drives.
        assert_eq!(f.disks.len(), 2);
        assert!(f.disks[1].removable && !f.disks[0].removable);
        let internal: Vec<_> = f.internal_disks().map(|d| d.name.as_str()).collect();
        assert_eq!(internal, ["/dev/sda"]);
        assert_eq!(f.model.as_deref(), Some("ThinkPad X390 Yoga"));
        assert_eq!(f.model_code.as_deref(), Some("20NQS4MH00"));
        assert_eq!(f.ram_installed_gb, Some(16.0));
        assert_eq!(f.ram_usable_gib, Some(14.78));
        assert!(f.memory_text.contains("DDR4"));
        let d = &f.disks[0];
        assert_eq!((d.name.as_str(), d.hours), ("/dev/sda", Some(4112)));
        assert!(
            (d.size_bytes.unwrap() / 1e9 - 512.07).abs() < 0.1,
            "{:?}",
            d.size_bytes
        );
        assert_eq!(d.kind_label(), "SATA SSD");
        assert_eq!(
            f.gpus,
            vec!["Intel Corporation WhiskeyLake-U GT2 [UHD Graphics 620] [8086:3ea0]"]
        );
        assert_eq!(f.battery_cycles.as_deref(), Some("725"));
        assert!(
            f.warranty
                .as_deref()
                .unwrap()
                .starts_with("https://pcsupport.lenovo.com")
        );
    }

    /// The Lexar NM620 bought as new on 21 Dec 2026: 23 hours, but 246
    /// power cycles. The scan's warning must stick to that drive.
    const USED_AS_NEW: &str = r#"{"type":"start","tool":"machine-check","version":"0.2.0-dev","os":"Linux","host":"box","time":"t","root":true,"redacted":false}
{"type":"section","title":"Storage"}
{"type":"group","title":"/dev/sda"}
{"type":"kv","key":"Interface","value":"usb","indent":1}
{"type":"kv","key":"Removable","value":"yes, USB drive","indent":1}
{"type":"check","level":"info","msg":"/dev/sda: USB drive, not part of this machine, so its health isn't checked"}
{"type":"group","title":"/dev/nvme0n1"}
{"type":"kv","key":"Model","value":"Lexar SSD NM620 1TB","indent":1}
{"type":"kv","key":"Size","value":"953.9G","indent":1}
{"type":"kv","key":"Interface","value":"nvme","indent":1}
{"type":"kv","key":"Power-on hours","value":"23","indent":1}
{"type":"kv","key":"Power cycles","value":"246","indent":1}
{"type":"check","level":"ok","msg":"/dev/nvme0n1: SMART overall health PASSED"}
{"type":"check","level":"warn","msg":"/dev/nvme0n1: low hours but NOT a new drive: 246 power cycles in 23 hours"}
{"type":"check","level":"info","msg":"To catch fake-capacity drives, a full write/verify test (e.g. f3) is needed"}
"#;

    #[test]
    fn drive_findings_stay_with_their_drive() {
        let f = Facts::from_report(&Report::from_output(USED_AS_NEW));
        let usb = &f.disks[0];
        let lexar = &f.disks[1];
        assert_eq!(usb.worst, Some(Level::Info));
        assert_eq!((lexar.hours, lexar.cycles), (Some(23), Some(246)));
        // The PASSED (ok) and the section-wide info don't hide the warning.
        assert_eq!(lexar.worst, Some(Level::Warn));
    }

    #[test]
    fn windows_and_mac_sizes_and_gpus() {
        assert!((parse_size("476.94 GB", "Windows").unwrap() / 1e9 - 512.1).abs() < 0.1);
        assert!((parse_size("500.3 GB", "Darwin").unwrap() / 1e9 - 500.3).abs() < 0.01);
        assert!((parse_size("1.8T", "Linux").unwrap() / 1e12 - 1.979).abs() < 0.01);
        assert_eq!(
            clean_gpu_line(
                "  NVIDIA GeForce RTX 3060 Laptop GPU [10de:2520]  VRAM 6.00 GB  driver 31.0"
            ),
            Some("NVIDIA GeForce RTX 3060 Laptop GPU [10de:2520]".into())
        );
        assert_eq!(
            clean_gpu_line("    Chipset Model: Apple M1 Pro"),
            Some("Apple M1 Pro".into())
        );
        assert_eq!(clean_gpu_line("    VRAM (Total): 1536 MB"), None);
        assert_eq!(first_number("12,345 h"), Some(12345.0));
    }
}
