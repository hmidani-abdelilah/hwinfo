use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use sysinfo::{Disks, Networks, System};

use crate::core::collector::Collector;
use crate::core::model::{Category, DeviceInfo, Sample, Section, SensorKind, SensorReading};
use crate::platform::{captured_at, cpuinfo, devices, sysinfo_sections};

const HWMON_ROOT: &str = "/sys/class/hwmon";
const DMI_ROOT: &str = "/sys/devices/virtual/dmi/id";
const DRM_ROOT: &str = "/sys/class/drm";
const CPU_BASE: &str = "/sys/devices/system/cpu";

#[derive(Debug)]
pub struct HwmonChip {
    pub label: String,
    pub base: PathBuf,
}

impl HwmonChip {
    pub fn read_all(&self) -> Vec<SensorReading> {
        const KINDS: [(&str, SensorKind, f64); 5] = [
            ("temp", SensorKind::Temperature, 0.001),
            ("fan", SensorKind::Fan, 1.0),
            ("in", SensorKind::Voltage, 0.001),
            ("power", SensorKind::Power, 1e-6),
            ("curr", SensorKind::Current, 0.001),
        ];
        let mut readings = Vec::new();
        for (prefix, kind, scale) in KINDS {
            for i in 1..=64u32 {
                let input = self.base.join(format!("{prefix}{i}_input"));
                if !input.is_file() {
                    break;
                }
                let Ok(raw) = fs::read_to_string(&input) else {
                    continue;
                };
                let Ok(v) = raw.trim().parse::<f64>() else {
                    continue;
                };
                let label = fs::read_to_string(self.base.join(format!("{prefix}{i}_label")))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|_| format!("{} {prefix}{i}", self.label));
                readings.push(SensorReading::new(label, kind, (v * scale) as f32));
            }
        }
        readings
    }
}

pub fn scan_chips(root: &Path) -> Vec<HwmonChip> {
    let mut chips = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return chips;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("hwmon") {
            continue;
        }
        let base = entry.path();
        let Ok(label) = fs::read_to_string(base.join("name")) else {
            continue;
        };
        let label = label.trim().to_string();
        chips.push(HwmonChip { label, base });
    }
    chips.sort_by(|a, b| a.base.cmp(&b.base));
    chips
}

fn dmi(key: &str) -> Option<String> {
    fs::read_to_string(Path::new(DMI_ROOT).join(key))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn read_hex(path: &Path) -> u32 {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok())
        .unwrap_or(0)
}

fn find_pci_ids() -> Option<PathBuf> {
    for candidate in [
        "/usr/share/hwdata/pci.ids",
        "/usr/share/misc/pci.ids",
        "/usr/share/pci.ids",
    ] {
        if Path::new(candidate).is_file() {
            return Some(PathBuf::from(candidate));
        }
    }
    None
}

/// Parses `pci.ids` into `(vendor_id, device_id) -> (device_name, vendor_name)`.
fn parse_pci_ids(path: &Path) -> HashMap<(u32, u32), (String, String)> {
    let mut map = HashMap::new();
    let Ok(content) = fs::read_to_string(path) else {
        return map;
    };
    let mut vendor: Option<(u32, String)> = None;
    for raw in content.lines() {
        let line = raw.trim_end();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if !line.starts_with('\t') {
            if let Some((code, name)) = line.split_once(' ')
                && let Ok(code) = u32::from_str_radix(code.trim(), 16)
            {
                vendor = Some((code, name.trim().to_string()));
            }
        } else if let Some((vid, vname)) = &vendor {
            let rest = line.trim_start();
            if let Some((code, name)) = rest.split_once(' ')
                && let Ok(code) = u32::from_str_radix(code.trim(), 16)
            {
                map.insert((*vid, code), (name.trim().to_string(), vname.clone()));
            }
        }
    }
    map
}

/// A GPU device discovered from either DRM or the PCI bus directly.
struct GpuDevice {
    vendor: u32,
    device: u32,
    pci_addr: String,
    driver: String,
    device_dir: PathBuf,
}

