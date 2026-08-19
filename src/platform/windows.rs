use std::time::Instant;
use sysinfo::{Components, Disks, Networks, System};

use crate::core::collector::Collector;
use crate::core::model::{Category, DeviceInfo, Sample, Section, SensorKind, SensorReading};
use crate::platform::{captured_at, sysinfo_sections};
use crate::platform::{
    windows_cpuid, windows_gpu_detail, windows_hwmon, windows_monitor, windows_pcie,
    windows_smart, windows_smbios, windows_sound, windows_usb,
};

/// Best-effort GPU name from the display class registry key.
fn gpu_section() -> Section {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;

    let mut sec = Section::new(Category::Gpu);
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(base) = hklm.open_subkey(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
    ) else {
        crate::log_warn!("unable to open display class registry key");
        return sec;
    };
    let mut seen = std::collections::HashSet::new();
    for index in 0..32u32 {
        let Ok(key) = base.open_subkey(format!("{index:04}")) else {
            continue;
        };
        let driver_desc: Result<String, _> = key.get_value("DriverDesc");
        let Ok(name) = driver_desc else { continue };
        let Ok(vendor_id): Result<String, _> = key.get_value("ProviderName") else {
            continue;
        };
        let pci_id: Result<String, _> = key.get_value("MatchingDeviceId");
        let detail = match pci_id {
            Ok(id) => format!("{vendor_id}  [{id}]"),
            Err(_) => vendor_id,
        };
        if seen.insert(name.clone()) {
            sec.push(name, detail);
        }
    }
    sec
}

#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    _reserved: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

unsafe extern "system" {
    fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
}

fn battery_sensors() -> Vec<SensorReading> {
    let mut sensors = Vec::new();
    let mut status = SystemPowerStatus {
        ac_line_status: 0,
        battery_flag: 0,
        battery_life_percent: 0,
        _reserved: 0,
        battery_life_time: 0,
        battery_full_life_time: 0,
    };
    // SAFETY: GetSystemPowerStatus is a simple Win32 call with a small fixed-size struct.
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    if ok == 0 {
        return sensors;
    }
    if status.battery_life_percent < 255 {
        sensors.push(SensorReading::new(
            "Battery Charge",
            SensorKind::Load,
            status.battery_life_percent as f32,
        ));
    }
    if status.battery_life_time > 0 && status.battery_life_time < 0xFFFF_FFFF {
        let hours = status.battery_life_time as f32 / 3600.0;
        sensors.push(SensorReading {
            name: "Battery Remaining".into(),
            kind: SensorKind::Current,
            unit: "h".into(),
            value: hours,
        });
    }
    let charging = status.ac_line_status == 1;
    sensors.push(SensorReading {
        name: "Battery AC".into(),
        kind: SensorKind::Current,
        unit: "".into(),
        value: if charging { 1.0 } else { 0.0 },
    });
    sensors
}

fn wmi_thermal_zone_temperatures() -> Vec<SensorReading> {
    use std::process::Command;

    let output = match Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance MSAcpi_ThermalZoneTemperature -Namespace root/WMI \
             -ErrorAction SilentlyContinue | \
             ForEach-Object { \"$($_.InstanceName)|$($_.CurrentTemperature)\" }",
        ])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return Vec::new(),
    };

    let text = String::from_utf8_lossy(&output);
    let mut sensors = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((zone, temp_raw)) = line.rsplit_once('|')
            && let Ok(temp_tenths) = temp_raw.trim().parse::<f32>()
        {
            let celsius = temp_tenths / 10.0 - 273.15;
            if celsius > 0.0 && celsius < 150.0 {
                let zone_name = zone
                    .rsplit('\\')
                    .next()
                    .unwrap_or("ThermalZone");
                sensors.push(SensorReading::new(
                    format!("{zone_name} Temperature"),
                    SensorKind::Temperature,
                    celsius,
                ));
            }
        }
    }
    sensors
}

fn wmi_dram_frequency_sensor() -> Option<SensorReading> {
    use std::process::Command;
    let output = match Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue | \
             Select-Object -First 1 -ExpandProperty Speed",
        ])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return None,
    };
    let text = String::from_utf8_lossy(&output).trim().to_string();
    let speed: f32 = text.parse().ok()?;
    if speed > 0.0 {
        Some(SensorReading {
            name: "DRAM Frequency".into(),
            kind: SensorKind::Frequency,
            unit: "MHz".into(),
            value: speed,
        })
    } else {
        None
    }
}

