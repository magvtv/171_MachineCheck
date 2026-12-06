# machine-check

A **read-only** hardware check for Linux, macOS and Windows. Run it on a laptop or PC
before you buy, after a repair, or when you take over a machine. It reports what
the hardware says about itself and flags what usually means **used**, **parts
swapped**, **pirated activation** or **not what the listing claims**.

No dependencies: Bash on Linux/macOS, the built-in PowerShell 5.1+ on Windows.
It never writes to disks, firmware or system settings.

Crafted by **Autmug**.

## The MachineCheck app (terminal interface)

`machinecheck` is a single executable that contains the scripts below and shows
their results in a full-screen terminal interface: Tiffany blue on black, with
failures in crimson, warnings in dull yellow and information in blue.

- **Start screen:** shows whether you have admin rights; `a` restarts with them.
- **Live scan:** each area ticks off as it finishes, and findings stream in.
- **Dashboard:** an at-a-glance card (model, serial, CPU, RAM, drive and its
  power-on hours, battery health and charge cycles, warranty-lookup site), the
  issues worst first, and every value of every section, scrollable.
- **Seller's listing** (`l`): type what the seller advertised (model, CPU, RAM,
  storage, GPU). Each value is marked MATCH, LIKELY, PARTIAL or MISMATCH, with the
  reason, e.g. *"advertised NVMe, /dev/sda is SATA SSD"*.
- **Save** (`s`): writes `reports/<host>-<time>.txt` and `.jsonl` next to the
  executable, so on a USB stick nothing is left on the machine.

Old Windows consoles get plain colours and status names (`[WARN]`) instead of
symbols; force that anywhere with `--ascii`. `--plain` prints the text report
without the interface. Run `machinecheck --help` for all options.

Build it (Rust 1.88+): `cargo build --release`, which produces `target/release/machinecheck`.
Each OS needs its own build, because the executable contains that OS's script.

## Run the scripts directly

**Linux** (root gives RAM modules, disk SMART data and the serial number):
```bash
curl -fsSLO https://raw.githubusercontent.com/magvtv/171_MachineCheck/main/machine-check.sh
less machine-check.sh          # read before running anything you downloaded with sudo
sudo bash machine-check.sh
```
For disk health install `smartmontools` (`sudo apt install smartmontools`). `dmidecode` and
`lspci` (`pciutils`) are usually already present.

**macOS**
```bash
bash machine-check.sh
```
Optional: `brew install smartmontools` for drive hours and wear.

**Windows** (open PowerShell **as Administrator** for disk wear, Secure Boot and TPM):
```powershell
powershell -ExecutionPolicy Bypass -File .\machine-check.ps1
```
`-ExecutionPolicy Bypass` applies only to that one run. It changes no settings.

### Options

| Linux / macOS | Windows | Effect |
|---|---|---|
| `--redact` | `-Redact` | replace serial numbers with `[redacted]` before you share a report |
| `--no-color` | `-NoColor` | plain text output |
| `--save` | `-Save` | also save the report to `reports/` next to the script |

Save a report: `sudo bash machine-check.sh --no-color > report.txt` or
`.\machine-check.ps1 -NoColor *> report.txt`.

Exit code: `0` no issues · `1` warnings · `2` at least one failure.

## What it checks

| Area | Reports | Flags |
|---|---|---|
| Identity | maker, model, Lenovo MTM, serial, mainboard, BIOS date, chassis | placeholder fields ("To be filled by O.E.M."), missing serial on a branded machine, system/board vendor mismatch, running in a VM. Prints the maker's warranty-lookup site |
| CPU | model, cores/threads | (compare with the listing) |
| Memory | usable vs installed, each module's size, type, rated/actual speed, maker, part number | mixed part numbers (RAM replaced/added), single-channel, too much hidden by firmware |
| Storage | model, size, interface, firmware, SMART health, power-on hours, wear, error counters | generic no-name drives ("M.2 512G", firmware "0"), failing SMART, reallocated/pending sectors, high wear, power-on hours on a "new" machine |
| Disk error log | drive freezes (timeouts, link resets), I/O errors, bad sectors, filesystem corruption from the kernel log (Linux, all saved boots), System event log (Windows, 90 days) or unified log (macOS, 7 days) | anything found. These are the failures **SMART can't see**: a drive can report PASSED while freezing under load |
| Graphics | GPU names with PCI vendor:device IDs, VRAM | (IDs let you spot relabelled GPUs) |
| Battery | design vs full capacity, health %, cycle count | worn battery, cycles on a "new" machine |
| Windows licence | activation status, key channel, firmware-embedded OEM licence | not activated, non-genuine, KMS activation on a home PC (pirate activators) |
| Enrolment | domain / Microsoft Entra join (Windows), MDM/DEP + Activation Lock (macOS) | machines a company can still lock or reclaim |
| Security | UEFI vs legacy, Secure Boot, TPM | |

## Run it from a USB stick

Copy the folder to a USB stick and run it from there with `--save` / `-Save`.
The report is written to `reports/` **on the stick**, not on the machine you are checking.

- **Linux:** `sudo bash /media/$USER/<stick>/machine-check/machine-check.sh --save`
  (call it through `bash`, because USB sticks are often mounted `noexec`)
- **macOS:** `bash /Volumes/<stick>/machine-check/machine-check.sh --save`
- **Windows:** double-click `run-windows.cmd` on the stick. It asks for Administrator
  rights and saves the report on the stick.

The script creates no files on the machine. On Windows the battery report is written
to `%TEMP%` and deleted straight away. The operating system still keeps its own
records, which the script doesn't touch:
- the USB stick shows up in the device history
- `sudo` use is logged on Linux
- Windows may log PowerShell activity if script logging is enabled
- shell history records commands you type

## What it can't prove

The script reads what the **firmware and components report**. That is hard to
fake, but it isn't proof. To finish the check:

1. **Look up the serial on the maker's warranty site.** It should return the same model.
   Lenovo, Dell and HP also show the as-shipped configuration, so compare RAM, drive and GPU.
2. **Compare every value with the listing or invoice.**
3. **Inspect physically.** The serial sticker should match the firmware serial, and the
   screws, seals and labels should look undisturbed.
4. **Fake-capacity drives** need a full write/verify test (`f3` on Linux/macOS,
   H2testw on Windows). This script doesn't write, so it can't test that.
5. **Soldered vs removable RAM.** Firmware often labels soldered RAM as "SODIMM", so only
   opening the case confirms it.

SMART attributes above ID 160 are vendor-specific. On drives that `smartctl`
doesn't recognise ("Not in smartctl database"), their names can be wrong, and the
script doesn't interpret them.

## Privacy

Reports contain serial numbers. Use `--redact` / `-Redact` before posting one
publicly. `.gitignore` keeps `report*.txt` files out of this repo.