/// Scans `/sys/class/drm/card*` for GPUs exposed through DRM drivers.
fn drm_gpus() -> Vec<GpuDevice> {
    let mut out = Vec::new();
    let Ok(cards) = fs::read_dir(DRM_ROOT) else {
        return out;
    };
    for card in cards.flatten() {
        let name = card.file_name().to_string_lossy().to_string();
        if !name.starts_with("card") || name.contains('-') {
            continue;
        }
        let dev = card.path().join("device");
        if !dev.is_dir() {
            continue;
        }
        let pci = fs::canonicalize(&dev)
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
            .unwrap_or_default();
        let vendor = read_hex(&dev.join("vendor"));
        let device = read_hex(&dev.join("device"));
        let driver = fs::read_link(dev.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
            .unwrap_or_else(|| "unknown".into());
        out.push(GpuDevice {
            vendor,
            device,
            pci_addr: pci,
            driver,
            device_dir: dev,
        });
    }
    out
}

/// PCI display controller class codes: 0x030000 (VGA) and 0x030200 (3D).
fn pci_display_class(class_str: &str) -> bool {
    let trimmed = class_str.trim();
    trimmed == "0x030000"
        || trimmed == "0x030200"
        || trimmed.starts_with("0x0300")
        || trimmed.starts_with("0x0302")
}

/// Scans `/sys/bus/pci/devices/` for display controllers not already found via DRM.
fn pci_gpu_extras(seen: &std::collections::HashSet<String>) -> Vec<GpuDevice> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return out;
    };
    for entry in entries.flatten() {
        let dev = entry.path();
        let pci_name = entry.file_name().to_string_lossy().to_string();
        if seen.contains(&pci_name) {
            continue;
        }
        let class = fs::read_to_string(dev.join("class"))
            .ok()
            .unwrap_or_default();
        if !pci_display_class(&class) {
            continue;
        }
        let vendor = read_hex(&dev.join("vendor"));
        let device = read_hex(&dev.join("device"));
        let driver = fs::read_link(dev.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
            .unwrap_or_else(|| "unknown".into());
        out.push(GpuDevice {
            vendor,
            device,
            pci_addr: pci_name,
            driver,
            device_dir: dev,
        });
    }
    out
}

fn gpu_section() -> Section {
    let mut sec = Section::new(Category::Gpu);
    let ids = find_pci_ids().and_then(|p| {
        let m = parse_pci_ids(&p);
        (!m.is_empty()).then_some(m)
    });
    let mut seen = std::collections::HashSet::new();

    let mut all_gpus = drm_gpus();
    let drm_addrs: Vec<String> = all_gpus.iter().map(|g| g.pci_addr.clone()).collect();
    for addr in &drm_addrs {
        seen.insert(addr.clone());
    }
    all_gpus.extend(pci_gpu_extras(&seen));

    for gpu in &all_gpus {
        let (device_name, vendor_name) = ids
            .as_ref()
            .and_then(|m| m.get(&(gpu.vendor, gpu.device)).cloned())
            .unwrap_or_else(|| ("Unknown device".into(), "Unknown vendor".into()));
        let label = format!("{device_name} [{vendor_name}]");
        let mut value = format!(
            "PCI {:04x}:{:04x}  Driver: {}",
            gpu.vendor, gpu.device, gpu.driver
        );
        if let Some(vram) = devices::vram_bytes(&gpu.device_dir) {
            value.push_str(&format!("  VRAM: {} MiB", vram / (1024 * 1024)));
        }
        sec.push(label, value);
    }
    sec
}

fn format_cache_size(size_kb: u64) -> String {
    if size_kb >= 1024 {
        format!("{:.1}M", size_kb as f64 / 1024.0)
    } else {
        format!("{size_kb}K")
    }
}

