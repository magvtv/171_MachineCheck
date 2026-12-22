#!/usr/bin/env bash
# machine-check.sh: read-only hardware sanity check for Linux and macOS.
#
# Reports what the machine's firmware and components say about themselves
# (identity, CPU, RAM, storage + SMART, GPU, battery, firmware security) and
# flags the things that usually mean "used", "parts swapped" or "not what the
# listing claims". It never writes to disks, firmware or system settings.
#
# Usage:  sudo ./machine-check.sh [--redact] [--no-color]
# Exit:   0 = no issues, 1 = warnings only, 2 = at least one failure, 64 = bad usage
#
# Written for bash 3.2+ (macOS ships 3.2): no associative arrays, no mapfile.

set -u

VERSION="0.2.0-dev"
REDACT=0
SAVE=0
JSON=0
USE_COLOR=1
[ -t 1 ] || USE_COLOR=0

usage() {
  cat <<EOF
machine-check $VERSION: read-only hardware sanity check (Linux / macOS)

Usage: sudo $0 [options]

  --redact     replace serial numbers with [redacted] (use before sharing a report)
  --no-color   plain output (automatic when output is piped to a file)
  --json       machine-readable output: one JSON event per line (used by the
               MachineCheck terminal app)
  --save       also write the report to reports/ next to this script (e.g. on
               the USB stick you run it from), so nothing is left on the machine
  -h, --help   show this help

Without root, RAM module details, disk SMART data and the system serial
number are skipped on Linux. Nothing is ever modified.
EOF
}

for arg in "$@"; do
  case "$arg" in
    --redact) REDACT=1 ;;
    --no-color) USE_COLOR=0 ;;
    --save) SAVE=1 ;;
    --json) JSON=1 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $arg" >&2; usage >&2; exit 64 ;;
  esac
done

if [ "$JSON" = 1 ]; then
  [ "$SAVE" = 1 ] && { echo "--json and --save can't be combined" >&2; exit 64; }
  USE_COLOR=0
fi

if [ "$SAVE" = 1 ]; then
  SCRIPT_DIR=$(cd "$(dirname "$0")" && pwd)
  REPORT_DIR="$SCRIPT_DIR/reports"
  REPORT_FILE="$REPORT_DIR/$(hostname 2>/dev/null | cut -d. -f1)-$(date '+%Y%m%d-%H%M%S').txt"
  if ! mkdir -p "$REPORT_DIR" 2>/dev/null || ! : > "$REPORT_FILE" 2>/dev/null; then
    echo "cannot write to $REPORT_DIR (is the drive read-only?)" >&2; exit 64
  fi
  USE_COLOR=0
  exec > >(tee "$REPORT_FILE") 2>&1
fi

if [ "$USE_COLOR" = 1 ]; then
  C_R=$'\033[31m'; C_G=$'\033[32m'; C_Y=$'\033[33m'; C_B=$'\033[36m'; C_D=$'\033[2m'; C_N=$'\033[0m'
else
  C_R=; C_G=; C_Y=; C_B=; C_D=; C_N=
fi

# ---------------------------------------------------------------- output ---
N_OK=0; N_WARN=0; N_FAIL=0; ISSUES=""
# In --json mode every helper prints one JSON object per line instead of text.
# Lines printed any other way (module lists, df, lspci) pass through as plain text,
# and the app shows them inside the current section.
jstr() {
  printf '%s' "$1" | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' -e 's/	/\\t/g' | tr -d '\000-\010\013-\037' \
    | awk 'NR > 1 { printf "\\n" } { printf "%s", $0 }'
}
emit() { printf '{"type":"check","level":"%s","msg":"%s"}\n' "$1" "$(jstr "$2")"; }
ok()      { N_OK=$((N_OK+1)); if [ "$JSON" = 1 ]; then emit ok "$*"; else printf '  %s[ OK ]%s %s\n' "$C_G" "$C_N" "$*"; fi; }
warn()    { N_WARN=$((N_WARN+1)); ISSUES="${ISSUES}  WARN  $*"$'\n'; if [ "$JSON" = 1 ]; then emit warn "$*"; else printf '  %s[WARN]%s %s\n' "$C_Y" "$C_N" "$*"; fi; }
fail()    { N_FAIL=$((N_FAIL+1)); ISSUES="${ISSUES}  FAIL  $*"$'\n'; if [ "$JSON" = 1 ]; then emit fail "$*"; else printf '  %s[FAIL]%s %s\n' "$C_R" "$C_N" "$*"; fi; }
info()    { if [ "$JSON" = 1 ]; then emit info "$*"; else printf '  %s[INFO]%s %s\n' "$C_B" "$C_N" "$*"; fi; }
skip()    { if [ "$JSON" = 1 ]; then emit skip "$*"; else printf '  %s[SKIP]%s %s\n' "$C_D" "$C_N" "$*"; fi; }
kv() {
  if [ "$JSON" = 1 ]; then
    local k="$1" ind=0; while [ "${k# }" != "$k" ]; do k="${k# }"; ind=$((ind+1)); done
    printf '{"type":"kv","key":"%s","value":"%s","indent":%d}\n' "$(jstr "$k")" "$(jstr "${2:-(unknown)}")" $((ind/2))
  else printf '  %-24s %s\n' "$1:" "${2:-(unknown)}"; fi
}
section() {
  if [ "$JSON" = 1 ]; then printf '{"type":"section","title":"%s"}\n' "$(jstr "$1")"
  else printf '\n%s== %s ==%s\n' "$C_B" "$1" "$C_N"; fi
}
group() {   # a sub-heading inside a section, e.g. one disk or one battery
  if [ "$JSON" = 1 ]; then printf '{"type":"group","title":"%s"}\n' "$(jstr "$1")"
  else printf '\n  %s%s%s\n' "$C_B" "$1" "$C_N"; fi
}

# --------------------------------------------------------------- helpers ---
have()  { command -v "$1" >/dev/null 2>&1; }
trim()  { sed -e 's/^[[:space:]]*//' -e 's/[[:space:]]*$//'; }
lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }
mask()  { if [ "$REDACT" = 1 ] && [ -n "$1" ]; then printf '[redacted]'; else printf '%s' "$1"; fi; }
num()   { printf '%s' "$1" | tr -d ',' | sed 's/[^0-9].*//'; }   # "1,234 h" -> 1234
is_root() { [ "$(id -u)" = 0 ]; }