type NetSnapshot = std::collections::HashMap<String, (u64, u64)>;

fn enrich_network_sections(sections: &mut [Section]) {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let Ok(base) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}",
    ) else {
        return;
    };

    let mut net_map: std::collections::HashMap<String, Section> = std::collections::HashMap::new();

    for idx in 0..64u32 {
        let Ok(key) = base.open_subkey(format!("{idx:04}")) else {
            continue;
        };
        let driver_desc: Result<String, _> = key.get_value("DriverDesc");
        let Ok(name) = driver_desc else {
            continue;
        };
        if name.is_empty() {
            continue;
        }

        let mac: Result<String, _> = key.get_value("NetworkAddress");
        let speed: Result<String, _> = key.get_value("Speed");
        let driver_ver: Result<String, _> = key.get_value("DriverVersion");
        let driver_date: Result<String, _> = key.get_value("DriverDate");
        let mfg: Result<String, _> = key.get_value("Manufacturer");
        let _driver_prov: Result<String, _> = key.get_value("DriverProviderName");

        let display_speed = match speed.as_deref() {
            Ok("0") => None,
            Ok(s) if !s.is_empty() => Some(format!("{} bps", s)),
            _ => {
                let media_type: Result<String, _> = key.get_value("MediaType");
                let conn_type: Result<String, _> = key.get_value("NetConnectionID");
                match (conn_type, media_type) {
                    (Result::Ok(ct), _) if !ct.is_empty() => Some(ct),
                    _ => None,
                }
            }
        };

        if mac.as_deref().ok().map(|s| s.len()).unwrap_or(0) < 12
            && speed.is_err()
            && driver_ver.is_err()
        {
            continue;
        }

        let mut sec = Section::new(Category::Network);
        if let Result::Ok(m) = mac
            && m.len() >= 12
        {
            let formatted: String = m
                .as_bytes()
                .chunks(2)
                .map(|c| std::str::from_utf8(c).unwrap_or("?"))
                .collect::<Vec<_>>()
                .join(":");
            sec.push("MAC Address", formatted);
        }
        if let Some(s) = display_speed {
            sec.push("Link Speed", s);
        }
        if let Result::Ok(v) = driver_ver {
            sec.push("Driver Version", v);
        }
        if let Result::Ok(d) = driver_date {
            sec.push("Driver Date", d);
        }
        if let Result::Ok(m) = mfg
            && !m.is_empty()
        {
            sec.push("Manufacturer", m);
        }

        if !sec.is_empty() {
            net_map.insert(name, sec);
        }
    }

    for sec in sections.iter_mut().filter(|s| s.category == Category::Network) {
        for entry in sec.entries.clone() {
            if let Some(net_sec) = net_map.get_mut(&entry.label) {
                for ne in net_sec.entries.clone() {
                    if !sec.entries.iter().any(|e| e.label == ne.label) {
                        sec.push(ne.label, ne.value);
                    }
                }
            }
        }
    }
}

fn system_security_info() -> Vec<(String, String)> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let mut info = Vec::new();

    if let Result::Ok(hklm) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SYSTEM\CurrentControlSet\Control",
    ) && let Result::Ok(val) = hklm.get_value::<String, _>("PEFirmwareType")
    {
        let fw = match val.trim() {
            "1" => "UEFI",
            "2" => "Legacy BIOS",
            _ => &val,
        };
        info.push(("UEFI Boot".into(), fw.into()));
    }

    if let Result::Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SYSTEM\CurrentControlSet\Control\SecureBoot\State",
    ) {
        let sb: Result<u32, _> = key.get_value("UEFISecureBootEnabled");
        let val = match sb {
            Ok(1) => "Enabled",
            Ok(_) => "Disabled",
            Err(_) => "Unknown",
        };
        info.push(("Secure Boot".into(), val.into()));
    }

    if let Result::Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SYSTEM\CurrentControlSet\Control\DeviceGuard",
    ) {
        let hvci: Result<u32, _> = key.get_value("EnableVirtualizationBasedSecurity");
        let val = match hvci {
            Ok(1) => "Enabled",
            Ok(_) => "Disabled",
            Err(_) => "Unknown",
        };
        info.push(("Virtualization Based Security".into(), val.into()));
    }

    if let Ok(user) = std::env::var("USERNAME")
        && !user.is_empty()
    {
        info.push(("Username".into(), user));
    }

    if let Result::Ok(hklm) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
    ) {
        let product: Result<String, _> = hklm.get_value("ProductName");
        if let Result::Ok(p) = product
            && !p.is_empty()
        {
            info.push(("Product Name".into(), p));
        }
        let build: Result<String, _> = hklm.get_value("CurrentBuild");
        if let Result::Ok(b) = build {
            let ubr: Result<u32, _> = hklm.get_value("UBR");
            let display = match ubr {
                Ok(ubr_val) => format!("{}.{}", b, ubr_val),
                Err(_) => b,
            };
            info.push(("Build Number".into(), display));
        }
    }

    info
}

