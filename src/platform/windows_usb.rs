use crate::core::model::{Category, Section};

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

#[derive(Debug, Clone)]
pub struct UsbDeviceInfo {
    pub name: String,
    pub vid: String,
    pub pid: String,
    pub manufacturer: String,
    pub product: String,
    pub serial: String,
    pub usb_version: String,
    #[allow(dead_code)]
    pub max_speed: String,
    #[allow(dead_code)]
    pub current_speed: String,
    pub max_power_ma: Option<u32>,
    pub driver_desc: String,
}

fn parse_vid_pid(device_key: &str) -> Option<(String, String)> {
    let upper = device_key.to_uppercase();
    let vid_start = upper.find("VID_")?;
    let vid_hex = &upper[vid_start + 4..vid_start + 8];
    let rest = &upper[vid_start + 8..];
    let pid_pos = rest.find("PID_")?;
    let pid_hex = &rest[pid_pos + 4..pid_pos + 8];
    Some((
        format!("0x{}", vid_hex.to_lowercase()),
        format!("0x{}", pid_hex.to_lowercase()),
    ))
}

fn enumerate_usb_hubs(parent_path: &str, device_h: isize) -> Vec<UsbDeviceInfo> {
    let mut devices = Vec::new();
    let instances = reg_enum_subkeys(device_h);

    for instance in &instances {
        let vid_pid = match parse_vid_pid(instance) {
            Some((v, p)) => (v, p),
            None => continue,
        };

        let dev_path = format!("{parent_path}\\{instance}");
        let dev_h = match reg_open_key(HKEY_LOCAL_MACHINE, &dev_path) {
            Some(h) => h,
            None => continue,
        };

        let instance_subkeys = reg_enum_subkeys(dev_h);

        for sub in &instance_subkeys {
            let sub_path = format!("{dev_path}\\{sub}");
            let sub_h = match reg_open_key(HKEY_LOCAL_MACHINE, &sub_path) {
                Some(h) => h,
                None => continue,
            };

            let device_desc = reg_query_string(sub_h, "DeviceDesc").unwrap_or_default();
            let mfg = reg_query_string(sub_h, "Mfg").unwrap_or_default();
            let service = reg_query_string(sub_h, "Service").unwrap_or_default();

            let driver_path = format!("{sub_path}\\Driver");
            let driver_h = reg_open_key(HKEY_LOCAL_MACHINE, &driver_path);
            let driver_desc = if let Some(dh) = driver_h {
                let d = reg_query_string(dh, "InfPath").unwrap_or_default();
                unsafe { RegCloseKey(dh); }
                d
            } else {
                service.clone()
            };

            let dev_params_path = format!("{sub_path}\\Device Parameters");
            let dp_h = reg_open_key(HKEY_LOCAL_MACHINE, &dev_params_path);

            let usb_version = if let Some(dph) = dp_h {
                // bcdUSB may be REG_BINARY (2 bytes) or REG_DWORD
                let v = match reg_query_u32(dph, "bcdUSB") {
                    Some(val) => val,
                    None => {
                        // Try reading as REG_BINARY
                        let wide_name = to_wide("bcdUSB");
                        let mut type_ = 0u32;
                        let mut size = 0u32;
                        let rc = unsafe {
                            RegQueryValueExW(
                                dph,
                                wide_name.as_ptr(),
                                std::ptr::null_mut(),
                                &mut type_,
                                std::ptr::null_mut(),
                                &mut size,
                            )
                        };
                        if rc == 0 && size >= 2 {
                            let mut buf = vec![0u8; size as usize];
                            let rc = unsafe {
                                RegQueryValueExW(
                                    dph,
                                    wide_name.as_ptr(),
                                    std::ptr::null_mut(),
                                    &mut type_,
                                    buf.as_mut_ptr(),
                                    &mut size,
                                )
                            };
                            if rc == 0 && buf.len() >= 2 {
                                u16::from_le_bytes([buf[0], buf[1]]) as u32
                            } else {
                                0
                            }
                        } else {
                            0
                        }
                    }
                };
                unsafe { RegCloseKey(dph); }
                match v {
                    0x0100 => "1.0".to_string(),
                    0x0110 => "1.1".to_string(),
                    0x0200 => "2.0".to_string(),
                    0x0201 => "2.01".to_string(),
                    0x0300 => "3.0".to_string(),
                    0x0310 => "3.1".to_string(),
                    0x0320 => "3.2".to_string(),
                    0x0330 => "3.3".to_string(),
                    _ if v > 0 => format!("{}.{}", (v >> 8) & 0xFF, v & 0xFF),
                    _ => String::new(),
                }
            } else {
                String::new()
            };

            let mut info = UsbDeviceInfo {
                name: if !device_desc.is_empty() {
                    device_desc
                } else {
                    format!("{} {}", instance, sub)
                },
                vid: vid_pid.0.clone(),
                pid: vid_pid.1.clone(),
                manufacturer: mfg,
                product: String::new(),
                serial: String::new(),
                usb_version,
                max_speed: String::new(),
                current_speed: String::new(),
                max_power_ma: None,
                driver_desc: driver_desc.clone(),
            };

            info.product = reg_query_string(sub_h, "FriendlyName")
                .or_else(|| reg_query_string(sub_h, "DeviceDesc"))
                .unwrap_or_default();

            // Read max power from Device Parameters (bcdDevice = power in 2mA units)
            if let Some(dph) = reg_open_key(HKEY_LOCAL_MACHINE, &dev_params_path) {
                if let Some(dev_id) = reg_query_string(dph, "DeviceID") {
                    let _ = dev_id;
                }
                unsafe { RegCloseKey(dph); }
            }

            // Max power from Device Parameters\WDF subkeys or from Descriptors
            info.max_power_ma = reg_open_key(HKEY_LOCAL_MACHINE, &dev_params_path)
                .and_then(|dph| {
                    let power = reg_query_u32(dph, "MaxPower");
                    unsafe { RegCloseKey(dph); }
                    power
                });

            // Read speed capabilities from Device Parameters
            info.max_speed = reg_open_key(HKEY_LOCAL_MACHINE, &dev_params_path)
                .and_then(|dph| {
                    let speed = reg_query_u32(dph, "SupportedUSBSpeeds");
                    unsafe { RegCloseKey(dph); }
                    speed
                })
                .map(|v| match v {
                    0x01 => "Low-speed (1.5 Mbps)".to_string(),
                    0x02 => "Full-speed (12 Mbps)".to_string(),
                    0x04 => "High-speed (480 Mbps)".to_string(),
                    0x08 => "Super-speed (5 Gbps)".to_string(),
                    0x10 => "Super-speed+ (10 Gbps)".to_string(),
                    _ => format!("0x{v:02X}"),
                })
                .unwrap_or_default();

            // Location info from LocationInformation
            let location = reg_query_string(sub_h, "LocationInformation").unwrap_or_default();

            info.serial = reg_query_string(sub_h, "SerialNumber").unwrap_or_default();

            unsafe { RegCloseKey(sub_h); }

            if !location.is_empty() {
                info.name.push_str(&format!(" [{location}]"));
            }

            devices.push(info);
        }

        unsafe { RegCloseKey(dev_h); }
    }

    devices
}