# Values that board makers leave in firmware when it was never filled in.
is_placeholder() {
  case "$(lower "$1" | trim)" in
    ""|"to be filled by o.e.m."|"to be filled by oem"|"default string"|"system product name"|\
    "system manufacturer"|"system serial number"|"system version"|"not applicable"|"not specified"|\
    "none"|"n/a"|"na"|"0"|"00000000"|"0000000000"|"0123456789"|"123456789"|"1234567890"|"oem"|\
    "o.e.m."|"invalid"|"chassis serial number"|"base board serial number"|"type1productconfigid"|\
    "sku"|"x.x"|"unknown") return 0 ;;
  esac
  return 1
}

# Drive names like "M.2 512G", "SSD 256GB", "SATA SSD": no brand, no model.
is_generic_disk() {
  local v; v=$(lower "$1" | trim)
  case "$v" in *generic*|"") return 0 ;; esac
  printf '%s' "$v" | grep -Eq '^(m\.?2|ssd|nvme|sata|msata|disk|ngff)[ _-]*(ssd|nvme)?[ _-]*[0-9]*[ ]?(g|gb|t|tb)?$'
}

is_major_brand() {
  case "$(lower "$1")" in
    *lenovo*|*dell*|hp|hp\ *|*hewlett*|*apple*|*asus*|*acer*|*micro-star*|msi|*microsoft*|*razer*|\
    *samsung*|*huawei*|*gigabyte*|*toshiba*|*dynabook*|*fujitsu*|*lg\ electronics*|*xiaomi*|*framework*) return 0 ;;
  esac
  return 1
}

warranty_url() {
  case "$(lower "$1")" in
    *lenovo*)  echo "https://pcsupport.lenovo.com  (enter the serial number)" ;;
    *dell*)    echo "https://www.dell.com/support  (the serial number is the Service Tag)" ;;
    hp|hp\ *|*hewlett*) echo "https://support.hp.com/checkwarranty" ;;
    *apple*)   echo "https://checkcoverage.apple.com" ;;
    *asus*)    echo "https://www.asus.com/support/" ;;
    *) echo "" ;;
  esac
}

chassis_name() {
  case "$1" in
    3) echo "Desktop" ;; 4) echo "Low-profile desktop" ;; 6) echo "Mini tower" ;; 7) echo "Tower" ;;
    8) echo "Portable" ;; 9) echo "Laptop" ;; 10) echo "Notebook" ;; 13) echo "All-in-one" ;;
    14) echo "Sub-notebook" ;; 30) echo "Tablet" ;; 31) echo "Convertible (2-in-1)" ;;
    32) echo "Detachable" ;; 35) echo "Mini PC" ;; 36) echo "Stick PC" ;; *) echo "type $1" ;;
  esac
}

human_kib() { awk -v k="$1" 'BEGIN{ printf "%.2f GiB", k/1048576 }'; }

# ------------------------------------------------------------ SMART (shared)
# check_smart <device> [extra smartctl args]: prints facts + verdicts for one disk.
check_smart() {
  local dev="$1"; shift
  local out
  out=$(smartctl -i -H -A "$@" "$dev" 2>&1)
  if printf '%s' "$out" | grep -qiE 'permission denied|operation not permitted'; then
    skip "$dev: SMART needs root (re-run with sudo)"; return
  fi
  if printf '%s' "$out" | grep -qiE 'unable to detect device type|no such device|open device: .* failed'; then
    skip "$dev: smartctl could not open this device"; return
  fi

  field() { printf '%s\n' "$out" | awk -v k="$1" 'index($0,k)==1 { sub(/^[^:]*:[ \t]*/,""); print; exit }' | trim; }
  attr_raw()  { printf '%s\n' "$out" | awk -v id="$1" '$1==id && NF>=10 { print $10; exit }'; }
  attr_norm() { printf '%s\n' "$out" | awk -v id="$1" '$1==id && NF>=10 { print $4+0; exit }'; }

  local model fw serial ff health
  model=$(field "Device Model:"); [ -z "$model" ] && model=$(field "Model Number:")
  fw=$(field "Firmware Version:")
  serial=$(field "Serial Number:")
  ff=$(field "Form Factor:")
  health=$(printf '%s\n' "$out" | awk -F': ' '/overall-health self-assessment test result|SMART Health Status/ { print $2; exit }' | trim)

  kv "  SMART model" "$model"
  kv "  Firmware" "$fw"
  kv "  Serial" "$(mask "$serial")"
  [ -n "$ff" ] && kv "  Reported form factor" "$ff"

  if is_generic_disk "$model"; then
    warn "$dev: generic/unbranded drive name \"$model\". Usually an aftermarket replacement, not the factory drive"
  fi
  case "$(lower "$fw")" in ""|"0"|"1"|"0000"|"v1.0") warn "$dev: firmware version \"$fw\" is a placeholder, typical of no-name drives" ;; esac
  if printf '%s' "$out" | grep -q 'Not in smartctl database'; then
    info "$dev: not in smartctl's drive database, so vendor attributes (IDs 160+) can't be decoded"
  fi
  case "$(lower "$model")" in
    *m.2*|*m2*|*nvme*) case "$(lower "$ff")" in *2.5*) info "$dev: name says M.2 but firmware reports 2.5\" (generic controller default)" ;; esac ;;
  esac

  case "$health" in
    PASSED|OK) ok "$dev: SMART overall health $health" ;;
    "") info "$dev: no SMART overall-health verdict reported" ;;
    *) fail "$dev: SMART overall health: $health (back up data, replace drive)" ;;
  esac

  # NVMe health log
  if printf '%s' "$out" | grep -q 'Percentage Used:'; then
    local used spare spare_th media crit poh unsafe written cycles units gb=""
    used=$(num "$(field "Percentage Used:")")
    spare=$(num "$(field "Available Spare:")")
    spare_th=$(num "$(field "Available Spare Threshold:")")
    media=$(num "$(field "Media and Data Integrity Errors:")")
    crit=$(field "Critical Warning:")
    poh=$(num "$(field "Power On Hours:")")
    unsafe=$(num "$(field "Unsafe Shutdowns:")")
    cycles=$(num "$(field "Power Cycles:")")
    written=$(field "Data Units Written:")
    # One NVMe data unit is 1000 x 512 bytes.
    units=$(num "$written"); [ -n "$units" ] && gb=$(( units * 512 / 1000000 ))
    kv "  Power-on hours" "${poh:-?}"
    [ -n "$cycles" ] && kv "  Power cycles" "$cycles"
    kv "  Data written" "$written"
    kv "  Life used" "${used:-?}%"
    [ -n "$unsafe" ] && kv "  Unsafe shutdowns" "$unsafe"
    if [ -n "$used" ]; then
      if   [ "$used" -ge 100 ]; then fail "$dev: rated endurance fully used (${used}%)"
      elif [ "$used" -ge 80 ];  then warn "$dev: ${used}% of rated endurance used"
      else ok "$dev: ${used}% of rated endurance used"; fi
    fi
    [ -n "$media" ] && [ "$media" -gt 0 ] && fail "$dev: $media media/data-integrity errors"
    [ -n "$crit" ] && [ "$crit" != "0x00" ] && fail "$dev: NVMe critical warning flag $crit"
    if [ -n "$spare" ] && [ -n "$spare_th" ] && [ "$spare" -le "$spare_th" ]; then
      fail "$dev: available spare ${spare}% is at/below threshold ${spare_th}%"
    fi
    [ -n "$poh" ] && drive_history "$dev" "$poh" "$cycles" "$unsafe" "$gb"
    return
  fi

  # ATA/SATA attribute table
  if printf '%s' "$out" | grep -q 'ATTRIBUTE_NAME'; then
    local poh cycles realloc pending offunc uncorr crc temp life life_id
    poh=$(num "$(attr_raw 9)"); cycles=$(num "$(attr_raw 12)")
    realloc=$(num "$(attr_raw 5)"); pending=$(num "$(attr_raw 197)")
    offunc=$(num "$(attr_raw 198)"); uncorr=$(num "$(attr_raw 187)")
    crc=$(num "$(attr_raw 199)")
    # Unsafe shutdowns: 174 on most SSDs; 192 on others (on hard disks 192
    # counts head retracts, so only use it when the drive is an SSD).
    local unsafe; unsafe=$(num "$(attr_raw 174)")
    if [ -z "$unsafe" ] && ! printf '%s' "$out" | grep -q 'Rotation Rate:.*rpm'; then unsafe=$(num "$(attr_raw 192)"); fi
    temp=$(num "$(attr_raw 194)"); [ -z "$temp" ] && temp=$(num "$(attr_raw 190)")
    kv "  Power-on hours" "${poh:-?}"
    kv "  Power cycles" "${cycles:-?}"
    [ -n "$unsafe" ] && kv "  Unsafe shutdowns" "$unsafe"
    [ -n "$temp" ] && kv "  Temperature" "${temp} C"
    # Normalised wear indicators (100 = new) used by Intel/Samsung/Crucial/Kingston etc.
    for life_id in 231 233 177 202; do
      life=$(attr_norm "$life_id"); [ -n "$life" ] && break
    done
    if [ -n "$life" ]; then
      kv "  Life remaining (norm.)" "$life (attribute $life_id, 100 = new)"
      if [ "$life" -le 10 ]; then fail "$dev: drive near end of life ($life)"
      elif [ "$life" -le 30 ]; then warn "$dev: drive wear high (life indicator $life)"; fi
    fi
    if [ -n "$realloc" ]; then
      if [ "$realloc" -gt 0 ]; then warn "$dev: $realloc reallocated sectors (worn or damaged media)"
      else ok "$dev: 0 reallocated sectors"; fi
    fi
    [ -n "$pending" ] && [ "$pending" -gt 0 ] && fail "$dev: $pending pending (unreadable) sectors"
    [ -n "$offunc" ]  && [ "$offunc" -gt 0 ]  && fail "$dev: $offunc offline-uncorrectable sectors"
    [ -n "$uncorr" ]  && [ "$uncorr" -gt 0 ]  && warn "$dev: $uncorr uncorrectable errors reported to the host"
    [ -n "$crc" ]     && [ "$crc" -gt 0 ]     && info "$dev: $crc interface CRC errors (usually connector/cable, not the drive)"
    # Data written isn't compared on SATA: attribute 241's unit differs by vendor.
    [ -n "$poh" ] && drive_history "$dev" "$poh" "$cycles" "$unsafe" ""
  fi
}

