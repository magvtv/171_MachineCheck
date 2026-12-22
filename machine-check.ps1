<#
.SYNOPSIS
    machine-check: read-only hardware sanity check for Windows.

.DESCRIPTION
    Reports what the machine's firmware and components say about themselves
    (identity, CPU, RAM, storage health, GPU, battery, Windows licence,
    organisation enrolment, firmware security) and flags what usually means
    "used", "parts swapped", "pirated activation" or "not what the listing
    claims". Nothing on the system is modified. A temporary battery report is
    written to %TEMP% and deleted straight away.

    Run from an elevated (Administrator) PowerShell for complete results:
        powershell -ExecutionPolicy Bypass -File .\machine-check.ps1

    Exit code: 0 = no issues, 1 = warnings only, 2 = at least one failure.

.PARAMETER Redact
    Replace serial numbers with [redacted] (use before sharing a report).

.PARAMETER NoColor
    Plain output.

.PARAMETER Json
    Machine-readable output: one JSON event per line (used by the MachineCheck
    terminal app).

.PARAMETER Save
    Also write the report to reports\ next to this script (e.g. on the USB
    stick you run it from), so nothing is left on the machine being checked.
#>
[CmdletBinding()]
param(
    [switch]$Redact,
    [switch]$NoColor,
    [switch]$Save,
    [switch]$Json
)

$ErrorActionPreference = 'SilentlyContinue'
$Version = '0.2.0-dev'
if ($Json) {
    if ($Save) { Write-Error '-Json and -Save cannot be combined'; exit 64 }
    $NoColor = $true
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
}

# ---------------------------------------------------------------- output ---
$script:NOk = 0; $script:NWarn = 0; $script:NFail = 0
$script:Issues = New-Object System.Collections.Generic.List[string]

# In -Json mode every helper prints one JSON object per line instead of text.
# Lines printed any other way pass through as plain text, and the app shows
# them inside the current section.
function Emit($obj) { Write-Host ($obj | ConvertTo-Json -Compress) }
$TagLevels = @{ ' OK ' = 'ok'; 'WARN' = 'warn'; 'FAIL' = 'fail'; 'INFO' = 'info'; 'SKIP' = 'skip' }

function Write-Tag([string]$Tag, [string]$Color, [string]$Msg) {
    if ($Json) { Emit ([ordered]@{ type = 'check'; level = $TagLevels[$Tag]; msg = $Msg }); return }
    if ($NoColor) { Write-Host "  [$Tag] $Msg"; return }
    Write-Host '  [' -NoNewline
    Write-Host $Tag -ForegroundColor $Color -NoNewline
    Write-Host "] $Msg"
}
function Ok($m)   { $script:NOk++;   Write-Tag ' OK ' Green $m }
function Warn($m) { $script:NWarn++; $script:Issues.Add("  WARN  $m"); Write-Tag 'WARN' Yellow $m }
function Fail($m) { $script:NFail++; $script:Issues.Add("  FAIL  $m"); Write-Tag 'FAIL' Red $m }
function Info($m) { Write-Tag 'INFO' Cyan $m }
function Skip($m) { Write-Tag 'SKIP' DarkGray $m }
function KV($k, $v) {
    if ([string]::IsNullOrWhiteSpace("$v")) { $v = '(unknown)' }
    if ($Json) {
        $key = "$k"; $trimmed = $key.TrimStart(' ')
        Emit ([ordered]@{ type = 'kv'; key = $trimmed; value = "$v"; indent = [int](($key.Length - $trimmed.Length) / 2) })
        return
    }
    Write-Host ('  {0,-26} {1}' -f ("$k" + ':'), "$v")
}
function Section($t) {
    if ($Json) { Emit ([ordered]@{ type = 'section'; title = "$t" }); return }
    Write-Host ''
    if ($NoColor) { Write-Host "== $t ==" } else { Write-Host "== $t ==" -ForegroundColor Cyan }
}
function Group($t) {   # a sub-heading inside a section, e.g. one disk or one battery
    if ($Json) { Emit ([ordered]@{ type = 'group'; title = "$t" }); return }
    Write-Host ''
    if ($NoColor) { Write-Host "  $t" } else { Write-Host "  $t" -ForegroundColor Cyan }
}