pub struct WindowsCollector {
    sys: System,
    components: Components,
    networks: Networks,
    net_prev: Option<(NetSnapshot, Instant)>,
    smart_prev: Option<Instant>,
    summary: DeviceInfo,
}

impl Default for WindowsCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsCollector {
    pub fn new() -> Self {
        crate::log_info!("initializing Windows collector");
        let mut sys = System::new_all();
        sys.refresh_all();
        let disks = Disks::new_with_refreshed_list();
        let networks = Networks::new_with_refreshed_list();
        let components = Components::new_with_refreshed_list();

        let mut sections = sysinfo_sections(&sys, &disks, &networks);

        if let Some(sys_sec) = sections.iter_mut().find(|s| s.category == Category::System) {
            let sec_info = system_security_info();
            for (label, value) in &sec_info {
                if !sys_sec.entries.iter().any(|e| e.label == *label) {
                    sys_sec.push(label.clone(), value.clone());
                }
            }
        }

        let gpu = gpu_section();
        if !gpu.is_empty() {
            sections.push(gpu);
        }

        let cpu_detail = windows_cpuid::cpu_info_section();
        if !cpu_detail.is_empty()
            && let Some(cpu_sec) = sections.iter_mut().find(|s| s.category == Category::Cpu)
        {
            for entry in &cpu_detail.entries {
                if !cpu_sec.entries.iter().any(|e| e.label == entry.label) {
                    cpu_sec.push(entry.label.clone(), entry.value.clone());
                }
            }
        }

        let smbios = windows_smbios::smbios_sections();
        for sec in &smbios {
            if !sec.is_empty() {
                if let Some(existing) = sections
                    .iter_mut()
                    .find(|s| s.category == sec.category)
                {
                    for entry in &sec.entries {
                        if !existing.entries.iter().any(|e| e.label == entry.label) {
                            existing.push(entry.label.clone(), entry.value.clone());
                        }
                    }
                } else {
                    sections.push(sec.clone());
                }
            }
        }

        let mem_modules = windows_smbios::smbios_memory_modules();
        if !mem_modules.is_empty()
            && let Some(mem_sec) = sections.iter_mut().find(|s| s.category == Category::Memory)
        {
            for (i, module) in mem_modules.iter().enumerate() {
                let mut detail = format!("{} {} @ {}", module.size, module.kind, module.speed);
                if !module.configured_speed.is_empty()
                    && module.configured_speed != module.speed
                {
                    detail.push_str(&format!(" (configured: {})", module.configured_speed));
                }
                mem_sec.push(format!("Module {}", i + 1), detail);
                if !module.manufacturer.is_empty() {
                    mem_sec.push(
                        format!("Module {} Manufacturer", i + 1),
                        module.manufacturer.clone(),
                    );
                }
                if !module.part_number.is_empty() {
                    mem_sec.push(
                        format!("Module {} Part Number", i + 1),
                        module.part_number.clone(),
                    );
                }
                if !module.serial_number.is_empty() {
                    mem_sec.push(
                        format!("Module {} Serial", i + 1),
                        module.serial_number.clone(),
                    );
                }
                if !module.voltage.is_empty() && module.voltage != "Unknown" {
                    mem_sec.push(
                        format!("Module {} Voltage", i + 1),
                        module.voltage.clone(),
                    );
                }
                if !module.ranks.is_empty() && module.ranks != "Unknown" {
                    mem_sec.push(
                        format!("Module {} Ranks", i + 1),
                        module.ranks.clone(),
                    );
                }
                if !module.bus_width.is_empty() && module.bus_width != "Unknown" {
                    mem_sec.push(
                        format!("Module {} Bus Width", i + 1),
                        module.bus_width.clone(),
                    );
                }
                if !module.supported_cas_latencies.is_empty() {
                    mem_sec.push(
                        format!("Module {} CAS Latencies", i + 1),
                        module.supported_cas_latencies.clone(),
                    );
                }
                for (freq, timings) in &module.timing_profiles {
                    mem_sec.push(
                        format!("Module {} @ {freq}", i + 1),
                        timings.clone(),
                    );
                }
            }
            crate::log_info!(
                "memory: {} populated modules via SMBIOS",
                mem_modules.len()
            );
        }

        windows_smart::enrich_storage_section(&mut sections);
        windows_gpu_detail::enrich_gpu_section(&mut sections);

        let monitor_secs = windows_monitor::monitor_sections();
        for sec in &monitor_secs {
            if !sec.is_empty() {
                if let Some(existing) = sections
                    .iter_mut()
                    .find(|s| s.category == sec.category)
                {
                    for entry in &sec.entries {
                        if !existing.entries.iter().any(|e| e.label == entry.label) {
                            existing.push(entry.label.clone(), entry.value.clone());
                        }
                    }
                } else {
                    sections.push(sec.clone());
                }
            }
        }

        let usb_secs = windows_usb::usb_device_sections();
        for sec in &usb_secs {
            if !sec.is_empty() {
                if let Some(existing) = sections
                    .iter_mut()
                    .find(|s| s.category == sec.category)
                {
                    for entry in &sec.entries {
                        if !existing.entries.iter().any(|e| e.label == entry.label) {
                            existing.push(entry.label.clone(), entry.value.clone());
                        }
                    }
                } else {
                    sections.push(sec.clone());
                }
            }
        }

        let pci_secs = windows_pcie::pci_device_sections();
        for sec in &pci_secs {
            if !sec.is_empty() {
                if let Some(existing) = sections
                    .iter_mut()
                    .find(|s| s.category == sec.category)
                {
                    for entry in &sec.entries {
                        if !existing.entries.iter().any(|e| e.label == entry.label) {
                            existing.push(entry.label.clone(), entry.value.clone());
                        }
                    }
                } else {
                    sections.push(sec.clone());
                }
            }
        }

        let driver_status = windows_gpu_detail::gpu_driver_status();
        for status in &driver_status {
            crate::log_info!("GPU driver: {status}");
        }

        let sound_secs = windows_sound::sound_sections();
        for sec in &sound_secs {
            if !sec.is_empty() {
                sections.push(sec.clone());
            }
        }

        enrich_network_sections(&mut sections);

        crate::log_info!("thermal components detected: {}", components.len());

        let summary = DeviceInfo {
            sections,
            captured_at: captured_at(),
        };
        WindowsCollector {
            sys,
            components,
            networks,
            net_prev: None,
            smart_prev: None,
            summary,
        }
    }
}