# Judges whether a drive is new from its usage counters together, not from
# its hours alone: a drive can be powered on for only a day yet show hundreds
# of power cycles and hundreds of GB written, which is what a drive taken out
# of another machine, returned, or used in a shop's imaging rig looks like.
# Args: device, hours, power cycles, unsafe shutdowns, GB written ("" = unknown).
#
# Reference: a factory-new drive arrives with roughly 0-10 hours, under ~20
# power cycles and a few GB written (factory tests). Normal use adds well
# under one power cycle per hour.
drive_history() {
  local dev="$1" h="$2" c="$3" u="$4" w="$5"
  # Strong signal: far more power cycles than the hours allow. Normal use,
  # even with lots of rebooting during setup, stays under ~1 per hour.
  local cycled=0
  if [ -n "$c" ] && [ "$c" -ge 50 ] && [ "$c" -ge $(( (h + 1) * 3 )) ]; then cycled=1; fi
  # Supporting signals: each has an innocent explanation on its own (sleep
  # that cuts the drive's power; the buyer's own install and restore).
  local abrupt=0 wrote=0
  if [ -n "$u" ] && [ -n "$c" ] && [ "$u" -ge 20 ] && [ $(( u * 100 )) -ge $(( c * 50 )) ]; then abrupt=1; fi
  if [ -n "$w" ] && [ "$h" -le 50 ] && [ "$w" -ge 50 ]; then wrote=1; fi

  local per=$(( c / (h > 0 ? h : 1) ))
  local r_cyc="$c power cycles in $h hours (about $per per hour; normal use is under 1)"
  local r_abr="$u of $c power-offs were unsafe ($(( u * 100 / (c > 0 ? c : 1) ))%), as when a drive is unplugged or its power cut while on"
  local r_wr="$w GB already written in $h hours (a new drive has a few GB)"

  local seen="$h hours"
  [ -n "$c" ] && seen="$seen, $c power cycles"
  [ -n "$w" ] && seen="$seen, $w GB written"

  if [ "$h" -gt 50 ]; then
    info "$dev: $h power-on hours (~$(( h / 24 )) days). A brand-new drive shows under ~50 h, so this one has been used"
    [ "$cycled" = 1 ] && info "$dev: usage pattern: $r_cyc$([ "$abrupt" = 1 ] && printf '; %s' "$r_abr")"
    return
  fi
  # Either supporting signal alone is innocent; both together are hard to
  # explain on a new drive.
  if [ "$cycled" = 1 ] || { [ "$abrupt" = 1 ] && [ "$wrote" = 1 ]; }; then
    local why=""
    [ "$cycled" = 1 ] && why="$r_cyc"
    [ "$abrupt" = 1 ] && why="${why:+$why; }$r_abr"
    [ "$wrote" = 1 ] && why="${why:+$why; }$r_wr"
    warn "$dev: low hours but NOT a new drive: $why. Typical of a drive pulled from another machine, returned, or used in a test or imaging rig. If it was sold as new, that's grounds for a refund or a sealed replacement"
    return
  fi
  ok "$dev: usage consistent with a new drive ($seen)"
  [ -z "$c" ] && info "$dev: power cycles not reported, so only the hours could be checked"
  [ "$abrupt" = 1 ] && info "$dev: $r_abr. If this keeps rising, check that the system shuts down and sleeps cleanly"
  [ "$wrote" = 1 ] && info "$dev: $r_wr. Expected if you've installed or restored data; checked at the shop before any setup, it means earlier use"
}