# --------------------------------------------------------------- helpers ---
function Mask($s) { if ($Redact -and "$s".Trim()) { '[redacted]' } else { "$s".Trim() } }
function GB($bytes) { '{0:N2} GB' -f ($bytes / 1GB) }

$Placeholders = @('', 'to be filled by o.e.m.', 'to be filled by oem', 'default string',
    'system product name', 'system manufacturer', 'system serial number', 'system version',
    'not applicable', 'not specified', 'none', 'n/a', 'na', '0', '00000000', '0000000000',
    '0123456789', '123456789', '1234567890', 'oem', 'o.e.m.', 'invalid', 'chassis serial number',
    'base board serial number', 'type1productconfigid', 'sku', 'x.x', 'unknown')
function Test-Placeholder($v) { $Placeholders -contains "$v".Trim().ToLower() }

function Test-GenericDisk($name) {
    $v = "$name".Trim().ToLower()
    if ($v -eq '' -or $v -like '*generic*') { return $true }
    return $v -match '^(m\.?2|ssd|nvme|sata|msata|disk|ngff)[ _-]*(ssd|nvme)?[ _-]*[0-9]*[ ]?(g|gb|t|tb)?$'
}

function Test-MajorBrand($v) {
    "$v".ToLower() -match 'lenovo|dell|^hp$|^hp |hewlett|apple|asus|acer|micro-star|^msi|microsoft|razer|samsung|huawei|gigabyte|toshiba|dynabook|fujitsu|lg electronics|xiaomi|framework'
}

function Get-WarrantyUrl($v) {
    $v = "$v".ToLower()
    if ($v -match 'lenovo')        { return 'https://pcsupport.lenovo.com  (enter the serial number)' }
    if ($v -match 'dell')          { return 'https://www.dell.com/support  (the serial number is the Service Tag)' }
    if ($v -match '^hp|hewlett')   { return 'https://support.hp.com/checkwarranty' }
    if ($v -match 'asus')          { return 'https://www.asus.com/support/' }
    if ($v -match 'microsoft')     { return 'https://support.microsoft.com  (Surface: sign in and register by serial)' }
    return $null
}

# Judges whether a drive is new from hours AND power cycles, not hours alone
# (same rule as machine-check.sh). Windows doesn't expose unsafe shutdowns or
# data written, so this is the partial version; smartctl gives the full one.
function Show-DriveHistory($label, [int64]$h, $cycles) {
    $cycled = $false
    if ($null -ne $cycles) {
        $c = [int64]$cycles
        $cycled = ($c -ge 50) -and ($c -ge (($h + 1) * 3))
        $why = "$c power cycles in $h hours (about {0} per hour; normal use is under 1)" -f [int64][math]::Floor($c / [math]::Max($h, 1))
    }
    if ($h -gt 50) {
        Info ("${label}: $h power-on hours (~{0} days). A brand-new drive shows under ~50 h, so this one has been used" -f [int]($h / 24))
        if ($cycled) { Info "${label}: usage pattern: $why" }
        return
    }
    if ($cycled) {
        Warn "${label}: low hours but NOT a new drive: $why. Typical of a drive pulled from another machine, returned, or used in a test or imaging rig. If it was sold as new, that's grounds for a refund or a sealed replacement"
        return
    }
    if ($null -ne $cycles) { Ok "${label}: usage consistent with a new drive ($h hours, $cycles power cycles)" }
    else {
        Ok "${label}: $h power-on hours (consistent with a new drive)"
        Info "${label}: Windows doesn't report power cycles for this drive, so only the hours could be checked. smartctl -a (smartmontools) shows power cycles, unsafe shutdowns and data written"
    }
}

$IsAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)

