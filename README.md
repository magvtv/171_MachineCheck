# machine-check

A **read-only** hardware check for Linux, macOS and Windows. Run it on a laptop or PC
before you buy, after a repair, or when you take over a machine. It reports what
the hardware says about itself and flags what usually means **used**, **parts
swapped**, **pirated activation** or **not what the listing claims**.

No dependencies: Bash on Linux/macOS, the built-in PowerShell 5.1+ on Windows.
It never writes to disks, firmware or system settings.

## Run it

**Linux** (root gives RAM modules, disk SMART data and the serial number):
```bash
curl -fsSLO https://raw.githubusercontent.com/magvtv/machine-check/main/machine-check.sh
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
| Graphics | GPU names with PCI vendor:device IDs, VRAM | (IDs let you spot relabelled GPUs) |
| Battery | design vs full capacity, health %, cycle count | worn battery, cycles on a "new" machine |
| Windows licence | activation status, key channel, firmware-embedded OEM licence | not activated, non-genuine, KMS activation on a home PC (pirate activators) |
| Enrolment | domain / Microsoft Entra join (Windows), MDM/DEP + Activation Lock (macOS) | machines a company can still lock or reclaim |
| Security | UEFI vs legacy, Secure Boot, TPM | |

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