# ======================================================================= Linux
linux_identity() {
  section "System identity"
  local d=/sys/class/dmi/id
  rd() { [ -r "$d/$1" ] && trim < "$d/$1" 2>/dev/null; }
  local vendor product version family sku serial bvendor bname bios_v bios_d chassis
  vendor=$(rd sys_vendor); product=$(rd product_name); version=$(rd product_version)
  family=$(rd product_family); sku=$(rd product_sku); serial=$(rd product_serial)
  bvendor=$(rd board_vendor); bname=$(rd board_name)
  bios_v=$(rd bios_version); bios_d=$(rd bios_date); chassis=$(rd chassis_type)

  kv "Manufacturer" "$vendor"
  if [ "$(lower "$vendor")" = "lenovo" ]; then
    kv "Model" "$version"
    kv "Machine type (MTM)" "$product"
  else
    kv "Product" "$product"
    kv "Version" "$version"
  fi
  [ -n "$family" ] && kv "Family" "$family"
  [ -n "$sku" ] && kv "SKU" "$sku"
  if [ -r "$d/product_serial" ]; then kv "Serial number" "$(mask "$serial")"
  else kv "Serial number" "(needs root)"; fi
  kv "Mainboard" "$bvendor $bname"
  kv "BIOS / UEFI" "$bios_v ($bios_d)"
  [ -n "$chassis" ] && kv "Chassis" "$(chassis_name "$chassis")"

  if have systemd-detect-virt; then
    local virt; virt=$(systemd-detect-virt 2>/dev/null)
    if [ -n "$virt" ] && [ "$virt" != "none" ]; then
      warn "running inside a virtual machine ($virt). Results describe the VM, not real hardware"
    fi
  fi

  local bad=0
  for f in "$vendor" "$product"; do is_placeholder "$f" && bad=1; done
  if [ $bad = 1 ]; then warn "manufacturer/product fields contain factory placeholders. Normal for a self-built PC, a red flag for a branded laptop"
  else ok "manufacturer and product fields are filled in"; fi
  if [ -r "$d/product_serial" ]; then
    if is_placeholder "$serial"; then
      if is_major_brand "$vendor"; then warn "serial number is blank/placeholder. Branded machines ship with a real serial (board may have been replaced)"
      else info "serial number is blank/placeholder (common on self-built PCs)"; fi
    else ok "serial number present"; fi
  fi
  if is_major_brand "$vendor" && [ -n "$bvendor" ]; then
    local a b; a=$(lower "$vendor" | awk '{print $1}'); b=$(lower "$bvendor" | awk '{print $1}')
    if [ "$a" != "$b" ]; then warn "system vendor ($vendor) and mainboard vendor ($bvendor) differ. Unusual for a branded machine"; fi
  fi
  local url; url=$(warranty_url "$vendor")
  if [ -n "$url" ]; then
    info "Verify at the manufacturer: $url"
    info "The serial should come back as this exact model; compare its as-shipped config with what's installed"
  fi
}

linux_cpu() {
  section "CPU"
  local model cores threads sockets
  model=$(awk -F': ' '/^model name/{print $2; exit}' /proc/cpuinfo)
  [ -z "$model" ] && model=$(awk -F': ' '/^(Hardware|Processor|cpu model)/{print $2; exit}' /proc/cpuinfo)
  threads=$(getconf _NPROCESSORS_ONLN 2>/dev/null)
  if have lscpu; then
    cores=$(LC_ALL=C lscpu | awk -F': *' '/^Core\(s\) per socket/{print $2}')
    sockets=$(LC_ALL=C lscpu | awk -F': *' '/^Socket\(s\)/{print $2}')
    [ -n "$cores" ] && [ -n "$sockets" ] && cores=$((cores * sockets))
  fi
  kv "Model" "$model"
  kv "Cores / threads" "${cores:-?} / ${threads:-?}"
  info "Compare with the advertised CPU. The model name comes from the chip itself and is hard to fake"
}

linux_ram() {
  section "Memory"
  local mt ma st
  mt=$(awk '/^MemTotal:/{print $2}' /proc/meminfo)
  ma=$(awk '/^MemAvailable:/{print $2}' /proc/meminfo)
  st=$(awk '/^SwapTotal:/{print $2}' /proc/meminfo)
  kv "Usable by OS (MemTotal)" "$(human_kib "$mt")"
  kv "Available now" "$(human_kib "$ma")"
  kv "Swap" "$(human_kib "$st")"

  if ! is_root || ! have dmidecode; then
    if ! have dmidecode; then skip "dmidecode not installed: can't list memory modules"
    else skip "memory module details need root (re-run with sudo)"; fi
    return
  fi

  local mods
  mods=$(dmidecode -t 17 2>/dev/null | awk '
    function t(s) { gsub(/^[ \t]+|[ \t]+$/, "", s); return s }
    function flush() {
      if (inrec && size != "" && size !~ /No Module|Not Installed|^0/)
        printf "%s|%s|%s|%s|%s|%s|%s|%s\n", loc, size, type, speed, cfg, mfr, pn, ff
      size = type = speed = cfg = mfr = pn = ff = loc = ""
    }
    /^Memory Device/ { flush(); inrec = 1; next }
    /^Handle / { flush(); inrec = 0; next }
    inrec && index($0, ":") {
      k = t(substr($0, 1, index($0, ":") - 1)); v = t(substr($0, index($0, ":") + 1))
      if (k == "Size") size = v
      else if (k == "Type") type = v
      else if (k == "Speed") speed = v
      else if (k == "Configured Memory Speed" || k == "Configured Clock Speed") cfg = v
      else if (k == "Manufacturer") mfr = v
      else if (k == "Part Number") pn = v
      else if (k == "Form Factor") ff = v
      else if (k == "Locator") loc = v
    }
    END { flush() }')

  if [ -z "$mods" ]; then skip "firmware reported no memory devices"; return; fi

  local count=0 total_mb=0 pns="" slower=0 ffs=""
  while IFS='|' read -r loc size type speed cfg mfr pn ff; do
    [ -z "$size" ] && continue
    count=$((count+1))
    local n; n=$(num "$size")
    case "$size" in *TB) total_mb=$((total_mb + n*1048576)) ;; *GB) total_mb=$((total_mb + n*1024)) ;; *MB) total_mb=$((total_mb + n)) ;; esac
    printf '  %-24s %s %s, rated %s, running %s, %s %s [%s]\n' "Module $count ($loc):" "$size" "$type" "$speed" "${cfg:-?}" "$mfr" "$pn" "$ff"
    pns="$pns$(printf '%s' "$pn" | trim)"$'\n'
    ffs="$ffs$ff"$'\n'
    if [ -n "$cfg" ] && [ "$(num "$cfg")" -lt "$(num "$speed")" ] 2>/dev/null; then slower=1; fi
  done <<EOF