# ================================================================ checks ===
function Check-Identity {
    Section 'System identity'
    $script:CS = Get-CimInstance Win32_ComputerSystem
    $csp  = Get-CimInstance Win32_ComputerSystemProduct
    $bios = Get-CimInstance Win32_BIOS
    $bb   = Get-CimInstance Win32_BaseBoard
    $encl = Get-CimInstance Win32_SystemEnclosure

    $vendor = "$($CS.Manufacturer)".Trim()
    KV 'Manufacturer' $vendor
    if ($vendor -match 'lenovo') {
        KV 'Model' $csp.Version
        KV 'Machine type (MTM)' $CS.Model
    } else {
        KV 'Model' $CS.Model
        if ($csp.Version) { KV 'Version' $csp.Version }
    }
    if ($CS.SystemFamily)    { KV 'Family' $CS.SystemFamily }
    if ($CS.SystemSKUNumber) { KV 'SKU' $CS.SystemSKUNumber }
    $serial = "$($bios.SerialNumber)".Trim()
    KV 'Serial number' (Mask $serial)
    KV 'Mainboard' "$($bb.Manufacturer) $($bb.Product)"
    $biosDate = if ($bios.ReleaseDate) { $bios.ReleaseDate.ToString('yyyy-MM-dd') } else { '' }
    KV 'BIOS / UEFI' "$($bios.SMBIOSBIOSVersion) ($biosDate)"
    $chassisNames = @{ 3='Desktop'; 4='Low-profile desktop'; 6='Mini tower'; 7='Tower'; 8='Portable'; 9='Laptop';
        10='Notebook'; 13='All-in-one'; 14='Sub-notebook'; 30='Tablet'; 31='Convertible (2-in-1)';
        32='Detachable'; 35='Mini PC'; 36='Stick PC' }
    if ($encl.ChassisTypes) {
        $ct = [int]$encl.ChassisTypes[0]
        $name = $chassisNames[$ct]; if (-not $name) { $name = "type $ct" }
        KV 'Chassis' $name
    }

    if ("$vendor $($CS.Model)" -match 'vmware|virtualbox|innotek|qemu|kvm|xen|parallels|virtual machine') {
        Warn 'running inside a virtual machine. Results describe the VM, not real hardware'
    }
    if ((Test-Placeholder $vendor) -or (Test-Placeholder $CS.Model)) {
        Warn 'manufacturer/model fields contain factory placeholders. Normal for a self-built PC, a red flag for a branded laptop'
    } else { Ok 'manufacturer and model fields are filled in' }
    if (Test-Placeholder $serial) {
        if (Test-MajorBrand $vendor) { Warn 'serial number is blank/placeholder. Branded machines ship with a real serial (board may have been replaced)' }
        else { Info 'serial number is blank/placeholder (common on self-built PCs)' }
    } else { Ok 'serial number present' }
    if ((Test-MajorBrand $vendor) -and $bb.Manufacturer) {
        $a = ($vendor.ToLower() -split '\s+')[0]; $b = ("$($bb.Manufacturer)".Trim().ToLower() -split '\s+')[0]
        if ($a -ne $b) { Warn "system vendor ($vendor) and mainboard vendor ($($bb.Manufacturer)) differ. Unusual for a branded machine" }
    }
    $url = Get-WarrantyUrl $vendor
    if ($url) {
        Info "Verify at the manufacturer: $url"
        Info "The serial should come back as this exact model; compare its as-shipped config with what's installed"
    }
}

function Check-Cpu {
    Section 'CPU'
    $cpus = @(Get-CimInstance Win32_Processor)
    foreach ($c in $cpus) {
        KV 'Model' "$($c.Name)".Trim()
        KV 'Cores / threads' "$($c.NumberOfCores) / $($c.NumberOfLogicalProcessors)"
    }
    Info 'Compare with the advertised CPU. The model name comes from the chip itself and is hard to fake'
}