/// Extends the shared CPU section with architecture, cache layout and
/// supported instruction-set technologies (from `/proc/cpuinfo` + sysfs).
fn enrich_cpu_section(sections: &mut [Section]) {
    let info = fs::read_to_string("/proc/cpuinfo")
        .map(|s| cpuinfo::parse_cpuinfo(&s))
        .unwrap_or_default();
    if info.model_name.is_empty() && info.threads == 0 {
        return;
    }
    let caches = cpuinfo::cache_layout(Path::new(CPU_BASE));
    let Some(cpu) = sections.iter_mut().find(|s| s.category == Category::Cpu) else {
        return;
    };
    cpu.push("Architecture", std::env::consts::ARCH);
    if !info.microcode.is_empty() {
        cpu.push("Microcode", info.microcode.clone());
    }
    if !info.stepping.is_empty() {
        cpu.push("Stepping", info.stepping.clone());
    }
    if info.sockets > 0 {
        cpu.push("Sockets", info.sockets.to_string());
    }
    if !caches.is_empty() {
        let layout = caches
            .iter()
            .map(|c| {
                format!(
                    "L{}{} {}",
                    c.level,
                    c.kind.chars().next().unwrap_or('?'),
                    format_cache_size(c.size_kb)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        cpu.push("Cache", layout);
    }
    let features = cpuinfo::feature_summary(&info.features);
    if !features.is_empty() {
        cpu.push("Supported technologies", features.join(", "));
    }
    crate::log_info!(
        "cpu: {} sockets, {} cores, {} threads, {} caches",
        info.sockets,
        info.cores,
        info.threads,
        caches.len()
    );
}

/// Extends the shared memory section with per-module details when `dmidecode`
/// is available and readable (best-effort; needs root privileges).
fn enrich_memory_section(sections: &mut [Section]) {
    let output = std::process::Command::new("dmidecode")
        .arg("-t")
        .arg("memory")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string());
    let Some(output) = output else {
        return;
    };
    let modules = devices::parse_dmidecode_memory(&output);
    if modules.is_empty() {
        return;
    }
    let Some(mem) = sections.iter_mut().find(|s| s.category == Category::Memory) else {
        return;
    };
    for (i, module) in modules.iter().enumerate() {
        let mut detail = format!("{} {} @ {}", module.size, module.kind, module.speed);
        if !module.configured_speed.is_empty() && module.configured_speed != module.speed {
            detail.push_str(&format!(" (configured: {})", module.configured_speed));
        }
        mem.push(format!("Module {}", i + 1), detail);
        if !module.manufacturer.is_empty() {
            mem.push(
                format!("Module {} Manufacturer", i + 1),
                module.manufacturer.clone(),
            );
        }
        if !module.part_number.is_empty() {
            mem.push(
                format!("Module {} Part Number", i + 1),
                module.part_number.clone(),
            );
        }
    }
    crate::log_info!("memory: {} populated modules via dmidecode", modules.len());
}

/// Extends the shared storage section with per-device model, interface type
/// and (best-effort) SMART details.
fn enrich_storage_section(sections: &mut [Section]) {
    let Some(storage) = sections
        .iter_mut()
        .find(|s| s.category == Category::Storage)
    else {
        return;
    };
    let Ok(entries) = fs::read_dir("/sys/block") else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let interface = devices::block_interface(&dir);
        if interface == "Unknown" {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let model = devices::block_model(&dir).unwrap_or_else(|| "Unknown model".into());
        storage.push(name.clone(), format!("{model} ({interface})"));
        let dev_path = format!("/dev/{name}");
        if !Path::new(&dev_path).exists() {
            continue;
        }
        if let Some(smart) = devices::smart_info(&dev_path) {
            crate::log_info!(
                "smartctl: {} health={}, temp={:?}, hours={:?}",
                name,
                &smart.health,
                smart.temperature,
                smart.power_on_hours
            );
            storage.push(format!("{name} SMART"), smart.health);
            if let Some(temp) = smart.temperature {
                storage.push(format!("{name} Temp"), format!("{temp}\u{00B0}C"));
            }
            if let Some(hours) = smart.power_on_hours {
                storage.push(format!("{name} Power-On"), format!("{hours} h"));
            }
            if let Some(reallocated) = smart.reallocated_sectors {
                storage.push(format!("{name} Reallocated"), reallocated.to_string());
            }
            if let Some(pending) = smart.current_pending_sectors {
                storage.push(format!("{name} Pending Sectors"), pending.to_string());
            }
            if let Some(crc) = smart.udma_crc_errors {
                storage.push(format!("{name} CRC Errors"), crc.to_string());
            }
        }
    }
}

/// Sound cards, USB devices and display refresh rates (best-effort).
fn devices_section() -> Section {
    let mut sec = Section::new(Category::Devices);
    let sound = fs::read_to_string("/proc/asound/cards").unwrap_or_default();
    for (name, desc) in devices::parse_sound_cards(&sound) {
        sec.push(format!("Sound: {name}"), desc);
    }
    for (manufacturer, product) in devices::usb_devices(Path::new("/sys/bus/usb/devices")) {
        sec.push(format!("USB: {product}"), manufacturer);
    }
    if let Ok(output) = std::process::Command::new("xrandr").output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout).to_string();
        let mut seen = std::collections::HashSet::new();
        for raw in text.lines() {
            let line = raw.trim();
            let Some(conn) = line.strip_suffix(" connected") else {
                continue;
            };
            if seen.insert(conn.to_string())
                && let Some(hz) = devices::parse_xrandr_refresh(&text, conn)
            {
                sec.push(format!("Display: {conn}"), format!("{hz:.2} Hz"));
            }
        }
    }
    if !sec.is_empty() {
        crate::log_info!("devices: {} entries collected", sec.entries.len());
    }
    sec
}