pub fn usb_device_sections() -> Vec<Section> {
    let mut sections = Vec::new();

    let usb_root = match reg_open_key(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Enum\USB") {
        Some(h) => h,
        None => {
            crate::log_debug!("USB registry key not found");
            return sections;
        }
    };

    let devices = enumerate_usb_hubs(r"SYSTEM\CurrentControlSet\Enum\USB", usb_root);
    unsafe { RegCloseKey(usb_root); }

    if devices.is_empty() {
        return sections;
    }

    let mut sec = Section::new(Category::Devices);
    let mut count = 0u32;

    for dev in &devices {
        count += 1;
        let label = if !dev.product.is_empty() {
            dev.product.clone()
        } else {
            format!("{} [{}]", dev.name, dev.vid)
        };

        let mut detail = format!("VID {} PID {}", dev.vid, dev.pid);
        if !dev.usb_version.is_empty() {
            detail.push_str(&format!(" (USB {})", dev.usb_version));
        }
        if !dev.manufacturer.is_empty() {
            detail.push_str(&format!(" by {}", dev.manufacturer));
        }
        sec.push(label.clone(), detail);

        if !dev.max_speed.is_empty() {
            sec.push(format!("{label} Speed"), dev.max_speed.clone());
        }
        if !dev.driver_desc.is_empty() {
            sec.push(format!("{label} Driver"), dev.driver_desc.clone());
        }
        if !dev.serial.is_empty() {
            sec.push(format!("{label} Serial"), dev.serial.clone());
        }
        if let Some(ma) = dev.max_power_ma {
            sec.push(format!("{label} Max Power"), format!("{ma} mA"));
        }
    }

    crate::log_info!("USB: {} devices enumerated", count);
    if !sec.is_empty() {
        sections.push(sec);
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_vid_pid_valid() {
        let result = parse_vid_pid("VID_03F0&PID_094A&REV_0100");
        assert!(result.is_some());
        let (vid, pid) = result.unwrap();
        assert_eq!(vid, "0x03f0");
        assert_eq!(pid, "0x094a");
    }

    #[test]
    fn parse_vid_pid_case_insensitive() {
        let result = parse_vid_pid("vid_8087&pid_0aaa");
        assert!(result.is_some());
        let (vid, pid) = result.unwrap();
        assert_eq!(vid, "0x8087");
        assert_eq!(pid, "0x0aaa");
    }

    #[test]
    fn parse_vid_pid_invalid() {
        assert!(parse_vid_pid("RANDOM_STRING").is_none());
    }
}
