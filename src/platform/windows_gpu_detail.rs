use std::collections::HashSet;
use std::ffi::c_void;

use crate::core::model::{Category, Section, SensorKind, SensorReading};

fn wide_string(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe extern "system" {
    fn LoadLibraryW(lp_file_name: *const u16) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const i8) -> *mut c_void;
    fn FreeLibrary(h_module: *mut c_void) -> i32;
}

pub struct NvidiaGpuInfo {
    pub name: String,
    pub driver_version: String,
    pub memory_total_mb: Option<u64>,
    pub memory_used_mb: Option<u64>,
    pub clock_graphics_mhz: Option<u64>,
    pub clock_memory_mhz: Option<u64>,
    pub temperature_c: Option<u32>,
    pub power_draw_w: Option<f32>,
}

fn nvidia_smi_query_windows() -> Vec<NvidiaGpuInfo> {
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
            memory_total_mb: parse_num(fields[1]),
            memory_used_mb: parse_num(fields[2]),
            clock_graphics_mhz: parse_num(fields[4]),
            clock_memory_mhz: parse_num(fields[5]),
            temperature_c: parse_num(fields[6]).map(|v| v as u32),
            power_draw_w: fields[7]
                .trim()
                .strip_suffix(" W")
                .or_else(|| fields[7].trim().strip_suffix("W"))
                .and_then(|s| s.parse::<f32>().ok())
                .or_else(|| fields[7].trim().parse::<f32>().ok()),
            driver_version: fields[8].trim().to_string(),
        });
    }
    gpus
}

fn parse_num(s: &str) -> Option<u64> {
    let s = s.trim();
    let s = s
        .strip_suffix(" MiB")
        .or_else(|| s.strip_suffix("MHz"))
        .or_else(|| s.strip_suffix(" MB"))
        .unwrap_or(s);
    s.trim().parse::<u64>().ok()
}