$mods
EOF

  local installed_kib=$((total_mb * 1024))
  kv "Installed (firmware)" "$((total_mb / 1024)) GB in $count module(s)"
  if [ "$installed_kib" -gt 0 ]; then
    local reserved=$((installed_kib - mt))
    local pct=$((reserved * 100 / installed_kib))
    kv "Reserved by firmware/GPU" "$(human_kib "$reserved") (${pct}%)"
    if [ "$pct" -gt 25 ]; then warn "${pct}% of installed RAM is hidden from the OS. Check BIOS graphics memory setting"
    else ok "installed vs usable RAM difference is normal (${pct}%)"; fi
  fi
  local distinct; distinct=$(printf '%s' "$pns" | grep -v '^$' | sort -u | wc -l | tr -d ' ')
  if [ "$distinct" -gt 1 ]; then warn "modules have different part numbers. Fine on a used PC, unexpected on a new one (RAM was replaced/added)"
  elif [ "$count" -gt 1 ]; then ok "all $count modules are the same part (matched set)"; fi
  [ "$count" = 1 ] && info "single memory module = single-channel (slower graphics/gaming on integrated GPUs)"
  [ "$slower" = 1 ] && info "modules run below their rated speed. Normal when the CPU or board caps memory speed"
  if printf '%s' "$ffs" | grep -q 'SODIMM\|DIMM'; then
    info "firmware labels memory as (SO)DIMM. On laptops with soldered RAM this label is still common, so only opening the case confirms it's removable"
  fi
}

# Folder MachineCheck runs from (the app passes it; the script uses its own).
run_from_dir() {
  if [ -n "${MC_RUN_FROM:-}" ]; then printf '%s' "$MC_RUN_FROM"
  else (cd "$(dirname "$0")" 2>/dev/null && pwd); fi
}

