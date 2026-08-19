use crate::core::model::{Category, Section};
use sysinfo::{DiskKind, Disks, Networks, System};

#[cfg(target_os = "linux")]
mod cpuinfo;
#[cfg(target_os = "linux")]
mod devices;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::LinuxCollector as DefaultCollector;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
mod windows_cpuid;
#[cfg(target_os = "windows")]
mod windows_smbios;
#[cfg(target_os = "windows")]
mod windows_smart;
#[cfg(target_os = "windows")]
mod windows_gpu_detail;
#[cfg(target_os = "windows")]
mod windows_hwmon;
#[cfg(target_os = "windows")]
mod windows_ids;
#[cfg(target_os = "windows")]
mod windows_monitor;
#[cfg(target_os = "windows")]
mod windows_usb;
#[cfg(target_os = "windows")]
mod windows_pcie;
#[cfg(target_os = "windows")]
mod windows_sound;
#[cfg(target_os = "windows")]
pub use windows::WindowsCollector as DefaultCollector;

/// Sections derived purely from `sysinfo`; shared by both platforms so the
/// inventory stays identical in shape everywhere.
pub fn sysinfo_sections(sys: &System, disks: &Disks, networks: &Networks) -> Vec<Section> {
    let mut sections = Vec::new();

    let mut system = Section::new(Category::System);
    system.push(
        "OS",
        System::long_os_version()
            .or_else(System::name)
            .unwrap_or_else(|| "Unknown".into()),
    );
    system.push(
        "Kernel",
        System::kernel_version().unwrap_or_else(|| "Unknown".into()),
    );
    system.push(
        "Hostname",
        System::host_name().unwrap_or_else(|| "Unknown".into()),
    );
    system.push("Uptime", format_uptime(System::uptime()));
    sections.push(system);

    let mut cpu = Section::new(Category::Cpu);
    if let Some(first) = sys.cpus().first() {
        cpu.push("Name", first.brand());
        cpu.push("Vendor", first.vendor_id());
        cpu.push("Logical cores", sys.cpus().len().to_string());
        cpu.push(
            "Physical cores",
            System::physical_core_count()
                .map(|c| c.to_string())
                .unwrap_or_else(|| "Unknown".into()),
        );
        let max_freq = sys.cpus().iter().map(|c| c.frequency()).max().unwrap_or(0);
        if max_freq > 0 {
            cpu.push(
                "Max frequency",
                format!("{:.2} GHz", max_freq as f64 / 1000.0),
            );
        }
    } else {
        cpu.push("Name", "Unavailable".to_string());
    }
    sections.push(cpu);

    let mut mem = Section::new(Category::Memory);
    let total = sys.total_memory();
    mem.push("Total", crate::core::model::format_bytes(total));
    mem.push(
        "Used",
        format!(
            "{} ({:.1}%)",
            crate::core::model::format_bytes(sys.used_memory()),
            percent(sys.used_memory(), total)
        ),
    );
    mem.push(
        "Swap total",
        crate::core::model::format_bytes(sys.total_swap()),
    );
    mem.push(
        "Swap used",
        crate::core::model::format_bytes(sys.used_swap()),
    );
    sections.push(mem);

    let mut storage = Section::new(Category::Storage);
    for disk in disks.list() {
        if !matches!(disk.kind(), DiskKind::HDD | DiskKind::SSD) {
            continue;
        }
        storage.push(
            disk.name().to_string_lossy(),
            format!(
                "{} free of {} ({} {})",
                crate::core::model::format_bytes(disk.available_space()),
                crate::core::model::format_bytes(disk.total_space()),
                disk.file_system().to_string_lossy(),
                disk.mount_point().display()
            ),
        );
    }
    if !storage.is_empty() {
        sections.push(storage);
    }

    let mut net = Section::new(Category::Network);
    for (name, data) in networks {
        if data.total_received() == 0 && data.total_transmitted() == 0 {
            continue;
        }
        net.push(
            name,
            format!(
                "{} received / {} transmitted",
                crate::core::model::format_bytes(data.total_received()),
                crate::core::model::format_bytes(data.total_transmitted())
            ),
        );
    }
    if !net.is_empty() {
        sections.push(net);
    }

    sections
}

fn percent(part: u64, whole: u64) -> f64 {
    if whole == 0 {
        0.0
    } else {
        part as f64 * 100.0 / whole as f64
    }
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let mins = (secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

pub fn captured_at() -> String {
    chrono::Local::now().to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_formatting() {
        assert_eq!(format_uptime(45), "0m");
        assert_eq!(format_uptime(3_660), "1h 1m");
        assert_eq!(format_uptime(90_000), "1d 1h 0m");
    }

    #[test]
    fn percent_handles_zero() {
        assert_eq!(percent(0, 0), 0.0);
        assert_eq!(percent(50, 100), 50.0);
    }
}