fn registry_gpu_enrichment() -> Vec<(String, String)> {
    let mut entries = Vec::new();
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(base) = hklm.open_subkey(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
    ) else {
        return entries;
    };
    let mut seen = HashSet::new();
    for index in 0..32u32 {
        let Ok(key) = base.open_subkey(format!("{index:04}")) else {
            continue;
        };
        let desc: Result<String, _> = key.get_value("DriverDesc");
        let Ok(name) = desc else {
            continue;
        };
        if !seen.insert(name.clone()) {
            continue;
        }
        let vendor: String = key.get_value("ProviderName").unwrap_or_default();
        let hw_ver: String = key.get_value("HardwareVersion").unwrap_or_default();
        let driver_ver: String = key.get_value("DriverVersion").unwrap_or_default();
        let sub_ids: String = key.get_value("MatchingDeviceId").unwrap_or_default();
        let vdd: String = key.get_value("VDD").unwrap_or_default();

        let resolved_vendor = super::windows_ids::resolve_pnp_id(&sub_ids);
        let vendor_display = if resolved_vendor != "Unknown" {
            resolved_vendor
        } else {
            vendor
        };

        let mut detail = vendor_display;
        if !driver_ver.is_empty() {
            detail.push_str(&format!("  Driver: {driver_ver}"));
        }
        if !hw_ver.is_empty() {
            detail.push_str(&format!("  HW: {hw_ver}"));
        }
        if !vdd.is_empty() {
            detail.push_str(&format!("  BIOS: {vdd}"));
        }
        if !sub_ids.is_empty() {
            detail.push_str(&format!("  [{sub_ids}]"));
        }

        let driver_date = String::new();
        if !driver_date.is_empty() {
            detail.push_str(&format!("  Date: {driver_date}"));
        }

        if let Some((gpu_name, eu, alu, xe)) = intel_gpu_arch_info(&sub_ids) {
            entries.push((format!("{name} Codename"), gpu_name));
            entries.push((
                format!("{name} Architecture"),
                format!("{eu} EUs, {alu} ALUs, {xe} Xe Cores"),
            ));
        }

        let bar_path = format!(r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{index:04}");
        if let Ok(bar_key) = hklm.open_subkey(&bar_path) {
            if bar_key.get_value::<String, _>("EnableResizableBAR").is_ok() {
                entries.push((format!("{name} ReBAR"), "Supported (registry key found)".to_string()));
            }
            let pfn: Result<String, _> = bar_key.get_value("PrefetchMemoryLength");
            if let Ok(size_str) = pfn
                && !size_str.is_empty()
            {
                entries.push((format!("{name} BAR Size"), size_str));
            }
        }

        entries.push((name, detail));
    }
    entries
}

const INTEL_GPU_SPECS: &[(u16, &str, u32, u32, u32)] = &[
    (0x4690, "Intel UHD Graphics 770", 32, 256, 2),
    (0x4692, "Intel UHD Graphics 770", 32, 256, 2),
    (0x46D0, "Intel UHD Graphics 770", 32, 256, 2),
    (0x46C8, "Intel UHD Graphics 730", 24, 192, 2),
    (0x46D2, "Intel UHD Graphics 730", 24, 192, 2),
    (0x9A49, "Intel UHD Graphics 750", 32, 256, 1),
    (0x9A41, "Intel UHD Graphics 630", 24, 192, 1),
    (0x3E92, "Intel UHD Graphics 630", 24, 192, 1),
    (0x3E91, "Intel UHD Graphics 630", 24, 192, 1),
    (0x3E9B, "Intel UHD Graphics 630", 24, 192, 1),
    (0x9BC8, "Intel UHD Graphics 630", 24, 192, 1),
];

fn intel_gpu_arch_info(sub_ids: &str) -> Option<(String, u32, u32, u32)> {
    if let Some(dev_start) = sub_ids.find("DEV_") {
        let hex = &sub_ids[dev_start + 4..dev_start + 8];
        if let Ok(dev_id) = u16::from_str_radix(hex, 16) {
            for &(id, name, eu, alu, xe_cores) in INTEL_GPU_SPECS {
                if id == dev_id {
                    return Some((name.to_string(), eu, alu, xe_cores));
                }
            }
        }
    }
    None
}

fn wmi_gpu_query() -> Vec<(String, String)> {
    let mut entries = Vec::new();

    let output = match std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | \
             ForEach-Object { \"$($_.Name)|$($_.DriverVersion)|$($_.AdapterRAM)|$($_.VideoModeDescription)|$($_.CurrentHorizontalResolution)|$($_.CurrentVerticalResolution)|$($_.MaxRefreshRate)\" }",
        ])
        .output()
    {
        Ok(o) if o.status.success() => o.stdout,
        _ => return entries,
    };

    let text = String::from_utf8_lossy(&output);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.splitn(7, '|').collect();
        if fields.len() < 2 {
            continue;
        }
        let gpu_name = fields[0].trim().to_string();
        let driver_ver = fields[1].trim().to_string();
        if !driver_ver.is_empty() {
            entries.push((format!("{gpu_name} WMI Driver"), driver_ver));
        }
        if fields.len() > 2 {
            let ram: u64 = fields[2].trim().parse().unwrap_or(0);
            if ram > 0 {
                let ram_mb = ram / (1024 * 1024);
                entries.push((format!("{gpu_name} Adapter RAM"), format!("{ram_mb} MB")));
            }
        }
        if fields.len() > 4 {
            let h_res = fields[4].trim();
            let v_res = fields[5].trim();
            if !h_res.is_empty() && !v_res.is_empty() && h_res != "0" && v_res != "0" {
                entries.push(
                    (format!("{gpu_name} Current Resolution"),
                     format!("{}x{}", h_res, v_res)),
                );
            }
        }
        if fields.len() > 6 {
            let refresh = fields[6].trim();
            if !refresh.is_empty() && refresh != "0" {
                entries.push(
                    (format!("{gpu_name} Max Refresh Rate"),
                     format!("{} Hz", refresh)),
                );
            }
        }
    }

    entries
}