# Disk name (e.g. sdb) holding directory $1 and where it's mounted, as "NAME MOUNTPOINT".
linux_disk_of_dir() {
  local src mnt parent
  src=$(df -P "$1" 2>/dev/null | awk 'NR==2 {print $1}')
  mnt=$(findmnt -n -o TARGET -T "$1" 2>/dev/null)
  case "$src" in /dev/*) ;; *) return ;; esac
  parent=$(lsblk -no PKNAME "$src" 2>/dev/null | head -1 | trim)
  printf '%s %s' "${parent:-${src#/dev/}}" "$mnt"
}

# Why disk $1 (transport $2) is removable media rather than part of the
# machine; prints nothing for the machine's own drives.
linux_removable_reason() {
  local name=$1 tran=$2
  case "$name" in
    mmcblk*)
      # eMMC soldered on the board says MMC; a card in a reader says SD.
      [ "$(cat "/sys/block/$name/device/type" 2>/dev/null)" = SD ] && { echo "SD card"; return; } ;;
  esac
  [ "$tran" = usb ] && { echo "USB drive"; return; }
  [ "$(cat "/sys/block/$name/removable" 2>/dev/null)" = 1 ] && { echo "removable media"; return; }
  # The stick or card MachineCheck runs from, even if it doesn't say it's
  # removable. Only trusted for desktop automount folders, so a program run
  # from a second internal drive doesn't hide that drive.
  if [ "$name" = "$RUN_DISK" ] && [ "$name" != "$OS_DISK" ]; then
    case "$RUN_MNT" in /media/*|/run/media/*) echo "the drive MachineCheck runs from"; return ;; esac
  fi
}

linux_storage() {
  section "Storage"
  local run_info; run_info=$(linux_disk_of_dir "$(run_from_dir)")
  RUN_DISK=${run_info%% *}; RUN_MNT=${run_info#* }
  OS_DISK=$(linux_disk_of_dir /); OS_DISK=${OS_DISK%% *}
  local disks
  disks=$(lsblk -dn -o NAME,TYPE 2>/dev/null | awk '$2=="disk" && $1 !~ /^(zram|loop|ram)/ {print $1}')
  if [ -z "$disks" ]; then skip "no physical disks found"; return; fi
  local name
  for name in $disks; do
    local dev="/dev/$name" size tran model rota sysmodel sysfw
    size=$(lsblk -dn -o SIZE "$dev" 2>/dev/null | trim)
    tran=$(lsblk -dn -o TRAN "$dev" 2>/dev/null | trim)
    model=$(lsblk -dn -o MODEL "$dev" 2>/dev/null | trim)
    rota=$(lsblk -dn -o ROTA "$dev" 2>/dev/null | trim)
    group "$dev"
    kv "  Model" "$model"
    kv "  Size" "$size"
    case "$name" in mmcblk*) [ -z "$tran" ] && tran=mmc ;; esac
    kv "  Interface" "${tran:-?}"
    local why; why=$(linux_removable_reason "$name" "$tran")
    if [ -n "$why" ]; then
      kv "  Removable" "yes, $why"
      info "$dev: $why, not part of this machine, so its health isn't checked"
      continue
    fi
    kv "  Type" "$([ "$rota" = 1 ] && echo 'spinning hard disk (HDD)' || echo 'solid-state (SSD)')"
    if [ "$rota" = 1 ]; then info "$dev is a spinning hard disk. Check it was advertised as HDD, not SSD"; fi

    if have smartctl && is_root; then
      check_smart "$dev"
    else
      # Without SMART access, sysfs still exposes model/firmware to normal users.
      sysfw=""
      if [ -r "/sys/block/$name/device/firmware_rev" ]; then sysfw=$(trim < "/sys/block/$name/device/firmware_rev")
      elif [ -r "/sys/block/$name/device/rev" ]; then sysfw=$(trim < "/sys/block/$name/device/rev"); fi
      kv "  Firmware" "${sysfw:-?}"
      is_generic_disk "$model" && warn "$dev: generic/unbranded drive name \"$model\". Usually an aftermarket replacement, not the factory drive"
      if have smartctl; then skip "$dev: drive health and usage hours need root (re-run with sudo)"
      else skip "$dev: smartctl not installed (package: smartmontools), so drive health and usage hours are unavailable"; fi
    fi
  done
  printf '\n  Mounted filesystems:\n'
  df -h -x tmpfs -x devtmpfs -x squashfs -x overlay -x efivarfs 2>/dev/null | sed 's/^/    /'
  info "To catch fake-capacity drives, a full write/verify test (e.g. f3) is needed. This script doesn't write, so it can't test that"
}

# Scans the kernel log for the drive problems SMART cannot see: the drive
# freezing (command timeouts, link resets), plus read errors and filesystem
# damage. On Hibachi this caught ~50 freezes on a drive whose SMART said PASSED.
linux_disk_log() {
  section "Disk error history (system logs)"
  local log="" src=""
  if have journalctl; then
    log=$(journalctl _TRANSPORT=kernel --no-pager -q -o short-iso 2>/dev/null)
    src="kernel log, all saved boots"
  fi
  if [ -z "$log" ]; then
    log=$(dmesg 2>/dev/null); src="kernel messages, current boot only"
  fi
  if [ -z "$log" ]; then skip "kernel log not readable (re-run with sudo)"; return; fi

  local stats
  stats=$(printf '%s\n' "$log" | awk '
    /kernel: Linux version/ { boots++; if (first == "") first = substr($1, 1, 10) }
    /ata[0-9.]+: exception Emask|nvme[0-9]+: I\/O .*timeout|nvme[0-9]+: controller is down|nvme[0-9]+: resetting controller/ {
      stall++; hit[boots] = 1; d = substr($1, 1, 10); if (fs == "") fs = d; ls = d }
    /hard resetting link/ { reset++ }
    /I\/O error, dev / { io++ }
    /[{ ]UNC[ }]|Medium Error|media error|Unrecovered read error/ { media++ }
    /EXT4-fs error|XFS .*([Cc]orrupt|error)|BTRFS (error|critical)|Journal has aborted|F2FS-fs.*error/ { fserr++ }
    END {
      n = 0; for (k in hit) n++
      if (boots == 0) boots = 1
      printf "%d %d %d %d %d %d %d %s %s %s\n", boots, stall, n, reset, io, media, fserr,
        (first == "" ? "-" : first), (fs == "" ? "-" : fs), (ls == "" ? "-" : ls)
    }')
  local boots stall nb reset io media fserr first fs ls
  set -- $stats
  boots=$1; stall=$2; nb=$3; reset=$4; io=$5; media=$6; fserr=$7; first=$8; fs=$9; ls=${10}

  kv "Searched" "$src"
  [ "$first" != "-" ] && kv "Log covers" "$boots boot(s) since $first"
  kv "Drive freezes/timeouts" "$stall$([ "$stall" -gt 0 ] && printf ' in %s boot(s), %s to %s' "$nb" "$fs" "$ls")"
  kv "Link resets" "$reset"
  kv "I/O errors" "$io"
  kv "Bad-sector errors" "$media"
  kv "Filesystem errors" "$fserr"

  if [ "$media" -gt 0 ]; then fail "the drive reported $media unreadable-sector errors. Back up and replace it"; fi
  if [ "$fserr" -gt 0 ]; then fail "$fserr filesystem errors (journal aborted / corruption). Back up now, then check the filesystem"; fi
  if [ "$stall" -ge 10 ]; then
    fail "the drive stopped responding $stall times. SMART can't see this; it points to the drive's controller/firmware, its connector, or power management"
  elif [ "$stall" -gt 0 ]; then
    warn "the drive stopped responding $stall time(s). Watch for more; SMART won't show it"
  fi
  if [ "$stall" = 0 ] && [ "$media" = 0 ] && [ "$fserr" = 0 ]; then
    ok "no disk freezes, read errors or filesystem errors in the logs"
  fi
  info "Logs only cover this OS installation. A freshly installed system has no history, so a clean result there proves little"
}

linux_gpu() {
  section "Graphics"
  if have lspci; then
    local lines; lines=$(lspci -nn 2>/dev/null | grep -Ei 'vga|3d controller|display controller')
    if [ -n "$lines" ]; then printf '%s\n' "$lines" | sed 's/^/  /'; else skip "no GPU found by lspci"; fi
  else
    local c
    for c in /sys/class/drm/card[0-9]; do
      [ -r "$c/device/vendor" ] && printf '  %s: PCI ID [%s:%s]\n' "${c##*/}" "$(sed 's/0x//' "$c/device/vendor")" "$(sed 's/0x//' "$c/device/device")"
    done
    info "install pciutils (lspci) for GPU names"
  fi
  if have nvidia-smi; then
    nvidia-smi --query-gpu=name,memory.total,vbios_version,pci.device_id --format=csv,noheader 2>/dev/null \
      | while IFS=',' read -r n m vb id; do
          printf '  %-24s %s,%s VRAM, vBIOS%s, device ID%s\n' "NVIDIA driver:" "$n" "$m" "$vb" "$id"
        done
  fi
  info "The [vendor:device] ID identifies the real chip. If the name doesn't match the advertised GPU, check the ID at https://pci-ids.ucw.cz"
  info "Relabelled fake GPUs exist, so compare VRAM size and a benchmark score with the real model's"
}

linux_battery() {
  section "Battery"
  local found=0 b
  for b in /sys/class/power_supply/BAT* /sys/class/power_supply/battery; do
    [ -d "$b" ] || continue
    found=1
    local full design cycles mfr model unit=""
    if [ -r "$b/energy_full" ]; then full=$(cat "$b/energy_full"); design=$(cat "$b/energy_full_design" 2>/dev/null); unit=Wh
    elif [ -r "$b/charge_full" ]; then full=$(cat "$b/charge_full"); design=$(cat "$b/charge_full_design" 2>/dev/null); unit=Ah
    else full=""; design=""; fi
    cycles=$(cat "$b/cycle_count" 2>/dev/null)
    mfr=$(trim < "$b/manufacturer" 2>/dev/null); model=$(trim < "$b/model_name" 2>/dev/null)
    group "${b##*/}"
    kv "  Maker / model" "$mfr $model"
    if [ -n "$full" ] && [ -n "$design" ] && [ "$design" -gt 0 ]; then
      local pct=$((full * 100 / design))
      kv "  Design capacity" "$(awk -v x="$design" 'BEGIN{printf "%.1f", x/1e6}') $unit"
      kv "  Full-charge capacity" "$(awk -v x="$full" 'BEGIN{printf "%.1f", x/1e6}') $unit"
      kv "  Health" "${pct}%"
      if   [ "$pct" -gt 105 ]; then info "capacity above design: new cell, uncalibrated gauge, or a non-original battery"
      elif [ "$pct" -ge 80 ];  then ok "battery health ${pct}%"
      elif [ "$pct" -ge 60 ];  then warn "battery health ${pct}%, noticeably worn"
      else fail "battery health ${pct}%, needs replacement soon"; fi
    else
      skip "battery capacity not reported"
    fi
    if [ -n "$cycles" ] && [ "$cycles" -gt 0 ]; then
      kv "  Charge cycles" "$cycles"
      [ "$cycles" -gt 10 ] && info "$cycles charge cycles. A new machine is typically under ~10"
    fi
  done
  [ $found = 0 ] && info "no battery (desktop, or battery not detected)"
}

