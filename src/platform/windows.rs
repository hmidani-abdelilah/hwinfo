use sysinfo::{Components, Disks, Networks, System};

use crate::core::collector::Collector;
use crate::core::model::{Category, DeviceInfo, Sample, Section, SensorKind, SensorReading};
use crate::platform::{captured_at, sysinfo_sections};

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

pub struct WindowsCollector {
    sys: System,
    components: Components,
    summary: DeviceInfo,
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
        let gpu = gpu_section();
        if !gpu.is_empty() {
            sections.push(gpu);
        }
        crate::log_info!("thermal components detected: {}", components.len());

        let summary = DeviceInfo {
            sections,
            captured_at: captured_at(),
        };
        WindowsCollector {
            sys,
            components,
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

        for component in &self.components {
            sensors.push(SensorReading::new(
                component.label().to_string(),
                SensorKind::Temperature,
                component.temperature(),
            ));
        }

        Sample {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sensors,
        }
    }
}