function Check-Memory {
    Section 'Memory'
    $usable = [int64]$CS.TotalPhysicalMemory
    KV 'Usable by Windows' (GB $usable)
    $mods = @(Get-CimInstance Win32_PhysicalMemory)
    if ($mods.Count -eq 0) { Skip 'firmware reported no memory modules'; return }

    $typeNames = @{ 20='DDR'; 21='DDR2'; 24='DDR3'; 26='DDR4'; 27='LPDDR'; 28='LPDDR2'; 29='LPDDR3';
        30='LPDDR4'; 34='DDR5'; 35='LPDDR5' }
    $ffNames = @{ 8='DIMM'; 12='SODIMM'; 0='unknown' }
    $i = 0; $installed = [int64]0; $slower = $false
    foreach ($m in $mods) {
        $i++
        $installed += [int64]$m.Capacity
        $t = $typeNames[[int]$m.SMBIOSMemoryType]; if (-not $t) { $t = "type $($m.SMBIOSMemoryType)" }
        $ff = $ffNames[[int]$m.FormFactor]; if (-not $ff) { $ff = "form factor $($m.FormFactor)" }
        $cfg = if ($m.ConfiguredClockSpeed) { $m.ConfiguredClockSpeed } else { '?' }
        Write-Host ('  {0,-26} {1} {2}, rated {3} MT/s, running {4} MT/s, {5} {6} [{7}]' -f `
            "Module $i ($($m.DeviceLocator)):", (GB $m.Capacity), $t, $m.Speed, $cfg,
            "$($m.Manufacturer)".Trim(), "$($m.PartNumber)".Trim(), $ff)
        if ($m.ConfiguredClockSpeed -and $m.Speed -and ($m.ConfiguredClockSpeed -lt $m.Speed)) { $slower = $true }
    }
    KV 'Installed (firmware)' ("{0:N0} GB in {1} module(s)" -f ($installed / 1GB), $mods.Count)
    if ($installed -gt 0) {
        $reserved = $installed - $usable
        $pct = [int](100 * $reserved / $installed)
        KV 'Reserved by firmware/GPU' ("{0} ({1}%)" -f (GB $reserved), $pct)
        if ($pct -gt 25) { Warn "$pct% of installed RAM is hidden from Windows. Check BIOS graphics memory setting" }
        else { Ok "installed vs usable RAM difference is normal ($pct%)" }
    }
    $parts = @($mods | ForEach-Object { "$($_.PartNumber)".Trim() } | Sort-Object -Unique)
    if ($parts.Count -gt 1) { Warn 'modules have different part numbers. Fine on a used PC, unexpected on a new one (RAM was replaced/added)' }
    elseif ($mods.Count -gt 1) { Ok "all $($mods.Count) modules are the same part (matched set)" }
    if ($mods.Count -eq 1) { Info 'single memory module = single-channel (slower graphics/gaming on integrated GPUs)' }
    if ($slower) { Info 'modules run below their rated speed. Normal when the CPU or board caps memory speed (or XMP/EXPO is off on desktops)' }
}

function Check-Storage {
    Section 'Storage'
    $disks = @(Get-PhysicalDisk | Sort-Object DeviceId)
    if ($disks.Count -eq 0) {
        # Very old Windows: fall back to WMI.
        foreach ($d in @(Get-CimInstance Win32_DiskDrive)) {
            Write-Host ''; Write-Host "  $($d.DeviceID)"
            KV '  Model' $d.Model; KV '  Size' (GB $d.Size); KV '  Interface' $d.InterfaceType
            KV '  Firmware' $d.FirmwareRevision; KV '  Status' $d.Status
            if (Test-GenericDisk $d.Model) { Warn "$($d.Model): generic/unbranded drive name. Usually an aftermarket replacement" }
        }
        return
    }
    # Disk number of the drive MachineCheck runs from, if Windows calls that
    # drive removable (USB sticks, SD cards). The app passes its folder in
    # MC_RUN_FROM, because it runs this script from %TEMP%.
    $runFrom = if ($env:MC_RUN_FROM) { $env:MC_RUN_FROM } else { $PSScriptRoot }
    $runDisk = $null
    try {
        $letter = (Split-Path -Qualifier $runFrom).TrimEnd(':')
        $vol = Get-Volume -DriveLetter $letter -ErrorAction Stop
        if ("$($vol.DriveType)" -eq 'Removable') {
            $runDisk = "$((Get-Partition -DriveLetter $letter -ErrorAction Stop).DiskNumber)"
        }
    } catch { }
    foreach ($d in $disks) {
        $label = "Disk $($d.DeviceId)"
        Group $label
        KV '  Model' $d.FriendlyName
        KV '  Size' (GB $d.Size)
        KV '  Interface' $d.BusType
        $why = switch ("$($d.BusType)") {
            'USB' { 'USB drive' }
            'SD'  { 'SD card' }
            'MMC' { 'memory card' }
            default { if ($runDisk -and "$($d.DeviceId)" -eq $runDisk) { 'the drive MachineCheck runs from' } }
        }
        if ($why) {
            KV '  Removable' "yes, $why"
            Info "${label}: $why, not part of this machine, so its health isn't checked"
            continue
        }
        KV '  Type' $d.MediaType
        KV '  Firmware' $d.FirmwareVersion
        KV '  Serial' (Mask $d.SerialNumber)
        if ("$($d.MediaType)" -eq 'HDD') { Info "${label}: spinning hard disk. Check it was advertised as HDD, not SSD" }
        if (Test-GenericDisk $d.FriendlyName) {
            Warn "${label}: generic/unbranded drive name `"$($d.FriendlyName)`". Usually an aftermarket replacement, not the factory drive"
        }
        if (@('', '0', '1', '0000', 'v1.0') -contains "$($d.FirmwareVersion)".Trim().ToLower()) {
            Warn "${label}: firmware version `"$($d.FirmwareVersion)`" is a placeholder, typical of no-name drives"
        }
        switch ("$($d.HealthStatus)") {
            'Healthy'   { Ok "${label}: Windows reports health Healthy" }
            'Warning'   { Warn "${label}: Windows reports health WARNING" }
            'Unhealthy' { Fail "${label}: Windows reports health UNHEALTHY (back up data, replace drive)" }
            default     { Info "${label}: health status $($d.HealthStatus)" }
        }
        if (-not $IsAdmin) { Skip "${label}: wear and power-on hours need Administrator"; continue }
        $rc = $d | Get-StorageReliabilityCounter
        if (-not $rc) { Skip "${label}: drive does not report reliability counters"; continue }
        if ($null -ne $rc.PowerOnHours) { KV '  Power-on hours' $rc.PowerOnHours }
        if ($null -ne $rc.StartStopCycleCount) { KV '  Power cycles' $rc.StartStopCycleCount }
        if ($null -ne $rc.Temperature -and $rc.Temperature -gt 0) { KV '  Temperature' "$($rc.Temperature) C" }
        if ($null -ne $rc.Wear) {
            KV '  Life used' "$($rc.Wear)%"
            if ($rc.Wear -ge 100) { Fail "${label}: rated endurance fully used ($($rc.Wear)%)" }
            elseif ($rc.Wear -ge 80) { Warn "${label}: $($rc.Wear)% of rated endurance used" }
            else { Ok "${label}: $($rc.Wear)% of rated endurance used" }
        }
        if ($rc.ReadErrorsUncorrected -gt 0)  { Fail "${label}: $($rc.ReadErrorsUncorrected) uncorrected read errors" }
        if ($rc.WriteErrorsUncorrected -gt 0) { Fail "${label}: $($rc.WriteErrorsUncorrected) uncorrected write errors" }
        if ($null -ne $rc.PowerOnHours) { Show-DriveHistory $label ([int64]$rc.PowerOnHours) $rc.StartStopCycleCount }
    }
    if (Get-Command smartctl -ErrorAction SilentlyContinue) {
        Info 'smartctl found: for full SMART detail run  smartctl -a /dev/sda  (as Administrator)'
    } else {
        Info 'For full SMART detail (reallocated sectors etc.), install smartmontools or use CrystalDiskInfo'
    }
    Write-Host ''
    Write-Host '  Volumes:'
    Get-Volume | Where-Object { $_.DriveLetter -and $_.DriveType -eq 'Fixed' } | Sort-Object DriveLetter | ForEach-Object {
        Write-Host ('    {0}:  {1,-10} {2,10} total {3,10} free  {4}' -f $_.DriveLetter, $_.FileSystem, (GB $_.Size), (GB $_.SizeRemaining), $_.FileSystemLabel)
    }
    Info 'To catch fake-capacity drives, a full write/verify test (e.g. H2testw) is needed. This script does not write, so it cannot test that'
}

# Reads the System event log for the drive problems SMART cannot see: the drive
# freezing (controller resets / retried I/O), bad blocks and NTFS corruption.
function Check-DiskLog {
    Section 'Disk error history (System event log, last 90 days)'
    $since = (Get-Date).AddDays(-90)
    $events = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; Id = 7, 11, 51, 55, 129, 153, 157; StartTime = $since } |
        Where-Object { $_.ProviderName -match '^(disk|Ntfs|Microsoft-Windows-Ntfs|stor|iaStor|nvme|amd_?sata|secnvme|RST)' })
    $oldest = Get-WinEvent -LogName System -MaxEvents 1 -Oldest
    if ($oldest) { KV 'Log covers since' $oldest.TimeCreated.ToString('yyyy-MM-dd') }
    $count = { param($ids) @($events | Where-Object { $ids -contains $_.Id }).Count }
    $resets  = & $count @(129)
    $retried = & $count @(153)
    $bad     = & $count @(7)
    $ctrl    = & $count @(11, 51)
    $ntfs    = @($events | Where-Object { $_.Id -eq 55 -and $_.ProviderName -match 'Ntfs' }).Count
    $removed = & $count @(157)
    KV 'Drive resets (ID 129)' $resets
    KV 'Retried I/O (ID 153)' $retried
    KV 'Bad blocks (ID 7)' $bad
    KV 'Controller/paging (11, 51)' $ctrl
    KV 'NTFS corruption (ID 55)' $ntfs
    if ($removed -gt 0) { Info "$removed 'disk surprise removed' events (ID 157). Usually USB drives being unplugged" }

    $stalls = $resets + $retried
    if ($bad -gt 0)  { Fail "Windows logged $bad bad-block errors. Back up and replace the drive" }
    if ($ntfs -gt 0) { Fail "$ntfs NTFS corruption events. Back up now, then run a disk check" }
    if ($stalls -ge 10) { Fail "the drive stopped responding or needed retries $stalls times. SMART can't see this; it points to the drive's controller/firmware, connector or power management" }
    elseif ($stalls -gt 0) { Warn "the drive stopped responding or needed retries $stalls time(s). Watch for more" }
    if ($ctrl -gt 0) { Warn "$ctrl controller/paging errors on a disk" }
    if (($bad + $ntfs + $stalls + $ctrl) -eq 0) { Ok 'no disk freezes, bad blocks or NTFS corruption in the event log' }
    if ($events.Count -gt 0) {
        $last = $events | Sort-Object TimeCreated -Descending | Select-Object -First 1
        Info ("most recent: {0}  {1} event {2}" -f $last.TimeCreated.ToString('yyyy-MM-dd HH:mm'), $last.ProviderName, $last.Id)
    }
    Info 'Logs only cover this Windows installation. A freshly installed system has no history, so a clean result there proves little'
}

function Check-Gpu {
    Section 'Graphics'
    # Real VRAM lives in the driver's registry key (Win32_VideoController.AdapterRAM caps at 4 GB).
    $classKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
    $regVram = @{}
    Get-ChildItem $classKey | ForEach-Object {
        $p = Get-ItemProperty $_.PSPath
        $mem = $p.'HardwareInformation.qwMemorySize'
        if (-not $mem) { $mem = $p.'HardwareInformation.MemorySize' }
        if ($mem -is [byte[]]) {
            if ($mem.Length -ge 8) { $mem = [BitConverter]::ToUInt64($mem, 0) } else { $mem = [BitConverter]::ToUInt32($mem, 0) }
        }
        if ($p.DriverDesc -and $mem) { $regVram[$p.DriverDesc] = [int64]$mem }
    }
    foreach ($g in @(Get-CimInstance Win32_VideoController)) {
        $ids = ''
        if ($g.PNPDeviceID -match 'VEN_([0-9A-F]{4})&DEV_([0-9A-F]{4})') { $ids = "[$($Matches[1].ToLower()):$($Matches[2].ToLower())]" }
        $vram = $regVram["$($g.Name)"]; if (-not $vram) { $vram = [int64]$g.AdapterRAM }
        Write-Host ('  {0} {1}  VRAM {2}  driver {3}' -f $g.Name, $ids, (GB $vram), $g.DriverVersion)
    }
    if (Get-Command nvidia-smi -ErrorAction SilentlyContinue) {
        nvidia-smi --query-gpu=name,memory.total,vbios_version,pci.device_id --format=csv,noheader 2>$null | ForEach-Object {
            Write-Host "  NVIDIA driver: $_"
        }
    }
    Info 'The [vendor:device] ID identifies the real chip. If the name does not match the advertised GPU, look the ID up at https://pci-ids.ucw.cz'
    Info 'Relabelled fake GPUs exist, so compare VRAM size and a benchmark score (or GPU-Z) with the real model''s'
}

function Check-Battery {
    Section 'Battery'
    if (-not (Get-CimInstance Win32_Battery)) { Info 'no battery (desktop, or battery not detected)'; return }
    $tmp = Join-Path $env:TEMP ("machine-check-battery-{0}.xml" -f [guid]::NewGuid())
    try {
        powercfg /batteryreport /xml /output "$tmp" | Out-Null
        [xml]$x = Get-Content -LiteralPath $tmp -Raw
    } finally {
        Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue
    }
    $bats = @($x.BatteryReport.Batteries.Battery)
    if ($bats.Count -eq 0 -or -not $bats[0]) { Skip 'battery report unavailable'; return }
    foreach ($b in $bats) {
        Group "$($b.Id)"
        KV '  Maker / chemistry' "$($b.Manufacturer) $($b.Chemistry)"
        $design = [double]$b.DesignCapacity; $full = [double]$b.FullChargeCapacity
        KV '  Design capacity' ('{0:N1} Wh' -f ($design / 1000))
        KV '  Full-charge capacity' ('{0:N1} Wh' -f ($full / 1000))
        if ($design -gt 0) {
            $pct = [int](100 * $full / $design)
            KV '  Health' "$pct%"
            if ($pct -gt 105) { Info 'capacity above design: new cell, uncalibrated gauge, or a non-original battery' }
            elseif ($pct -ge 80) { Ok "battery health $pct%" }
            elseif ($pct -ge 60) { Warn "battery health $pct%, noticeably worn" }
            else { Fail "battery health $pct%, needs replacement soon" }
        }
        if ($b.CycleCount -and [int]$b.CycleCount -gt 0) {
            KV '  Charge cycles' $b.CycleCount
            if ([int]$b.CycleCount -gt 10) { Info "$($b.CycleCount) charge cycles. A new machine is typically under ~10" }
        }
    }
}

function Check-WindowsLicence {
    Section 'Windows licence'
    $os = Get-CimInstance Win32_OperatingSystem
    KV 'Edition' "$($os.Caption) $($os.Version)"
    $lic = Get-CimInstance SoftwareLicensingProduct -Filter "ApplicationId='55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL" |
        Select-Object -First 1
    if (-not $lic) { Warn 'no installed Windows product key found'; return }
    $statusNames = @{ 0='Unlicensed'; 1='Licensed'; 2='Initial grace period'; 3='Additional grace period';
        4='Non-genuine grace period'; 5='Notification (not activated)'; 6='Extended grace period' }
    $status = $statusNames[[int]$lic.LicenseStatus]
    $channel = if ($lic.ProductKeyChannel) { $lic.ProductKeyChannel } else { $lic.Description }
    KV 'Activation' $status
    KV 'Key channel' $channel
    if ([int]$lic.LicenseStatus -eq 1) { Ok 'Windows is activated' }
    elseif ([int]$lic.LicenseStatus -eq 4) { Fail 'Windows reports a NON-GENUINE licence' }
    else { Warn "Windows is not activated ($status)" }

    $kmsHost = "$($lic.KeyManagementServiceMachine)$($lic.DiscoveredKeyManagementServiceMachineName)"
    if ("$channel" -match 'GVLK|KMSCLIENT') {
        if ($CS.PartOfDomain) {
            Info 'activated through a KMS server. Normal for a company-managed PC (see enrolment below)'
        } else {
            Warn 'activated through KMS on a PC that is not in a company domain. This is the usual sign of an unofficial activator (KMSpico and similar). Expect it to lose activation'
        }
        if ($kmsHost) { KV 'KMS server' $kmsHost }
    }
    $svc = Get-CimInstance SoftwareLicensingService
    if ($svc.OA3xOriginalProductKey) {
        $desc = "$($svc.OA3xOriginalProductKeyDescription)".Trim()
        Ok "a Windows licence is embedded in the firmware (shipped with Windows from the factory)$(if ($desc) { ": $desc" })"
    } else {
        Info 'no Windows licence embedded in firmware (self-built PC, or a machine sold without Windows)'
    }
}

function Check-Enrolment {
    Section 'Organisation enrolment'
    KV 'Domain joined' $(if ($CS.PartOfDomain) { "yes ($($CS.Domain))" } else { 'no' })
    $ds = dsregcmd /status 2>$null
    $aad = [bool]($ds | Select-String 'AzureAdJoined\s*:\s*YES')
    $ent = [bool]($ds | Select-String 'EnterpriseJoined\s*:\s*YES')
    $tenant = ($ds | Select-String 'TenantName\s*:\s*(.+)$' | Select-Object -First 1)
    KV 'Microsoft Entra joined' $(if ($aad) { 'yes' } else { 'no' })
    if ($tenant) { KV 'Organisation' $tenant.Matches[0].Groups[1].Value.Trim() }
    if ($CS.PartOfDomain -or $aad -or $ent) {
        Warn 'this PC is joined to an organisation. If you are buying it, the owner must release it: company-managed devices (Autopilot/Intune) can re-lock themselves even after a reset'
    } else { Ok 'not joined to a company domain or Microsoft Entra ID' }
}

function Check-Security {
    Section 'Firmware & security'
    $sb = $null
    try { $sb = Confirm-SecureBootUEFI -ErrorAction Stop } catch { $sb = $_.Exception.Message }
    if ($sb -is [bool]) { KV 'Boot mode' 'UEFI'; KV 'Secure Boot' $(if ($sb) { 'enabled' } else { 'disabled' }) }
    elseif ("$sb" -match 'not supported') { KV 'Boot mode' 'Legacy BIOS'; Info 'booted in legacy mode. Modern machines normally use UEFI' }
    else { Skip 'Secure Boot state needs Administrator' }

    $tpm = Get-CimInstance -Namespace 'root/cimv2/Security/MicrosoftTpm' -ClassName Win32_Tpm
    if ($tpm) { KV 'TPM' ("present (spec {0})" -f ("$($tpm.SpecVersion)" -split ',')[0]) }
    elseif ($IsAdmin) { KV 'TPM' 'not detected (may be disabled in BIOS)' }
    else { Skip 'TPM details need Administrator' }
    Info 'Also check in the BIOS setup that there is no supervisor/admin password you were not given'
}

# ================================================================== main ===
if ($Save) {
    $reportDir = Join-Path $PSScriptRoot 'reports'
    New-Item -ItemType Directory -Force -Path $reportDir | Out-Null
    $reportFile = Join-Path $reportDir ("{0}-{1}.txt" -f $env:COMPUTERNAME, (Get-Date -Format 'yyyyMMdd-HHmmss'))
    Start-Transcript -Path $reportFile | Out-Null
}
if ($Json) {
    Emit ([ordered]@{ type = 'start'; tool = 'machine-check'; version = $Version; os = 'Windows'; host = $env:COMPUTERNAME;
        time = (Get-Date -Format 'yyyy-MM-ddTHH:mm:sszzz'); root = [bool]$IsAdmin; redacted = [bool]$Redact })
} else {
    Write-Host "machine-check $Version  |  Windows  |  $(Get-Date -Format 'yyyy-MM-dd HH:mm')"
    Write-Host 'Read-only: this script does not modify anything.'
}
if (-not $IsAdmin) {
    Info 'Not running as Administrator: disk wear/hours, Secure Boot and TPM will be skipped. For full results, run PowerShell as Administrator'
}

Check-Identity
Check-Cpu
Check-Memory
Check-Storage
Check-DiskLog
Check-Gpu
Check-Battery
Check-WindowsLicence
Check-Enrolment
Check-Security

if ($Json) {
    Emit ([ordered]@{ type = 'summary'; ok = $NOk; warn = $NWarn; fail = $NFail })
} else {
    Section 'Summary'
    Write-Host ("  {0} ok, {1} warning(s), {2} failure(s)" -f $NOk, $NWarn, $NFail)
    $Issues | ForEach-Object { Write-Host $_ }
    Write-Host @'

  This report shows what the hardware and firmware claim about themselves.
  To confirm a machine is genuine and as advertised:
    1. Enter the serial number on the manufacturer's warranty/support site and
       check that it returns this exact model and, where shown, the original
       (as-shipped) configuration: RAM, drive, GPU.
    2. Compare every value above with the listing or invoice.
    3. Inspect physically: screws, seals, labels and the serial sticker should
       match what the firmware reports.
'@
}

if ($Save) {
    Stop-Transcript | Out-Null
    Write-Host ''
    Write-Host "  Report saved to $reportFile"
}

if ($NFail -gt 0) { exit 2 }
if ($NWarn -gt 0) { exit 1 }
exit 0