linux_security() {
  section "Firmware & security"
  if [ -d /sys/firmware/efi ]; then
    kv "Boot mode" "UEFI"
    local sb=""
    if have mokutil; then sb=$(mokutil --sb-state 2>/dev/null | head -1)
    else
      local f; f=$(ls /sys/firmware/efi/efivars/SecureBoot-* 2>/dev/null | head -1)
      if [ -n "$f" ] && [ -r "$f" ]; then
        case "$(od -An -t u1 "$f" | awk '{print $NF}')" in 1) sb="SecureBoot enabled" ;; 0) sb="SecureBoot disabled" ;; esac
      fi
    fi
    kv "Secure Boot" "${sb:-(unknown)}"
  else
    kv "Boot mode" "Legacy BIOS"
    info "booted in legacy mode. Modern machines normally use UEFI"
  fi
  if [ -d /sys/class/tpm/tpm0 ]; then
    local tv; tv=$(cat /sys/class/tpm/tpm0/tpm_version_major 2>/dev/null)
    kv "TPM" "present${tv:+ (version $tv.x)}"
  else
    kv "TPM" "not detected (may be disabled in BIOS)"
  fi
  info "Also check in the BIOS setup that there is no supervisor/admin password you weren't given"
}

linux_os() {
  section "Operating system"
  local pretty; pretty=$(. /etc/os-release 2>/dev/null; printf '%s' "${PRETTY_NAME:-}")
  kv "Distribution" "$pretty"
  kv "Kernel" "$(uname -r)"
}

# ======================================================================= macOS
sp_field() { printf '%s\n' "$1" | awk -v k="$2" '{ line=$0; sub(/^[ \t]+/, "", line) } index(line, k ": ")==1 { sub(/^[^:]*: */, "", line); print line; exit }'; }

mac_identity() {
  section "System identity"
  local hw; hw=$(system_profiler SPHardwareDataType 2>/dev/null)
  MAC_HW="$hw"
  local serial; serial=$(sp_field "$hw" "Serial Number (system)")
  kv "Manufacturer" "Apple"
  kv "Model" "$(sp_field "$hw" "Model Name")"
  kv "Model identifier" "$(sp_field "$hw" "Model Identifier")"
  local mn; mn=$(sp_field "$hw" "Model Number"); [ -n "$mn" ] && kv "Model number" "$mn"
  kv "Serial number" "$(mask "$serial")"
  kv "Firmware" "$(sp_field "$hw" "System Firmware Version")"
  if is_placeholder "$serial"; then warn "serial number missing. Genuine Macs always report one (logic board may be replaced)"
  else ok "serial number present"; fi
  local al; al=$(sp_field "$hw" "Activation Lock Status")
  if [ -n "$al" ]; then
    kv "Activation Lock" "$al"
    case "$(lower "$al")" in *enabled*) warn "Activation Lock is ON. If you are buying, the seller must sign out of Find My first or the Mac can be locked to their Apple ID" ;; esac
  fi
  info "Verify at the manufacturer: $(warranty_url apple)"
  info "The serial should come back as this exact model"
}

mac_cpu() {
  section "CPU"
  kv "Model" "$(sysctl -n machdep.cpu.brand_string 2>/dev/null)"
  kv "Cores / threads" "$(sysctl -n hw.physicalcpu 2>/dev/null) / $(sysctl -n hw.logicalcpu 2>/dev/null)"
}

mac_ram() {
  section "Memory"
  local bytes; bytes=$(sysctl -n hw.memsize 2>/dev/null)
  kv "Installed" "$(awk -v b="$bytes" 'BEGIN{printf "%.0f GB", b/1073741824}')"
  system_profiler SPMemoryDataType 2>/dev/null \
    | grep -E '^\s*(BANK|DIMM|Size|Type|Speed|Manufacturer|Part Number|Status|Upgradeable Memory|Memory):' \
    | sed 's/^ */    /'
}

mac_storage() {
  section "Storage"
  local disks; disks=$(diskutil list physical 2>/dev/null | awk '/^\/dev\/disk[0-9]+ /{print $1}')
  [ -z "$disks" ] && { skip "no physical disks listed by diskutil"; return; }
  # Whole disk (e.g. disk4) of the folder MachineCheck runs from, and of the system.
  local run_disk os_disk part
  part=$(df "$(run_from_dir)" 2>/dev/null | awk 'NR==2 {print $1}')
  run_disk=$(sp_field "$(diskutil info "$part" 2>/dev/null)" "Part of Whole")
  part=$(df / 2>/dev/null | awk 'NR==2 {print $1}')
  os_disk=$(sp_field "$(diskutil info "$part" 2>/dev/null)" "Part of Whole")
  local dev
  for dev in $disks; do
    local di; di=$(diskutil info "$dev" 2>/dev/null)
    local proto loc why=""
    proto=$(sp_field "$di" "Protocol"); loc=$(sp_field "$di" "Device Location")
    group "$dev"
    kv "  Model" "$(sp_field "$di" "Device / Media Name")"
    kv "  Size" "$(sp_field "$di" "Disk Size" | sed 's/ (.*//')"
    kv "  Interface" "$proto"
    kv "  Location" "$loc"
    case "$proto" in
      *"Secure Digital"*|SD*) why="SD card" ;;
      USB*) why="USB drive" ;;
    esac
    if [ -z "$why" ]; then
      if [ "$(sp_field "$di" "Removable Media")" = Removable ]; then why="removable media"
      elif [ "$loc" = External ]; then why="external drive"
      elif [ "${dev#/dev/}" = "$run_disk" ] && [ "$run_disk" != "$os_disk" ]; then why="the drive MachineCheck runs from"; fi
    fi
    if [ -n "$why" ]; then
      kv "  Removable" "yes, $why"
      info "$dev: $why, not part of this machine, so its health isn't checked"
      continue
    fi
    kv "  Solid state" "$(sp_field "$di" "Solid State")"
    local smart; smart=$(sp_field "$di" "SMART Status")
    case "$smart" in
      Verified) ok "$dev: SMART status Verified" ;;
      Failing) fail "$dev: SMART status FAILING (back up data, replace drive)" ;;
      *) info "$dev: SMART status: ${smart:-not reported}" ;;
    esac
    if have smartctl; then check_smart "$dev"
    else info "install smartmontools (brew install smartmontools) for usage hours and wear"; fi
  done
}