fn try_nvapi_dll() -> Option<String> {
    let dll_names = ["nvapi64.dll", "nvapi.dll"];
    for dll in &dll_names {
        let wide = wide_string(dll);
        let h = unsafe { LoadLibraryW(wide.as_ptr()) };
        if !h.is_null() {
            let proc =
                unsafe { GetProcAddress(h, c"nvapi_QueryInterface".as_ptr()) };
            let result = if !proc.is_null() {
                format!("{dll} loaded, nvapi_QueryInterface found")
            } else {
                format!("{dll} loaded, QueryInterface not found")
            };
            unsafe {
                FreeLibrary(h);
            }
            return Some(result);
        }
    }
    None
}

fn try_adl_dll() -> Option<String> {
    let dll_names = ["atiadlxx.dll", "atiadl.dll"];
    for dll in &dll_names {
        let wide = wide_string(dll);
        let h = unsafe { LoadLibraryW(wide.as_ptr()) };
        if !h.is_null() {
            let proc = unsafe {
                GetProcAddress(h, c"ADL_Main_Control_Create".as_ptr())
            };
            let result = if !proc.is_null() {
                format!("{dll} loaded, ADL_Main_Control_Create found")
            } else {
                format!("{dll} loaded, ADL not found")
            };
            unsafe {
                FreeLibrary(h);
            }
            return Some(result);
        }
    }
    None
}

pub fn gpu_driver_status() -> Vec<String> {
    let mut status = Vec::new();
    if let Some(msg) = try_nvapi_dll() {
        status.push(format!("NVAPI: {msg}"));
    }
    if let Some(msg) = try_adl_dll() {
        status.push(format!("ADL: {msg}"));
    }
    status
}

pub fn enrich_gpu_section(sections: &mut [Section]) {
    let registry_entries = registry_gpu_enrichment();
    if let Some(gpu_sec) = sections.iter_mut().find(|s| s.category == Category::Gpu) {
        for (name, detail) in registry_entries {
            let already = gpu_sec.entries.iter().any(|e| e.label == name);
            if !already {
                gpu_sec.push(name, detail);
            }
        }
    }

    if let Some(gpu_sec) = sections.iter_mut().find(|s| s.category == Category::Gpu) {
        let mut sub_ids = String::new();
        for entry in &gpu_sec.entries {
            if let Some(start) = entry.value.find("[VEN_")
            && let Some(end) = entry.value[start..].find(']')
        {
            sub_ids = entry.value[start + 1..start + end].to_string();
            break;
        }
        }
        if let Some((name, eu_count, alu_count, xe_cores)) = intel_gpu_arch_info(&sub_ids) {
            let label = if gpu_sec.entries.iter().any(|e| e.label == name) {
                name
            } else {
                gpu_sec.entries.iter()
                    .find(|e| e.value.contains("Intel"))
                    .map(|e| e.label.clone())
                    .unwrap_or_else(|| name)
            };
            let arch_detail = format!(
                "{} EUs, {} ALUs, {} Xe Cores",
                eu_count, alu_count, xe_cores
            );
            if !gpu_sec.entries.iter().any(|e| e.label.contains("EUs")) {
                gpu_sec.push(format!("{label} Architecture"), arch_detail);
            }
        }
    }

    let wmi_entries = wmi_gpu_query();
    if !wmi_entries.is_empty()
        && let Some(gpu_sec) = sections.iter_mut().find(|s| s.category == Category::Gpu)
    {
        for (name, detail) in wmi_entries {
            let already = gpu_sec.entries.iter().any(|e| e.label == name);
            if !already {
                gpu_sec.push(name, detail);
            }
        }
    }

    let nvidia_gpus = nvidia_smi_query_windows();
    if nvidia_gpus.is_empty() {
        return;
    }
    let Some(gpu_sec) = sections.iter_mut().find(|s| s.category == Category::Gpu) else {
        return;
    };

    for info in &nvidia_gpus {
        if let Some(total) = info.memory_total_mb {
            let label = format!("{} VRAM", info.name);
            let mut value = format!("{total} MiB");
            if let Some(used) = info.memory_used_mb {
                value.push_str(&format!(" ({used} MiB used)"));
            }
            gpu_sec.push(label, value);
        }
        if let Some(freq) = info.clock_graphics_mhz {
            gpu_sec.push(
                format!("{} Core Clock", info.name),
                format!("{freq} MHz"),
            );
        }
        if let Some(freq) = info.clock_memory_mhz {
            gpu_sec.push(
                format!("{} Memory Clock", info.name),
                format!("{freq} MHz"),
            );
        }
        gpu_sec.push(
            format!("{} Driver", info.name),
            info.driver_version.clone(),
        );
        crate::log_info!(
            "nvidia-smi: {} driver={}",
            info.name,
            info.driver_version
        );
    }
}