/// Enriches the GPU section with nvidia-smi details (VRAM, driver version,
/// GPU/memory frequencies, temperature, power draw) for NVIDIA GPUs.
fn enrich_gpu_section(sections: &mut [Section]) {
    let gpus = devices::nvidia_smi_query();
    if gpus.is_empty() {
        return;
    }
    let Some(gpu_sec) = sections.iter_mut().find(|s| s.category == Category::Gpu) else {
        return;
    };
    for info in &gpus {
        let pci_key = format!("PCI {}", info.pci_bus_id);
        let found = gpu_sec.entries.iter().any(|e| e.value.contains(&pci_key));
        if !found {
            continue;
        }
        if let Some(total) = info.memory_total_mb {
            let label = format!("{} VRAM", info.name);
            let mut value = format!("{} MiB", total);
            if let Some(used) = info.memory_used_mb {
                value.push_str(&format!(" ({} used", used));
                if let Some(free) = info.memory_free_mb {
                    value.push_str(&format!(", {} free", free));
                }
                value.push(')');
            }
            gpu_sec.push(label, value);
        }
        if let Some(freq) = info.clock_graphics_mhz {
            gpu_sec.push(format!("{} Core Clock", info.name), format!("{} MHz", freq));
        }
        if let Some(freq) = info.clock_memory_mhz {
            gpu_sec.push(
                format!("{} Memory Clock", info.name),
                format!("{} MHz", freq),
            );
        }
        gpu_sec.push(format!("{} Driver", info.name), info.driver_version.clone());
        crate::log_info!("nvidia-smi: {} driver={}", info.name, info.driver_version);
    }
}