mac_disk_log() {
  section "Disk error history (system logs, last 7 days)"
  info "searching the macOS log, this can take a minute..."
  local out n
  out=$(log show --last 7d --style syslog --predicate 'process == "kernel" AND (eventMessage CONTAINS[c] "I/O error" OR eventMessage CONTAINS[c] "media error" OR (eventMessage CONTAINS[c] "nvme" AND eventMessage CONTAINS[c] "timeout") OR (eventMessage CONTAINS[c] "apfs" AND eventMessage CONTAINS[c] "corrupt"))' 2>/dev/null \
    | grep -E '^[0-9]{4}-')
  n=$(printf '%s' "$out" | grep -c . | tr -d ' ')
  kv "Disk-related kernel errors" "$n"
  if [ "$n" = 0 ]; then ok "no disk errors in the last 7 days of logs"; return; fi
  printf '%s\n' "$out" | head -3 | cut -c1-160 | sed 's/^/    /'
  if printf '%s' "$out" | grep -qi 'media error\|corrupt'; then fail "the logs show disk media errors or filesystem corruption. Back up and investigate"
  else warn "$n disk-related kernel errors in the last 7 days"; fi
}

mac_gpu() {
  section "Graphics"
  system_profiler SPDisplaysDataType 2>/dev/null \
    | grep -E '^\s*(Chipset Model|Type|Bus|VRAM.*|Total Number of Cores|Vendor|Device ID):' \
    | sed 's/^ */    /'
}

mac_battery() {
  section "Battery"
  local pw; pw=$(system_profiler SPPowerDataType 2>/dev/null)
  local cycles cond maxcap
  cycles=$(sp_field "$pw" "Cycle Count"); cond=$(sp_field "$pw" "Condition"); maxcap=$(sp_field "$pw" "Maximum Capacity")
  if [ -z "$cycles" ] && [ -z "$cond" ]; then info "no battery (desktop Mac)"; return; fi
  if [ -z "$maxcap" ]; then
    # Older macOS: work it out from the battery controller.
    maxcap=$(ioreg -rn AppleSmartBattery 2>/dev/null | awk -F' = ' '
      /"DesignCapacity" =/ {d=$2} /"AppleRawMaxCapacity" =/ {m=$2}
      END { if (d > 0 && m > 0) printf "%d%%", m*100/d }')
  fi
  kv "Condition" "$cond"
  kv "Maximum capacity" "${maxcap:-?}"
  kv "Charge cycles" "$cycles"
  local pct; pct=$(num "$maxcap")
  if [ -n "$pct" ]; then
    if   [ "$pct" -ge 80 ]; then ok "battery health ${pct}%"
    elif [ "$pct" -ge 60 ]; then warn "battery health ${pct}%, noticeably worn"
    else fail "battery health ${pct}%, needs replacement soon"; fi
  fi
  case "$(lower "$cond")" in normal|"") ;; *) warn "macOS reports battery condition: $cond" ;; esac
  [ -n "$cycles" ] && [ "$cycles" -gt 10 ] && info "$cycles charge cycles. A new Mac is typically under ~10"
}

mac_security() {
  section "Firmware & security"
  local enr; enr=$(profiles status -type enrollment 2>/dev/null)
  if [ -n "$enr" ]; then
    printf '%s\n' "$enr" | sed 's/^/    /'
    if printf '%s' "$enr" | grep -qiE '(enrolled via dep|mdm enrollment): *yes'; then
      warn "this Mac is enrolled in an organisation's device management (MDM/DEP). A company can lock or reclaim it, so if buying, the seller must have it released"
    else ok "not enrolled in device management (MDM)"; fi
  fi
  have csrutil && kv "System Integrity Prot." "$(csrutil status 2>/dev/null | sed 's/^System Integrity Protection status: //')"
}

mac_os() {
  section "Operating system"
  kv "macOS" "$(sw_vers -productVersion 2>/dev/null) ($(sw_vers -buildVersion 2>/dev/null))"
}

# ======================================================================== main
if [ "$JSON" = 1 ]; then
  printf '{"type":"start","tool":"machine-check","version":"%s","os":"%s","host":"%s","time":"%s","root":%s,"redacted":%s}\n' \
    "$VERSION" "$(uname -s)" "$(jstr "$(hostname 2>/dev/null | cut -d. -f1)")" "$(date '+%Y-%m-%dT%H:%M:%S%z')" \
    "$(is_root && echo true || echo false)" "$([ "$REDACT" = 1 ] && echo true || echo false)"
else
  printf '%smachine-check %s%s  |  %s  |  %s\n' "$C_B" "$VERSION" "$C_N" "$(uname -s)" "$(date '+%Y-%m-%d %H:%M')"
  printf 'Read-only: this script does not modify anything.\n'
fi

case "$(uname -s)" in
  Linux)
    is_root || info "Not running as root: RAM modules, disk SMART and the serial number will be skipped. For full results: sudo $0"
    linux_identity; linux_cpu; linux_ram; linux_storage; linux_disk_log; linux_gpu; linux_battery; linux_security; linux_os ;;
  Darwin)
    mac_identity; mac_cpu; mac_ram; mac_storage; mac_disk_log; mac_gpu; mac_battery; mac_security; mac_os ;;
  *)
    echo "Unsupported OS: $(uname -s). On Windows use machine-check.ps1." >&2; exit 64 ;;
esac

if [ "$JSON" = 1 ]; then
  printf '{"type":"summary","ok":%d,"warn":%d,"fail":%d}\n' "$N_OK" "$N_WARN" "$N_FAIL"
else
  section "Summary"
  printf '  %s%d ok%s, %s%d warning(s)%s, %s%d failure(s)%s\n' "$C_G" "$N_OK" "$C_N" "$C_Y" "$N_WARN" "$C_N" "$C_R" "$N_FAIL" "$C_N"
  [ -n "$ISSUES" ] && printf '%s' "$ISSUES"
  cat <<'EOF'

  This report shows what the hardware and firmware claim about themselves.
  To confirm a machine is genuine and as advertised:
    1. Enter the serial number on the manufacturer's warranty/support site and
       check that it returns this exact model and, where shown, the original
       (as-shipped) configuration: RAM, drive, GPU.
    2. Compare every value above with the listing or invoice.
    3. Inspect physically: screws, seals, labels and the serial sticker should
       match what the firmware reports.
EOF

fi

[ "$SAVE" = 1 ] && printf '\n  Report saved to %s\n' "$REPORT_FILE"

[ "$N_FAIL" -gt 0 ] && exit 2
[ "$N_WARN" -gt 0 ] && exit 1
exit 0
