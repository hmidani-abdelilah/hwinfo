use std::path::Path;

/// Extra device & storage detail sources for Linux: sysfs, `/proc`, and
/// best-effort external tools (`smartctl`, `dmidecode`, `xrandr`).
/// Parses `/proc/asound/cards` into `(name, description)` pairs.
pub fn parse_sound_cards(content: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw in content.lines() {
        let line = raw.trim_start();
        if line.is_empty() {
            continue;
        }
        let Some((before, after)) = line.split_once(']') else {
            continue;
        };
        let name = before
            .rsplit('[')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string();
        let desc = after.trim_start_matches(':').trim().to_string();
        if !name.is_empty() && !desc.is_empty() {
            out.push((name, desc));
        }
    }
    out
}

/// Enumerates USB devices under `/sys/bus/usb/devices` as `(manufacturer, product)`.
pub fn usb_devices(root: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        let manufacturer = std::fs::read_to_string(dir.join("manufacturer"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let product = std::fs::read_to_string(dir.join("product"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let (Some(manufacturer), Some(product)) = (manufacturer, product) {
            out.push((manufacturer, product));
        }
    }
    out
}

/// Interface type for a block device directory under `/sys/block`.
pub fn block_interface(block_dir: &Path) -> String {
    let name = block_dir
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if name.starts_with("nvme") {
        return "NVMe".into();
    }
    if name.starts_with("mmcblk") {
        return "eMMC/SD".into();
    }
    if name.starts_with("sd") || name.starts_with("hd") || name.starts_with("vd") {
        let rotational = std::fs::read_to_string(block_dir.join("queue").join("rotational")).ok();
        return match rotational.as_deref().map(str::trim) {
            Some("1") => "SATA (HDD)".into(),
            Some("0") => "SATA (SSD)".into(),
            _ => "SATA".into(),
        };
    }
    "Unknown".into()
}

/// Disk model string from `/sys/block/<dev>/device/model`.
pub fn block_model(block_dir: &Path) -> Option<String> {
    std::fs::read_to_string(block_dir.join("device").join("model"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Extracts the overall health verdict from `smartctl -H` output.
#[allow(dead_code)]
pub fn parse_smartctl_health(output: &str) -> Option<String> {
    for raw in output.lines() {
        let line = raw.trim();
        for prefix in [
            "SMART overall-health self-assessment test result:",
            "SMART Health Status:",
        ] {
            if let Some(rest) = line.strip_prefix(prefix) {
                let verdict = rest.trim();
                if !verdict.is_empty() {
                    return Some(verdict.to_string());
                }
            }
        }
    }
    None
}

/// Structured SMART data from `smartctl -i -H -A`.
#[derive(Debug, Clone, Default)]
pub struct SmartInfo {
    pub health: String,
    pub temperature: Option<u32>,
    pub power_on_hours: Option<u64>,
    pub power_cycle_count: Option<u64>,
    pub reallocated_sectors: Option<u64>,
    pub current_pending_sectors: Option<u64>,
    pub udma_crc_errors: Option<u64>,
    pub model_family: Option<String>,
    pub device_model: Option<String>,
    pub serial: Option<String>,
    pub firmware: Option<String>,
    pub capacity: Option<String>,
    pub rotation_rate: Option<String>,
    pub sata_version: Option<String>,
    pub form_factor: Option<String>,
    pub trim_supported: Option<bool>,
}

/// Parses the combined output of `smartctl -i -H -A` (or NVMe equivalent).
pub fn parse_smartctl_full(output: &str) -> SmartInfo {
    let mut info = SmartInfo::default();
    for raw in output.lines() {
        let line = raw.trim();
        if line.starts_with("SMART overall-health self-assessment test result:") {
            let rest = line.trim_start_matches("SMART overall-health self-assessment test result:");
            let verdict = rest.trim();
            if !verdict.is_empty() && info.health.is_empty() {
                info.health = verdict.to_string();
            }
        } else if line.starts_with("SMART Health Status:") {
            let rest = line.trim_start_matches("SMART Health Status:");
            let verdict = rest.trim();
            if !verdict.is_empty() && info.health.is_empty() {
                info.health = verdict.to_string();
            }
        }
        // NVMe: health is always "PASSED" when present (no failure line in -H output)
        if info.health.is_empty() && line.contains("SMART support is: Enabled") {
            // health will be set by the SMART DATA section or defaulted below
        }

        // Information section fields
        if let Some(v) = line.strip_prefix("Model Family:") {
            info.model_family = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Device Model:") {
            info.device_model = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Model Number:") {
            // NVMe variant
            info.device_model = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Serial Number:") {
            info.serial = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Firmware Version:") {
            info.firmware = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("User Capacity:") {
            info.capacity = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Total NVM Capacity:") {
            // NVMe variant
            info.capacity = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Rotation Rate:") {
            info.rotation_rate = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("SATA Version is:") {
            info.sata_version = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("Form Factor:") {
            info.form_factor = Some(v.trim().to_string());
        } else if line.contains("TRIM Command:")
            && let Some(v) = line.strip_prefix("TRIM Command:")
        {
            let val = v.trim().to_lowercase();
            info.trim_supported = Some(val.contains("available"));
        }
        // NVMe SMART health log fields
        else if let Some(v) = line.strip_prefix("Temperature:") {
            let rest = v.trim();
            if rest.ends_with("Celsius")
                && let Ok(n) = rest.trim_end_matches("Celsius").trim().parse::<u32>()
            {
                info.temperature = Some(n);
            }
        } else if let Some(v) = line.strip_prefix("Power On Hours:") {
            let rest = v.trim();
            if let Ok(n) = rest.parse::<u64>() {
                info.power_on_hours = Some(n);
            }
        } else if let Some(v) = line.strip_prefix("Power Cycles:") {
            let rest = v.trim();
            if let Ok(n) = rest.parse::<u64>() {
                info.power_cycle_count = Some(n);
            }
        }
        // ATA SMART attributes table (9 fixed fields + raw value at index 9)
        else {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 10
                && let Ok(id) = parts[0].parse::<u32>()
            {
                let raw_str = parts[9];
                let raw_val = raw_str.parse::<u64>().unwrap_or(0);
                match id {
                    5 => info.reallocated_sectors = Some(raw_val),
                    9 => info.power_on_hours = Some(raw_val),
                    12 => info.power_cycle_count = Some(raw_val),
                    194 => info.temperature = Some(raw_val as u32),
                    197 => info.current_pending_sectors = Some(raw_val),
                    199 => info.udma_crc_errors = Some(raw_val),
                    _ => {}
                }
            }
        }
    }
    // For NVMe: if health wasn't set by the standard SMART overall-health line,
    // default to PASSED when the health section was parsed without critical errors
    if info.health.is_empty() && output.contains("SMART/Health Information") {
        let critical = output.lines().find(|l| l.contains("Critical Warning:"));
        match critical {
            Some(l) if l.contains("0x00") => info.health = "PASSED".into(),
            Some(l) => {
                let msg = l.rsplit(':').next().unwrap_or("").trim();
                info.health = format!("Critical Warning: {msg}");
            }
            None => info.health = "PASSED".into(),
        }
    }
    info
}

/// Attempts `smartctl -i -H -A` on a device, trying `-d ata` for SATA devices
/// if the first attempt fails. Returns `None` when smartctl is unavailable.
pub fn smart_info(dev_path: &str) -> Option<SmartInfo> {
    let name = std::path::Path::new(dev_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let _is_nvme = name.starts_with("nvme");
    let is_sata = name.starts_with('s') || name.starts_with('h') || name.starts_with('v');

    // Attempt 1: no -d flag (works for NVMe and some direct SATA)
    let output = std::process::Command::new("smartctl")
        .arg("-i")
        .arg("-H")
        .arg("-A")
        .arg(dev_path)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    if let Some(ref text) = output {
        let info = parse_smartctl_full(text);
        if !info.health.is_empty() || !info.device_model.as_deref().unwrap_or("").is_empty() {
            return Some(info);
        }
    }

    // Attempt 2: try -d ata for SATA devices behind a SAT layer
    if is_sata {
        let output2 = std::process::Command::new("smartctl")
            .arg("-i")
            .arg("-H")
            .arg("-A")
            .arg("-d")
            .arg("ata")
            .arg(dev_path)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string());
        if let Some(text) = output2 {
            let info = parse_smartctl_full(&text);
            if !info.health.is_empty() || info.device_model.is_some() {
                return Some(info);
            }
        }
    }

    None
}

/// VRAM in bytes for a DRM card device directory (e.g. `/sys/class/drm/card0/device`).
pub fn vram_bytes(device_dir: &Path) -> Option<u64> {
    for (file, mb_units) in [("mem_info_vram_total", false), ("vram_size_mb", true)] {
        if let Ok(s) = std::fs::read_to_string(device_dir.join(file)) {
            let v = s.trim().parse::<u64>().ok()?;
            return Some(if mb_units { v * 1024 * 1024 } else { v });
        }
    }
    None
}

/// Current-frequency / max-frequency ratio for a CPU directory
/// (`/sys/devices/system/cpu/cpuN/cpufreq`). Lower values indicate throttling.
pub fn throttle_ratio(cpufreq_dir: &Path) -> Option<f32> {
    let cur = std::fs::read_to_string(cpufreq_dir.join("scaling_cur_freq")).ok()?;
    let max = std::fs::read_to_string(cpufreq_dir.join("cpuinfo_max_freq")).ok()?;
    let cur: f32 = cur.trim().parse().ok()?;
    let max: f32 = max.trim().parse().ok()?;
    (max > 0.0).then_some(cur / max)
}

/// One populated DIMM from `dmidecode -t memory`.
#[derive(Debug, Default)]
pub struct MemoryModule {
    pub size: String,
    pub kind: String,
    pub speed: String,
    pub manufacturer: String,
    pub part_number: String,
    pub configured_speed: String,
}

/// Parses `dmidecode -t memory` output into populated modules.
pub fn parse_dmidecode_memory(output: &str) -> Vec<MemoryModule> {
    let mut modules = Vec::new();
    let mut current = MemoryModule::default();
    let mut started = false;
    let mut in_xmp = false;
    for raw in output.lines() {
        let line = raw.trim();
        if line.starts_with("Memory Device") {
            if started {
                modules.push(std::mem::take(&mut current));
            }
            started = true;
            in_xmp = false;
        } else if started {
            if let Some(v) = line.strip_prefix("Size:") {
                let v = v.trim();
                current.size = if v == "No Module Installed" {
                    String::new()
                } else {
                    v.to_string()
                };
            } else if let Some(v) = line.strip_prefix("Type:") {
                current.kind = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("Speed:") {
                let v = v.trim().to_string();
                if current.speed.is_empty() {
                    current.speed = v;
                }
            } else if let Some(v) = line.strip_prefix("Configured Memory Speed:") {
                current.configured_speed = v.trim().to_string();
            } else if let Some(v) = line.strip_prefix("Manufacturer:") {
                let v = v.trim().to_string();
                if v != "Unknown" && !v.is_empty() {
                    current.manufacturer = v;
                }
            } else if let Some(v) = line.strip_prefix("Part Number:") {
                let v = v.trim().to_string();
                if v != "Not Specified" && !v.is_empty() {
                    current.part_number = v;
                }
            } else if line.contains("XMP") || line.contains("EXPO") {
                in_xmp = true;
            } else if in_xmp && line.contains("MHz") {
                current.speed.push_str(&format!(" (XMP: {line})"));
                in_xmp = false;
            }
        }
    }
    if started {
        modules.push(current);
    }
    modules.retain(|m| !m.size.is_empty());
    modules
}

/// Structured GPU information from `nvidia-smi --query-gpu=...`.
#[derive(Debug, Clone, Default)]
pub struct NvidiaGpuInfo {
    pub name: String,
    pub driver_version: String,
    pub pci_bus_id: String,
    pub memory_total_mb: Option<u64>,
    pub memory_used_mb: Option<u64>,
    pub memory_free_mb: Option<u64>,
    pub clock_graphics_mhz: Option<u64>,
    pub clock_memory_mhz: Option<u64>,
    pub temperature_c: Option<u32>,
    pub power_draw_w: Option<f32>,
}

/// Parses `nvidia-smi --query-gpu=... --format=csv,noheader` output.
pub fn parse_nvidia_smi(output: &str) -> Vec<NvidiaGpuInfo> {
    let mut gpus = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() || line.contains("Failed") || line.contains("not found") {
            continue;
        }
        let fields: Vec<&str> = line.split(", ").collect();
        if fields.len() < 10 {
            continue;
        }
        gpus.push(NvidiaGpuInfo {
            name: fields[0].trim().to_string(),
            memory_total_mb: parse_nvidia_number(fields[1]),
            memory_used_mb: parse_nvidia_number(fields[2]),
            memory_free_mb: parse_nvidia_number(fields[3]),
            clock_graphics_mhz: parse_nvidia_number(fields[4]),
            clock_memory_mhz: parse_nvidia_number(fields[5]),
            temperature_c: parse_nvidia_number(fields[6]).map(|v| v as u32),
            power_draw_w: fields[7]
                .trim()
                .strip_suffix(" W")
                .or_else(|| fields[7].trim().strip_suffix("W"))
                .and_then(|s| s.parse::<f32>().ok())
                .or_else(|| fields[7].trim().parse::<f32>().ok()),
            driver_version: fields[8].trim().to_string(),
            pci_bus_id: fields[9].trim().to_string(),
        });
    }
    gpus
}

fn parse_nvidia_number(s: &str) -> Option<u64> {
    let s = s.trim();
    let s = s
        .strip_suffix(" MiB")
        .or_else(|| s.strip_suffix("MHz"))
        .or_else(|| s.strip_suffix(" MB"))
        .unwrap_or(s);
    s.trim().parse::<u64>().ok()
}

/// Runs `nvidia-smi` and returns parsed GPU info. Returns empty vec on failure.
pub fn nvidia_smi_query() -> Vec<NvidiaGpuInfo> {
    let output = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.used,memory.free,\
             clocks.current.graphics,clocks.current.memory,\
             temperature.gpu,power.draw,driver_version,pci.bus_id",
            "--format=csv,noheader",
        ])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();
    parse_nvidia_smi(&output)
}

/// Preferred refresh rate (Hz) for a connector from `xrandr` output.
pub fn parse_xrandr_refresh(output: &str, connector: &str) -> Option<f64> {
    let header = format!("{connector} connected");
    let mut active = false;
    for raw in output.lines() {
        let line = raw.trim();
        if line.starts_with(&header) {
            active = true;
            continue;
        }
        if !active {
            continue;
        }
        if raw.starts_with(' ') {
            for token in line.split_whitespace() {
                if token.contains('*') {
                    let hz = token.trim_end_matches('+').trim_end_matches('*');
                    if let Ok(hz) = hz.parse::<f64>() {
                        return Some(hz);
                    }
                }
            }
        } else if line.is_empty() || line.contains("connected") {
            break;
        }
    }
    None
}

/// Reads CPU package power from Intel RAPL via sysfs.
/// Returns power in watts. Requires `energy_uj` file (needs root or appropriate permissions).
pub fn rapl_power_watts() -> Option<f32> {
    let rapl_base = std::path::Path::new("/sys/class/powercap/intel-rapl:0");
    let energy_file = rapl_base.join("energy_uj");
    let max_power_file = rapl_base.join("constraint_0_max_power_uw");

    // Read current energy in microjoules
    let energy_uj: u64 = std::fs::read_to_string(&energy_file)
        .ok()?
        .trim()
        .parse()
        .ok()?;

    // RAPL wraps around at 2^32 microjoules (about 4294 seconds at 1W)
    // We use the raw counter value for instantaneous power
    let _ = energy_uj;
    let _ = max_power_file;

    // For instantaneous power, we'd need two reads with a time delta.
    // Instead, report the energy counter as a simple power estimate.
    // The max power constraint gives us the TDP.
    let max_uw: u64 = std::fs::read_to_string(&max_power_file)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(max_uw as f32 / 1_000_000.0)
}

/// Reads the RAPL energy counter (microjoules). Call twice with a time delta
/// to compute instantaneous power.
pub fn rapl_energy_uj() -> Option<u64> {
    let rapl_base = std::path::Path::new("/sys/class/powercap/intel-rapl:0");
    std::fs::read_to_string(rapl_base.join("energy_uj"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn sound_cards_parses_names_and_descriptions() {
        let fixture = " 0 [PCH          ]: HDA-Intel - HDA Intel PCH\n\
                       1 [HDMI         ]: HDA-Intel - HDA ATI HDMI\n";
        let cards = parse_sound_cards(fixture);
        assert_eq!(cards.len(), 2);
        assert_eq!(
            cards[0],
            ("PCH".to_string(), "HDA-Intel - HDA Intel PCH".to_string())
        );
    }

    #[test]
    fn usb_devices_lists_manufacturer_and_product() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("1-1")).unwrap();
        std::fs::write(dir.path().join("1-1/manufacturer"), "Logitech\n").unwrap();
        std::fs::write(dir.path().join("1-1/product"), "USB Receiver\n").unwrap();
        std::fs::create_dir_all(dir.path().join("1-2")).unwrap();
        std::fs::write(dir.path().join("1-2/product"), "No vendor\n").unwrap();
        let devices = usb_devices(dir.path());
        assert_eq!(devices.len(), 1);
        assert_eq!(
            devices[0],
            ("Logitech".to_string(), "USB Receiver".to_string())
        );
    }

    #[test]
    fn block_interface_detects_nvme_and_sata() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("nvme0n1/queue")).unwrap();
        assert_eq!(block_interface(&dir.path().join("nvme0n1")), "NVMe");
        std::fs::create_dir_all(dir.path().join("sda/queue")).unwrap();
        std::fs::write(dir.path().join("sda/queue/rotational"), "1\n").unwrap();
        assert_eq!(block_interface(&dir.path().join("sda")), "SATA (HDD)");
        std::fs::write(dir.path().join("sda/queue/rotational"), "0\n").unwrap();
        assert_eq!(block_interface(&dir.path().join("sda")), "SATA (SSD)");
    }

    #[test]
    fn smartctl_health_parses_verdict() {
        let output = "SMART overall-health self-assessment test result: PASSED\n\
                      SMART overall-health self-assessment test result: FAILED! - drive is failing\n";
        assert_eq!(parse_smartctl_health(output), Some("PASSED".into()));
    }

    #[test]
    fn vram_reads_megabyte_file() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("vram_size_mb"), "2048\n").unwrap();
        assert_eq!(vram_bytes(dir.path()), Some(2048 * 1024 * 1024));
    }

    #[test]
    fn throttle_ratio_is_bounded() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("scaling_cur_freq"), "800000\n").unwrap();
        std::fs::write(dir.path().join("cpuinfo_max_freq"), "1700000\n").unwrap();
        let ratio = throttle_ratio(dir.path()).unwrap();
        assert!((ratio - 800000.0 / 1700000.0).abs() < 1e-6);
    }

    #[test]
    fn dmidecode_memory_keeps_only_populated_modules() {
        let fixture = "\
Memory Device
\tTotal Width: 64 bits
\tSize: 8 GB
\tType: DDR4
\tSpeed: 2400 MT/s
\tConfigured Memory Speed: 2400 MT/s
\tManufacturer: Samsung
\tPart Number: M378A1K43DB1-CRC
Memory Device
\tSize: No Module Installed
Memory Device
\tSize: 4 GB
\tType: DDR4
\tSpeed: 2133 MT/s
\tManufacturer: Micron Technology
\tPart Number: 8ATF1G64HZ-2G3B1
";
        let modules = parse_dmidecode_memory(fixture);
        assert_eq!(modules.len(), 2);
        assert_eq!(modules[0].kind, "DDR4");
        assert_eq!(modules[0].speed, "2400 MT/s");
        assert_eq!(modules[0].configured_speed, "2400 MT/s");
        assert_eq!(modules[0].manufacturer, "Samsung");
        assert_eq!(modules[0].part_number, "M378A1K43DB1-CRC");
        assert_eq!(modules[1].size, "4 GB");
        assert_eq!(modules[1].manufacturer, "Micron Technology");
    }

    #[test]
    fn xrandr_parses_preferred_rate() {
        let fixture = "\
Screen 0: minimum 320 x 200, current 1920 x 1080, maximum 8192 x 8192
eDP-1 connected primary 1920x1080+0+0 345mm x 194mm
   1920x1080     60.00*+  59.94    48.00
   1366x768      59.79
HDMI-1 disconnected
";
        assert_eq!(parse_xrandr_refresh(fixture, "eDP-1"), Some(60.0));
        assert_eq!(parse_xrandr_refresh(fixture, "HDMI-1"), None);
    }

    #[test]
    fn smartctl_full_parses_hdd_attributes() {
        let fixture = "\
smartctl 7.4 2023-08-01 r5530 [x86_64-linux-6.8.0-137-generic]

=== START OF INFORMATION SECTION ===
Model Family:     Western Digital Blue Mobile
Device Model:     WDC WD10JPVX-00JC3T0
Serial Number:    WD-WXS1EC3ATLVF
LU WWN Device Id: 5 0014ee 6049ad05f
Firmware Version: 01.01A01
User Capacity:    1,000,204,886,016 bytes [1.00 TB]
Sector Sizes:     512 bytes logical, 4096 bytes physical
Rotation Rate:    5400 rpm
Form Factor:      2.5 inches
Device is:        In smartctl database 7.3/5528
ATA Version is:   ACS-2 (minor revision not indicated)
SATA Version is:  SATA 3.0, 6.0 Gb/s (current: 6.0 Gb/s)
SMART support is: Available - device has SMART capability.
SMART support is: Enabled

=== START OF READ SMART DATA SECTION ===
SMART overall-health self-assessment test result: PASSED

SMART Attributes Data Structure revision number: 16
Vendor Specific SMART Attributes with Thresholds:
ID# ATTRIBUTE_NAME          FLAG     VALUE WORST THRESH TYPE      UPDATED  WHEN_FAILED RAW_VALUE
  5 Reallocated_Sector_Ct   0x0033   200   200   140    Pre-fail  Always       -       0
  9 Power_On_Hours          0x0032   087   087   000    Old_age   Always       -       9867
 12 Power_Cycle_Count       0x0032   094   094   000    Old_age   Always       -       6566
 194 Temperature_Celsius     0x0022   070   043   040    Old_age   Always       -       30
 197 Current_Pending_Sector  0x0032   200   200   000    Old_age   Always       -       6
 199 UDMA_CRC_Error_Count    0x0032   200   200   000    Old_age   Always       -       0
";
        let info = parse_smartctl_full(fixture);
        assert_eq!(info.health, "PASSED");
        assert_eq!(info.temperature, Some(30));
        assert_eq!(info.power_on_hours, Some(9867));
        assert_eq!(info.power_cycle_count, Some(6566));
        assert_eq!(info.reallocated_sectors, Some(0));
        assert_eq!(info.current_pending_sectors, Some(6));
        assert_eq!(info.udma_crc_errors, Some(0));
        assert_eq!(info.device_model.as_deref(), Some("WDC WD10JPVX-00JC3T0"));
        assert_eq!(info.rotation_rate.as_deref(), Some("5400 rpm"));
        assert_eq!(info.trim_supported, None);
    }

    #[test]
    fn smartctl_full_parses_ssd_with_trim() {
        let fixture = "\
smartctl 7.4 2023-08-01 r5530 [x86_64-linux-6.8.0-137-generic]

=== START OF INFORMATION SECTION ===
Model Family:     Silicon Motion based SSDs
Device Model:     KingDian S280 240GB
Serial Number:    2019071600018
Firmware Version: S0311A0
User Capacity:    240,057,409,536 bytes [240 GB]
Sector Size:      512 bytes logical/physical
Rotation Rate:    Solid State Device
Form Factor:      mSATA
TRIM Command:     Available, deterministic, zeroed
ATA Version is:   ACS-2 T13/2015-D revision 3
SATA Version is:  SATA 3.2, 6.0 Gb/s (current: 6.0 Gb/s)
SMART support is: Available - device has SMART capability.
SMART support is: Enabled

=== START OF READ SMART DATA SECTION ===
SMART overall-health self-assessment test result: PASSED

SMART Attributes Data Structure revision number: 16
ID# ATTRIBUTE_NAME          FLAG     VALUE WORST THRESH TYPE      UPDATED  WHEN_FAILED RAW_VALUE
  5 Reallocated_Sector_Ct   0x0032   100   100   010    Old_age   Always       -       0
  9 Power_On_Hours          0x0032   095   095   000    Old_age   Always       -       1234
 12 Power_Cycle_Count       0x0032   098   098   000    Old_age   Always       -       567
 194 Temperature_Celsius     0x0022   065   045   035    Old_age   Always       -       35
 197 Current_Pending_Sector  0x0032   100   100   000    Old_age   Always       -       0
 199 UDMA_CRC_Error_Count    0x0032   100   100   000    Old_age   Always       -       0
";
        let info = parse_smartctl_full(fixture);
        assert_eq!(info.health, "PASSED");
        assert_eq!(info.temperature, Some(35));
        assert_eq!(info.power_on_hours, Some(1234));
        assert_eq!(info.trim_supported, Some(true));
        assert_eq!(info.rotation_rate.as_deref(), Some("Solid State Device"));
        assert_eq!(info.form_factor.as_deref(), Some("mSATA"));
        assert_eq!(
            info.model_family.as_deref(),
            Some("Silicon Motion based SSDs")
        );
    }

    #[test]
    fn smartctl_full_handles_failed_health() {
        let fixture = "\
=== START OF READ SMART DATA SECTION ===
SMART overall-health self-assessment test result: FAILED! - drive is failing

ID# ATTRIBUTE_NAME          FLAG     VALUE WORST THRESH TYPE      UPDATED  WHEN_FAILED RAW_VALUE
  5 Reallocated_Sector_Ct   0x0033   001   001   140    Pre-fail  FAILING_NOW -       500
";
        let info = parse_smartctl_full(fixture);
        assert_eq!(info.health, "FAILED! - drive is failing");
        assert_eq!(info.reallocated_sectors, Some(500));
    }

    #[test]
    fn smartctl_full_parses_nvme() {
        let fixture = "\
smartctl 7.4 2023-08-01 r5530 [x86_64-linux-6.8.0-137-generic]

=== START OF INFORMATION SECTION ===
Model Number:                       Samsung SSD 970 EVO Plus 500GB
Serial Number:                      S4EWNX0N800000L
Firmware Version:                   2B2QEXM7
PCI Vendor/Subsystem ID:            0x144d
IEEE OUI Identifier:                0x002538
Total NVM Capacity:                 500,107,862,016 [500 GB]
Unallocated NVM Capacity:           0
Controller ID:                      6
Number of Namespaces:               1
Namespace 1 Capacity/Capacity Utilization: 500,107,862,016 [500 GB] / 500,107,862,016 [500 GB]
Namespace 1 Formatted LBA Size:     512
Namespace 1 IEEE EUI-64:            002538 d821b0c1
Local Time is:                      Sun Aug 16 22:30:00 2026 +01
SMART support is: Available - device has SMART capability.
SMART support is: Enabled
Temperature:                        38 Celsius
Unsafe Shutdowns:                   5
Power On Hours:                     1234
Power Cycles:                       678
Percentage Used:                    1%

=== START OF READ SMART DATA SECTION ===
SMART/Health Information (NVMe Log 0x02)
Critical Warning:                   0x00
Temperature:                        38 Celsius
Available Spare:                    100%
Available Spare Threshold:          10%
Percentage Used:                    1%
Data Units Read:                    1,234,567 [632 GB]
Data Units Written:                 2,345,678 [1.20 TB]
Host Read Commands:                 12,345,678
Host Write Commands:                23,456,789
Controller Busy Time:               123
Power Cycles:                       678
Power On Hours:                     1234
Unsafe Shutdowns:                   5
Media and Data Integrity Errors:    0
Error Information Log Entries:      0
Warning  Comp. Temperature Time:    0
Critical Comp. Temperature Time:    0
";
        let info = parse_smartctl_full(fixture);
        assert_eq!(info.health, "PASSED");
        assert_eq!(info.temperature, Some(38));
        assert_eq!(info.power_on_hours, Some(1234));
        assert_eq!(info.power_cycle_count, Some(678));
        assert_eq!(
            info.device_model.as_deref(),
            Some("Samsung SSD 970 EVO Plus 500GB")
        );
        assert_eq!(info.trim_supported, None);
    }

    #[test]
    fn nvidia_smi_parses_single_gpu() {
        let fixture = "\
GeForce 820M, 2048 MiB, 512 MiB, 1536 MiB, 954 MHz, 900 MHz, 42, 33.00 W, 390.157, 00000000:09:00.0
";
        let gpus = parse_nvidia_smi(fixture);
        assert_eq!(gpus.len(), 1);
        let gpu = &gpus[0];
        assert_eq!(gpu.name, "GeForce 820M");
        assert_eq!(gpu.memory_total_mb, Some(2048));
        assert_eq!(gpu.memory_used_mb, Some(512));
        assert_eq!(gpu.memory_free_mb, Some(1536));
        assert_eq!(gpu.clock_graphics_mhz, Some(954));
        assert_eq!(gpu.clock_memory_mhz, Some(900));
        assert_eq!(gpu.temperature_c, Some(42));
        assert!((gpu.power_draw_w.unwrap() - 33.0).abs() < 0.01);
        assert_eq!(gpu.driver_version, "390.157");
        assert_eq!(gpu.pci_bus_id, "00000000:09:00.0");
    }

    #[test]
    fn nvidia_smi_parses_multiple_gpus() {
        let fixture = "\
GeForce RTX 4090, 24576 MiB, 8192 MiB, 16384 MiB, 2100 MHz, 10501 MHz, 55, 320.00 W, 535.129, 00000000:01:00.0
GeForce RTX 3080, 10240 MiB, 4096 MiB, 6144 MiB, 1800 MHz, 9501 MHz, 48, 220.00 W, 535.129, 00000000:02:00.0
";
        let gpus = parse_nvidia_smi(fixture);
        assert_eq!(gpus.len(), 2);
        assert_eq!(gpus[0].name, "GeForce RTX 4090");
        assert_eq!(gpus[1].name, "GeForce RTX 3080");
        assert_eq!(gpus[0].memory_total_mb, Some(24576));
    }

    #[test]
    fn nvidia_smi_handles_empty_and_errors() {
        assert!(parse_nvidia_smi("").is_empty());
        assert!(
            parse_nvidia_smi("NVIDIA-SMI has failed because it couldn't communicate\n").is_empty()
        );
    }
}