pub fn gpu_sensors() -> Vec<SensorReading> {
    let mut sensors = Vec::new();
    let gpus = nvidia_smi_query_windows();
    for info in &gpus {
        if let Some(temp) = info.temperature_c {
            sensors.push(SensorReading::new(
                format!("{} Temperature", info.name),
                SensorKind::Temperature,
                temp as f32,
            ));
        }
        if let Some(power) = info.power_draw_w {
            sensors.push(SensorReading::new(
                format!("{} Power", info.name),
                SensorKind::Power,
                power,
            ));
        }
        if let Some(freq) = info.clock_graphics_mhz {
            sensors.push(SensorReading::new(
                format!("{} Core Clock", info.name),
                SensorKind::Frequency,
                freq as f32 / 1000.0,
            ));
        }
        if let Some(freq) = info.clock_memory_mhz {
            sensors.push(SensorReading::new(
                format!("{} Memory Clock", info.name),
                SensorKind::Frequency,
                freq as f32 / 1000.0,
            ));
        }
        if let (Some(total), Some(used)) = (info.memory_total_mb, info.memory_used_mb) {
            sensors.push(SensorReading::new(
                format!("{} VRAM Used", info.name),
                SensorKind::Load,
                used as f32 * 100.0 / total as f32,
            ));
        }
    }

    if gpus.is_empty() {
        let output = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | \
                 ForEach-Object { \"$($_.Name)|$($_.CurrentBitsPerPixel)|$($_.CurrentHorizontalResolution)|$($_.CurrentVerticalResolution)|$($_.DriverVersion)\" }",
            ])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();

        for line in output.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.splitn(5, '|').collect();
            if fields.len() < 2 {
                continue;
            }
            let gpu_name = fields[0].trim();
            if fields.len() > 4 {
                let driver = fields[4].trim();
                if !driver.is_empty() {
                    sensors.push(SensorReading {
                        name: format!("{gpu_name} Driver Version"),
                        kind: SensorKind::Current,
                        unit: String::new(),
                        value: driver
                            .split('.')
                            .next()
                            .and_then(|s| s.parse::<f32>().ok())
                            .unwrap_or(0.0),
                    });
                }
            }
            let h_res = fields.get(2).map(|s| s.trim()).unwrap_or("");
            let v_res = fields.get(3).map(|s| s.trim()).unwrap_or("");
            if !h_res.is_empty() && !v_res.is_empty() && h_res != "0" && v_res != "0"
                && let (Ok(h), Ok(v)) = (h_res.parse::<u32>(), v_res.parse::<u32>())
            {
                let total_pixels = h * v;
                let max_1080p = 1920 * 1080;
                let load_pct = (total_pixels as f64 / max_1080p as f64 * 100.0) as f32;
                sensors.push(SensorReading::new(
                    format!("{gpu_name} Resolution Load"),
                    SensorKind::Load,
                    load_pct.min(100.0),
                ));
            }
        }
    }

    sensors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_num_handles_variants() {
        assert_eq!(parse_num("2048 MiB"), Some(2048));
        assert_eq!(parse_num("954 MHz"), Some(954));
        assert_eq!(parse_num("42"), Some(42));
        assert!(parse_num("N/A").is_none());
    }
}
