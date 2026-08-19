use crate::core::model::{Category, Section};
use crate::platform::windows_ids::resolve_pci_vendor;

const HKEY_LOCAL_MACHINE: isize = 0x80000002;

unsafe extern "system" {
    fn RegOpenKeyExW(
        h_key: isize,
        lp_sub_key: *const u16,
        ul_options: u32,
        sam_desired: u32,
        phk_result: *mut isize,
    ) -> i32;

    fn RegQueryValueExW(
        h_key: isize,
        lp_value_name: *const u16,
        lp_reserved: *mut u32,
        lp_type: *mut u32,
        lp_data: *mut u8,
        lpcb_data: *mut u32,
    ) -> i32;

    fn RegEnumKeyExW(
        h_key: isize,
        dw_index: u32,
        lp_name: *mut u16,
        lpcch_name: *mut u32,
        lp_reserved: *mut u32,
        lp_class: *mut u16,
        lpcch_class: *mut u32,
        lpft_last_write: *mut u64,
    ) -> i32;

    fn RegCloseKey(h_key: isize) -> i32;
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_to_string(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

fn reg_open_key(parent: isize, path: &str) -> Option<isize> {
    let wide = to_wide(path);
    let mut h = 0isize;
    let rc = unsafe { RegOpenKeyExW(parent, wide.as_ptr(), 0, 0x20019, &mut h) };
    if rc == 0 { Some(h) } else { None }
}

fn reg_query_string(h: isize, name: &str) -> Option<String> {
    let wide_name = to_wide(name);
    let mut type_ = 0u32;
    let mut size = 0u32;
    let rc = unsafe {
        RegQueryValueExW(
            h,
            wide_name.as_ptr(),
            std::ptr::null_mut(),
            &mut type_,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if rc != 0 || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let rc = unsafe {
        RegQueryValueExW(
            h,
            wide_name.as_ptr(),
            std::ptr::null_mut(),
            &mut type_,
            buf.as_mut_ptr(),
            &mut size,
        )
    };
    if rc != 0 {
        return None;
    }
    if type_ == 1 || type_ == 2 {
        let wide: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Some(wide_to_string(&wide))
    } else {
        None
    }
}

fn reg_query_u32(h: isize, name: &str) -> Option<u32> {
    let wide_name = to_wide(name);
    let mut type_ = 0u32;
    let mut size = 4u32;
    let mut val = 0u32;
    let rc = unsafe {
        RegQueryValueExW(
            h,
            wide_name.as_ptr(),
            std::ptr::null_mut(),
            &mut type_,
            &mut val as *mut _ as *mut u8,
            &mut size,
        )
    };
    if rc == 0 { Some(val) } else { None }
}

fn reg_enum_subkeys(h: isize) -> Vec<String> {
    let mut keys = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut name = [0u16; 256];
        let mut name_len = 256u32;
        let rc = unsafe {
            RegEnumKeyExW(
                h,
                idx,
                name.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if rc != 0 {
            break;
        }
        keys.push(wide_to_string(&name[..name_len as usize]));
        idx += 1;
    }
    keys
}

#[derive(Debug, Clone, Default)]
pub struct PciDeviceInfo {
    pub name: String,
    #[allow(dead_code)]
    pub vendor_id: Option<u32>,
    #[allow(dead_code)]
    pub device_id: Option<u32>,
    pub location: String,
    pub class_code: String,
    pub driver_desc: String,
    pub link_speed: String,
    pub link_width: String,
    pub aspm_support: String,
    pub aspm_status: String,
}

fn parse_ven_dev(ven_dev: &str) -> Option<(u32, u32)> {
    let upper = ven_dev.to_uppercase();
    let vid_start = upper.find("VEN_")?;
    let vid_hex = &upper[vid_start + 4..vid_start + 8];
    let rest = &upper[vid_start + 8..];
    let pid_pos = rest.find("DEV_")?;
    let pid_hex = &rest[pid_pos + 4..pid_pos + 8];
    let vid = u32::from_str_radix(vid_hex, 16).ok()?;
    let pid = u32::from_str_radix(pid_hex, 16).ok()?;
    Some((vid, pid))
}

fn pci_class_name(class_code: u32) -> String {
    match (class_code >> 16) & 0xFF {
        0x00 => "Unclassified".to_string(),
        0x01 => "Mass Storage Controller".to_string(),
        0x02 => "Network Controller".to_string(),
        0x03 => "Display Controller".to_string(),
        0x04 => "Multimedia Controller".to_string(),
        0x05 => "Memory Controller".to_string(),
        0x06 => "Bridge Device".to_string(),
        0x07 => "Communication Controller".to_string(),
        0x08 => "System Peripheral".to_string(),
        0x09 => "Input Device Controller".to_string(),
        0x0A => "Docking Station".to_string(),
        0x0B => "Processor".to_string(),
        0x0C => "Serial Bus Controller".to_string(),
        0x0D => "Wireless Controller".to_string(),
        0x0E => "Intelligent Controller".to_string(),
        0x0F => "Satellite Controller".to_string(),
        0x10 => "Encryption Controller".to_string(),
        0x11 => "Signal Processing Controller".to_string(),
        0x12 => "Processing Accelerator".to_string(),
        0x13 => "Non-Essential Instrumentation".to_string(),
        0x40 => "Co-Processor".to_string(),
        0xFF => "Unassigned".to_string(),
        _ => format!("Class 0x{:02X}", (class_code >> 16) & 0xFF),
    }
}

fn parse_pcie_link_info(device_h: isize) -> (String, String, String, String) {
    let mut link_speed = String::new();
    let mut link_width = String::new();
    let mut aspm_support = String::new();
    let mut aspm_status = String::new();

    if let Some(v) = reg_query_u32(device_h, "LinkSpeed") {
        link_speed = format!("{} GT/s", v);
    }
    if let Some(v) = reg_query_u32(device_h, "LinkWidth") {
        link_width = format!("x{}", v);
    }
    if let Some(v) = reg_query_u32(device_h, "ASPM") {
        aspm_support = match v {
            0 => "Disabled".to_string(),
            1 => "L0s".to_string(),
            2 => "L1".to_string(),
            3 => "L0s and L1".to_string(),
            _ => format!("0x{:X}", v),
        };
    }

    let bridge_path = format!(
        "{}\\Device Parameters\\PciBridge",
        {
            let mut p = vec![0u16; 512];
            let mut sz = 512u32;
            unsafe {
                RegQueryValueExW(
                    device_h,
                    to_wide("DriverKeyName").as_ptr(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    p.as_mut_ptr() as *mut u8,
                    &mut sz,
                );
            }
            ""
        }
    );

    if let Some(v) = reg_query_u32(device_h, "CurrentLinkSpeed") {
        link_speed = format!("{} GT/s (current)", v);
    }
    if let Some(v) = reg_query_u32(device_h, "CurrentLinkWidth") {
        link_width = format!("x{} (current)", v);
    }
    if let Some(v) = reg_query_u32(device_h, "AspmSupport") {
        aspm_support = format!("0x{:X}", v);
    }
    if let Some(v) = reg_query_u32(device_h, "AspmStatus") {
        aspm_status = match v {
            0 => "Disabled".to_string(),
            1 => "L0s Entry".to_string(),
            2 => "L1 Entry".to_string(),
            3 => "L0s and L1".to_string(),
            _ => format!("0x{:X}", v),
        };
    }

    _ = bridge_path;

    (link_speed, link_width, aspm_support, aspm_status)
}

fn enumerate_pci_devices(parent_path: &str, parent_h: isize) -> Vec<PciDeviceInfo> {
    let mut devices = Vec::new();
    let ven_devs = reg_enum_subkeys(parent_h);

    for ven_dev in &ven_devs {
        let (vid, pid) = match parse_ven_dev(ven_dev) {
            Some(v) => v,
            None => continue,
        };

        let vd_path = format!("{parent_path}\\{ven_dev}");
        let vd_h = match reg_open_key(HKEY_LOCAL_MACHINE, &vd_path) {
            Some(h) => h,
            None => continue,
        };

        let instances = reg_enum_subkeys(vd_h);
        unsafe { RegCloseKey(vd_h); }

        for instance in &instances {
            let inst_path = format!("{vd_path}\\{instance}");
            let inst_h = match reg_open_key(HKEY_LOCAL_MACHINE, &inst_path) {
                Some(h) => h,
                None => continue,
            };

            let driver_path = format!("{inst_path}\\Driver");
            let driver_desc = if let Some(dh) = reg_open_key(HKEY_LOCAL_MACHINE, &driver_path) {
                let d = reg_query_string(dh, "InfPath").unwrap_or_default();
                unsafe { RegCloseKey(dh); }
                d
            } else {
                String::new()
            };

            let class_code = reg_query_string(inst_h, "Class")
                .and_then(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok())
                .unwrap_or(0);

            let (link_speed, link_width, aspm_support, aspm_status) = parse_pcie_link_info(inst_h);

            let vendor_name = resolve_pci_vendor(vid).to_string();

            let location = instance.clone();

            let mut info = PciDeviceInfo {
                name: format!("{vendor_name} [{ven_dev}]"),
                vendor_id: Some(vid),
                device_id: Some(pid),
                location,
                class_code: pci_class_name(class_code),
                driver_desc,
                link_speed,
                link_width,
                aspm_support,
                aspm_status,
            };

            let friendly = reg_query_string(inst_h, "FriendlyName");
            if let Some(f) = friendly
                && !f.is_empty()
            {
                info.name = f;
            }

            unsafe { RegCloseKey(inst_h); }
            devices.push(info);
        }
    }

    devices
}

pub fn pci_device_sections() -> Vec<Section> {
    let mut sections = Vec::new();

    let pci_root = match reg_open_key(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Enum\PCI") {
        Some(h) => h,
        None => {
            crate::log_debug!("PCI registry key not found");
            return sections;
        }
    };

    let devices = enumerate_pci_devices(r"SYSTEM\CurrentControlSet\Enum\PCI", pci_root);
    unsafe { RegCloseKey(pci_root); }

    if devices.is_empty() {
        return sections;
    }

    let mut sec = Section::new(Category::Devices);
    let mut count = 0u32;

    for dev in &devices {
        count += 1;
        let mut detail = dev.class_code.clone();
        if !dev.location.is_empty() {
            detail.push_str(&format!(" @ {}", dev.location));
        }
        if !dev.link_speed.is_empty() {
            detail.push_str(&format!(" [{}]", dev.link_speed));
        }
        if !dev.link_width.is_empty() {
            detail.push_str(&format!(" {}", dev.link_width));
        }
        if !dev.aspm_status.is_empty() {
            detail.push_str(&format!(" (ASPM: {})", dev.aspm_status));
        } else if !dev.aspm_support.is_empty() {
            detail.push_str(&format!(" (ASPM: {})", dev.aspm_support));
        }
            sec.push(dev.name.clone(), detail);

            if !dev.driver_desc.is_empty() {
                sec.push(format!("{} Driver", dev.name), dev.driver_desc.clone());
            }
    }

    crate::log_info!("PCI: {} devices enumerated", count);
    if !sec.is_empty() {
        sections.push(sec);
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ven_dev_valid() {
        let result = parse_ven_dev("VEN_8086&DEV_4690&SUBSYS_0AC51028&REV_0C");
        assert!(result.is_some());
        let (vid, pid) = result.unwrap();
        assert_eq!(vid, 0x8086);
        assert_eq!(pid, 0x4690);
    }

    #[test]
    fn parse_ven_dev_no_match() {
        assert!(parse_ven_dev("RANDOM_STRING").is_none());
    }

    #[test]
    fn pci_class_name_known() {
        assert_eq!(pci_class_name(0x030000), "Display Controller");
        assert_eq!(pci_class_name(0x020000), "Network Controller");
        assert_eq!(pci_class_name(0x010802), "Mass Storage Controller");
    }
}