impl Collector for WindowsCollector {
    fn summary(&mut self) -> &DeviceInfo {
        &self.summary
    }

    fn refresh(&mut self) -> Sample {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.components.refresh(false);

        let now = Instant::now();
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
            let freq_mhz = cpu.frequency();
            if freq_mhz > 0 {
                sensors.push(SensorReading {
                    name: format!("CPU #{i} Clock"),
                    kind: SensorKind::Frequency,
                    unit: "MHz".into(),
                    value: freq_mhz as f32,
                });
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

        if let Some(reading) = wmi_dram_frequency_sensor() {
            sensors.push(reading);
        }

        let mut has_temp = false;
        for component in &self.components {
            let Some(temp) = component.temperature() else {
                crate::log_debug!(
                    "skipping component with no temperature: {}",
                    component.label()
                );
                continue;
            };
            has_temp = true;
            sensors.push(SensorReading::new(
                component.label().to_string(),
                SensorKind::Temperature,
                temp,
            ));
        }

        if !has_temp {
            sensors.extend(wmi_thermal_zone_temperatures());
        }

        sensors.extend(battery_sensors());

        sensors.extend(windows_gpu_detail::gpu_sensors());
        sensors.extend(windows_hwmon::hwmon_sensors());

        let smart_due = self
            .smart_prev
            .map(|t| now.duration_since(t).as_secs() >= 30)
            .unwrap_or(true);
        if smart_due {
            let drives = windows_smart::enumerate_physical_drives();
            for &drive_idx in &drives {
                if let Some(smart) = windows_smart::smart_info_windows(drive_idx) {
                    let tag = format!("Drive{drive_idx}");
                    if let Some(temp) = smart.temperature {
                        sensors.push(SensorReading::new(
                            format!("{tag} Temperature"),
                            SensorKind::Temperature,
                            temp as f32,
                        ));
                    }
                    if let Some(hours) = smart.power_on_hours {
                        sensors.push(SensorReading {
                            name: format!("{tag} Power-On Hours"),
                            kind: SensorKind::Current,
                            unit: "h".into(),
                            value: hours as f32,
                        });
                    }
                    if let Some(pct) = smart.nvme_percentage_used {
                        sensors.push(SensorReading::new(
                            format!("{tag} NVMe Wear"),
                            SensorKind::Load,
                            pct,
                        ));
                    }
                    if let Some(tbw) = smart.nvme_total_bytes_written {
                        sensors.push(SensorReading {
                            name: format!("{tag} Total Written"),
                            kind: SensorKind::Current,
                            unit: "GB".into(),
                            value: tbw as f32 / 1_000_000_000.0,
                        });
                    }
                    if let Some(tbr) = smart.nvme_total_bytes_read {
                        sensors.push(SensorReading {
                            name: format!("{tag} Total Read"),
                            kind: SensorKind::Current,
                            unit: "GB".into(),
                            value: tbr as f32 / 1_000_000_000.0,
                        });
                    }
                    if let Some(power) = smart.nvme_max_power_w {
                        sensors.push(SensorReading::new(
                            format!("{tag} Max Power"),
                            SensorKind::Power,
                            power,
                        ));
                    }
                    if let Some(cycles) = smart.nvme_power_cycles {
                        sensors.push(SensorReading {
                            name: format!("{tag} Power Cycles"),
                            kind: SensorKind::Current,
                            unit: String::new(),
                            value: cycles as f32,
                        });
                    }
                    if let Some(spare) = smart.nvme_available_spare {
                        sensors.push(SensorReading::new(
                            format!("{tag} NVMe Spare"),
                            SensorKind::Load,
                            spare,
                        ));
                    }
                    if let Some(media_errs) = smart.nvme_media_errors {
                        sensors.push(SensorReading {
                            name: format!("{tag} Media Errors"),
                            kind: SensorKind::Current,
                            unit: String::new(),
                            value: media_errs as f32,
                        });
                    }
                    if let Some(shutdowns) = smart.nvme_unsafe_shutdowns {
                        sensors.push(SensorReading {
                            name: format!("{tag} Unsafe Shutdowns"),
                            kind: SensorKind::Current,
                            unit: String::new(),
                            value: shutdowns as f32,
                        });
                    }
                }
            }
            self.smart_prev = Some(now);
        }

        self.networks.refresh(true);
        let mut current_net: std::collections::HashMap<String, (u64, u64)> =
            std::collections::HashMap::new();
        for (name, data) in self.networks.iter() {
            current_net.insert(name.clone(), (data.received(), data.transmitted()));
        }
        if let Some((ref prev, ref prev_time)) = self.net_prev {
            let dt = now.duration_since(*prev_time).as_secs_f64();
            if dt > 0.5 {
                for (name, (rx, tx)) in &current_net {
                    if let Some(&(prev_rx, prev_tx)) = prev.get(name) {
                        let raw_rx = (*rx as f64 - prev_rx as f64) / dt;
                        let raw_tx = (*tx as f64 - prev_tx as f64) / dt;
                        let rx_rate = raw_rx.max(0.0);
                        let tx_rate = raw_tx.max(0.0);
                        sensors.push(SensorReading {
                            name: format!("{name} Rx Rate"),
                            kind: SensorKind::Current,
                            unit: "KB/s".into(),
                            value: (rx_rate / 1024.0) as f32,
                        });
                        sensors.push(SensorReading {
                            name: format!("{name} Tx Rate"),
                            kind: SensorKind::Current,
                            unit: "KB/s".into(),
                            value: (tx_rate / 1024.0) as f32,
                        });
                    }
                }
            }
        }
        self.net_prev = Some((current_net, now));

        Sample {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sensors,
        }
    }
}