/// Enriches the network section with MAC addresses, link speed and driver names.
fn enrich_network_section(sections: &mut [Section]) {
    let net_root = Path::new("/sys/class/net");
    let Ok(entries) = fs::read_dir(net_root) else {
        return;
    };
    let Some(net_sec) = sections
        .iter_mut()
        .find(|s| s.category == Category::Network)
    else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let if_dir = net_root.join(&name);
        let mut extra = String::new();
        if let Some(mac) = fs::read_to_string(if_dir.join("address"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s != "00:00:00:00:00:00")
        {
            extra.push_str(&format!("  MAC: {mac}"));
        }
        if let Ok(speed) = fs::read_to_string(if_dir.join("speed")) {
            let speed = speed.trim().to_string();
            if speed != "-1" && !speed.is_empty() {
                extra.push_str(&format!("  {speed} Mbps"));
            }
        }
        if let Some(driver) = fs::read_link(if_dir.join("device").join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
        {
            extra.push_str(&format!("  Driver: {driver}"));
        }
        if !extra.is_empty()
            && let Some(entry) = net_sec.entries.iter_mut().find(|e| e.label == name)
        {
            entry.value.push_str(&extra);
        }
    }
}

fn linux_hardware_sections() -> Vec<Section> {
    let mut sections = Vec::new();

    let mut system = Section::new(Category::System);
    if let Some(v) = dmi("sys_vendor") {
        system.push("Manufacturer", v);
    }
    if let Some(v) = dmi("product_name") {
        system.push("Product", v);
    }
    if let Some(v) = dmi("bios_vendor") {
        system.push("BIOS vendor", v);
    }
    if let Some(v) = dmi("bios_version") {
        system.push("BIOS version", v);
    }
    if let Some(v) = dmi("bios_date") {
        system.push("BIOS date", v);
    }
    if !system.is_empty() {
        sections.push(system);
    }

    let mut mobo = Section::new(Category::Motherboard);
    if let Some(v) = dmi("board_vendor") {
        mobo.push("Manufacturer", v);
    }
    if let Some(v) = dmi("board_name") {
        mobo.push("Model", v);
    }
    if let Some(v) = dmi("board_version") {
        mobo.push("Version", v);
    }
    if !mobo.is_empty() {
        sections.push(mobo);
    }

    let gpu = gpu_section();
    if !gpu.is_empty() {
        sections.push(gpu);
    }

    sections
}

pub struct LinuxCollector {
    sys: System,
    summary: DeviceInfo,
    chips: Vec<HwmonChip>,
}

impl LinuxCollector {
    pub fn new() -> Self {
        crate::log_info!("initializing Linux collector");
        let mut sys = System::new_all();
        sys.refresh_all();
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();

        let mut sections = sysinfo_sections(&sys, &disks, &networks);
        sections.extend(linux_hardware_sections());
        enrich_cpu_section(&mut sections);
        enrich_memory_section(&mut sections);
        enrich_storage_section(&mut sections);
        enrich_gpu_section(&mut sections);
        enrich_network_section(&mut sections);
        let devices = devices_section();
        if !devices.is_empty() {
            sections.push(devices);
        }

        let chips = scan_chips(Path::new(HWMON_ROOT));
        crate::log_info!("detected {} hwmon chips", chips.len());
        if chips.is_empty() {
            crate::log_warn!("no hwmon chips found under {HWMON_ROOT}");
        }

        let summary = DeviceInfo {
            sections,
            captured_at: captured_at(),
        };
        LinuxCollector {
            sys,
            summary,
            chips,
        }
    }
}

impl Default for LinuxCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl Collector for LinuxCollector {
    fn summary(&mut self) -> &DeviceInfo {
        &self.summary
    }

    fn refresh(&mut self) -> Sample {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();

        let mut sensors: Vec<SensorReading> = Vec::new();

        let mut total_load: f32 = 0.0;
        for (i, cpu) in self.sys.cpus().iter().enumerate() {
            let load = cpu.cpu_usage();
            total_load += load;
            sensors.push(SensorReading::new(
                format!("CPU #{i} Load"),
                SensorKind::Load,
                load,
            ));
            let freq = cpu.frequency() as f32 / 1000.0;
            if freq > 0.0 {
                sensors.push(SensorReading::new(
                    format!("CPU #{i} Frequency"),
                    SensorKind::Frequency,
                    freq,
                ));
            }
        }
        let n = self.sys.cpus().len().max(1) as f32;
        sensors.push(SensorReading::new(
            "CPU Total Load",
            SensorKind::Load,
            total_load / n,
        ));

        let mem_total = self.sys.total_memory();
        let mem_used = self.sys.used_memory();
        if mem_total > 0 {
            sensors.push(SensorReading::new(
                "Memory Used",
                SensorKind::Load,
                mem_used as f32 * 100.0 / mem_total as f32,
            ));
            sensors.push(SensorReading {
                name: "Memory Used (GiB)".into(),
                kind: SensorKind::Current,
                unit: "GiB".into(),
                value: mem_used as f32 / (1024.0 * 1024.0 * 1024.0),
            });
        }

        for chip in &self.chips {
            sensors.extend(chip.read_all());
        }

        for i in 0..self.sys.cpus().len() {
            let dir = Path::new(CPU_BASE).join(format!("cpu{i}/cpufreq"));
            if let Some(ratio) = devices::throttle_ratio(&dir) {
                let pct = ratio * 100.0;
                sensors.push(SensorReading::new(
                    format!("CPU #{i} Throttle"),
                    SensorKind::Load,
                    pct,
                ));
                if ratio < 0.7 {
                    crate::log_warn!("CPU #{i} may be thermally throttled ({pct:.0}% of max)");
                }
            }
        }

        // CPU package power from Intel RAPL (best-effort)
        if let Some(tdp_w) = devices::rapl_power_watts() {
            sensors.push(SensorReading::new(
                "CPU Package Power (TDP)",
                SensorKind::Power,
                tdp_w,
            ));
        }
        if let Some(energy) = devices::rapl_energy_uj() {
            sensors.push(SensorReading {
                name: "CPU RAPL Energy".into(),
                kind: SensorKind::Power,
                unit: "uJ".into(),
                value: energy as f32,
            });
        }

        // GPU sensors from nvidia-smi (best-effort, only when driver is loaded)
        for gpu_info in &devices::nvidia_smi_query() {
            if let Some(temp) = gpu_info.temperature_c {
                sensors.push(SensorReading::new(
                    format!("{} Temperature", gpu_info.name),
                    SensorKind::Temperature,
                    temp as f32,
                ));
            }
            if let Some(power) = gpu_info.power_draw_w {
                sensors.push(SensorReading::new(
                    format!("{} Power", gpu_info.name),
                    SensorKind::Power,
                    power,
                ));
            }
            if let Some(freq) = gpu_info.clock_graphics_mhz {
                sensors.push(SensorReading::new(
                    format!("{} Core Clock", gpu_info.name),
                    SensorKind::Frequency,
                    freq as f32 / 1000.0,
                ));
            }
            if let Some(freq) = gpu_info.clock_memory_mhz {
                sensors.push(SensorReading::new(
                    format!("{} Memory Clock", gpu_info.name),
                    SensorKind::Frequency,
                    freq as f32 / 1000.0,
                ));
            }
            if let (Some(total), Some(used)) = (gpu_info.memory_total_mb, gpu_info.memory_used_mb) {
                sensors.push(SensorReading::new(
                    format!("{} VRAM Used", gpu_info.name),
                    SensorKind::Load,
                    used as f32 * 100.0 / total as f32,
                ));
            }
        }

        Sample {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sensors,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, content: &str) {
        fs::write(path, content).unwrap();
    }

    #[test]
    fn hwmon_chip_reads_scaled_inputs() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("name"), "k10temp\n");
        write(&dir.path().join("temp1_input"), "42500\n");
        write(&dir.path().join("temp1_label"), "Tctl\n");
        write(&dir.path().join("fan1_input"), "2100\n");
        write(&dir.path().join("in1_input"), "12000\n");
        write(&dir.path().join("power1_input"), "1500000\n");
        write(&dir.path().join("curr1_input"), "350\n");

        let chip = HwmonChip {
            label: "k10temp".into(),
            base: dir.path().to_path_buf(),
        };
        let readings = chip.read_all();
        assert_eq!(readings.len(), 5);

        let find = |name: &str| readings.iter().find(|r| r.name == name).unwrap();
        assert!((find("Tctl").value - 42.5).abs() < f32::EPSILON);
        assert!((find("k10temp fan1").value - 2100.0).abs() < f32::EPSILON);
        assert!((find("k10temp in1").value - 12.0).abs() < f32::EPSILON);
        assert!((find("k10temp power1").value - 1.5).abs() < f32::EPSILON);
        assert!((find("k10temp curr1").value - 0.35).abs() < f32::EPSILON);
    }

    #[test]
    fn hwmon_chip_stops_at_missing_index() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("name"), "coretemp\n");
        write(&dir.path().join("temp1_input"), "40000\n");
        // temp2_input missing -> loop must stop without growing forever
        let chip = HwmonChip {
            label: "coretemp".into(),
            base: dir.path().to_path_buf(),
        };
        assert_eq!(chip.read_all().len(), 1);
    }

    #[test]
    fn scan_chips_skips_non_hwmon_entries() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("hwmon0")).unwrap();
        fs::create_dir_all(dir.path().join("hwmon1")).unwrap();
        fs::create_dir_all(dir.path().join("notahwmon")).unwrap();
        write(&dir.path().join("hwmon0/name"), "chip0\n");
        let chips = scan_chips(dir.path());
        assert_eq!(chips.len(), 1);
        assert_eq!(chips[0].label, "chip0");
    }

    #[test]
    fn pci_display_class_matches_vga_and_3d() {
        assert!(pci_display_class("0x030000"));
        assert!(pci_display_class("0x030200"));
        assert!(pci_display_class("0x0300"));
        assert!(pci_display_class("  0x030200"));
        assert!(!pci_display_class("0x010000"));
        assert!(!pci_display_class("0x020000"));
        assert!(!pci_display_class(""));
    }

    #[test]
    fn pci_ids_parses_vendor_and_device() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pci.ids");
        write(
            &file,
            "# comment\n\n8086  Intel Corporation\n\t2684  HD Graphics\n\t1a60  Xeon\n10de  NVIDIA Corporation\n\t2684  GeForce RTX\n",
        );
        let map = parse_pci_ids(&file);
        assert_eq!(
            map.get(&(0x8086, 0x2684)).unwrap(),
            &("HD Graphics".into(), "Intel Corporation".into())
        );
        assert_eq!(map.get(&(0x10de, 0x2684)).unwrap().0, "GeForce RTX");
        assert!(!map.contains_key(&(0x8086, 0x9999)));
    }
}
