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

fn reg_query_value(h: isize, name: &str) -> Option<Vec<u8>> {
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
    if rc == 0 { Some(buf) } else { None }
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

fn manufacturer_id_from_bytes(id: u16) -> String {
    let c1 = (((id >> 10) & 0x1F).max(1) - 1) as u8 + b'A';
    let c2 = (((id >> 5) & 0x1F).max(1) - 1) as u8 + b'A';
    let c3 = ((id & 0x1F).max(1) - 1) as u8 + b'A';
    format!("{}{}{}", c1 as char, c2 as char, c3 as char)
}

fn parse_edid(edid: &[u8]) -> Option<Section> {
    if edid.len() < 128 {
        return None;
    }
    if edid[0..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return None;
    }

    let mut sec = Section::new(Category::Devices);

    let manufacturer = u16::from_le_bytes([edid[8], edid[9]]);
    let mfr_str = manufacturer_id_from_bytes(manufacturer);
    sec.push("EDID Manufacturer ID", mfr_str);

    let product_code = u16::from_le_bytes([edid[10], edid[11]]);
    sec.push("EDID Product Code", format!("0x{product_code:04X}"));

    let serial32 = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
    if serial32 != 0 {
        sec.push("EDID Serial Number", format!("{serial32}"));
    }

    let week = edid[16];
    let year = 1990 + edid[17] as u32;
    if week > 0 {
        sec.push("Manufactured", format!("Week {week}, {year}"));
    }

    let version = edid[18];
    let revision = edid[19];
    sec.push("EDID Version", format!("{version}.{revision}"));

    let h_size = edid[21];
    let v_size = edid[22];
    if h_size > 0 && v_size > 0 {
        sec.push("Max Screen Size", format!("{h_size} cm x {v_size} cm"));
    }

    let gamma_raw = edid[23];
    if gamma_raw > 0 {
        let gamma = (gamma_raw as f64 / 100.0) + 1.0;
        sec.push("Gamma", format!("{gamma:.2}"));
    }

    let chroma_rgb =
        (edid[25] as u32) | ((edid[26] as u32) << 8) | ((edid[27] as u32) << 16);
    let chroma_white = (edid[28] as u16) | ((edid[29] as u16) << 8);

    let red_x = (((chroma_rgb & 0x03) as f64) * 256.0 + (edid[25] as f64)) / 1024.0;
    let red_y =
        (((chroma_rgb >> 2) & 0x03) as f64 * 64.0 + ((edid[26] as f64) / 4.0)) / 1024.0;
    let green_x =
        (((chroma_rgb >> 4) & 0x03) as f64 * 256.0 + ((edid[25] as f64) / 16.0)) / 1024.0;
    let green_y =
        (((chroma_rgb >> 6) & 0x03) as f64 * 64.0 + ((edid[26] as f64) / 64.0)) / 1024.0;
    let blue_x =
        (((chroma_rgb >> 8) & 0x03) as f64 * 256.0 + ((edid[25] as f64) / 256.0)) / 1024.0;
    let blue_y = (((chroma_rgb >> 10) & 0x03) as f64 * 64.0
        + ((edid[26] as f64) / 4096.0))
        / 1024.0;
    let white_x = ((chroma_white & 0x03) as f64 * 256.0 + (edid[27] as f64)) / 1024.0;
    let white_y =
        (((chroma_white >> 2) & 0x03) as f64 * 64.0 + ((edid[28] as f64) / 4.0)) / 1024.0;

    sec.push(
        "Chromaticity Coordinates",
        format!(
            "R({red_x:.4}, {red_y:.4}) G({green_x:.4}, {green_y:.4}) B({blue_x:.4}, {blue_y:.4}) W({white_x:.4}, {white_y:.4})"
        ),
    );

    let mut resolutions: Vec<String> = Vec::new();

    let mut pixel_clock_max: u32 = 0;
    let mut h_active_max: u32 = 0;
    let mut v_active_max: u32 = 0;

    for d in 0..4u32 {
        let off = 54 + (d as usize) * 18;
        if off + 18 > edid.len() {
            break;
        }
        let block = &edid[off..off + 18];

        if block[0] == 0 && block[1] == 0 {
            let tag = block[3];
            match tag {
                0xFC => {
                    let name = String::from_utf8_lossy(&block[5..18])
                        .trim()
                        .replace('\0', "");
                    if !name.is_empty() {
                        sec.push("Monitor Name", name);
                    }
                }
                0xFF => {
                    let serial = String::from_utf8_lossy(&block[5..18])
                        .trim()
                        .replace('\0', "");
                    if !serial.is_empty() {
                        sec.push("Serial String", serial);
                    }
                }
                _ => {}
            }
            continue;
        }

        let pixel_clock = ((block[1] as u32) << 8 | block[0] as u32) * 10;
        let h_active = (((block[4] & 0xF0) as u32) << 4) | block[2] as u32;
        let v_active = (((block[7] & 0xF0) as u32) << 4) | block[5] as u32;
        let h_blanking = (((block[4] & 0x0F) as u32) << 8) | block[3] as u32;
        let v_blanking = (((block[7] & 0x0F) as u32) << 8) | block[6] as u32;

        let h_total = h_active + h_blanking;
        let v_total = v_active + v_blanking;

        let refresh = if h_total > 0 && v_total > 0 {
            pixel_clock as f64 / (h_total as f64 * v_total as f64)
        } else {
            0.0
        };

        if refresh > 1.0 && h_active > 640 && v_active > 480 {
                resolutions.push(format!(
                    "{}x{} @ {:.0} Hz",
                    h_active, v_active, refresh
                ));
        }

        if pixel_clock > pixel_clock_max {
            pixel_clock_max = pixel_clock;
            h_active_max = h_active;
            v_active_max = v_active;
        }
    }

    if !resolutions.is_empty() {
        resolutions.sort();
        resolutions.dedup();
        sec.push(
            "Supported Resolutions",
            resolutions.join(", "),
        );
    }

    if h_active_max > 0 && v_active_max > 0 {
        sec.push(
            "Native Resolution",
            format!("{h_active_max}x{v_active_max}"),
        );
    }
    if pixel_clock_max > 0 {
        sec.push(
            "Pixel Clock Max",
            format!("{} MHz", pixel_clock_max / 1000),
        );
    }

    let ext_count = if edid.len() > 126 { edid[126] } else { 0 };
    if ext_count > 0 {
        sec.push("Extension Blocks", ext_count.to_string());

        for e in 1..=ext_count {
            let ext_off = 128 + (e as usize) * 128;
            if ext_off + 128 > edid.len() {
                break;
            }
            let ext = &edid[ext_off..ext_off + 128];
            if ext[0] == 0x02 {
                let tag = ext[2];
                if tag == 0x06 {
                    sec.push("Color Space / sRGB", "Yes".to_string());
                }
                if tag == 0x07 {
                    sec.push("Wide Color Gamut", "Supported".to_string());
                }
                if tag == 0x10 {
                    sec.push("HDR Static Metadata", "Supported".to_string());
                }
            }
        }
    }

    Some(sec)
}

pub fn monitor_sections() -> Vec<Section> {
    let mut sections = Vec::new();

    let root = match reg_open_key(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Enum\DISPLAY") {
        Some(h) => h,
        None => return sections,
    };

    let monitors = reg_enum_subkeys(root);
    unsafe { RegCloseKey(root); }

    for monitor in &monitors {
        let monitor_path = format!(
            r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{monitor}"
        );
        let mon_h = match reg_open_key(HKEY_LOCAL_MACHINE, &monitor_path) {
            Some(h) => h,
            None => continue,
        };

        let instances = reg_enum_subkeys(mon_h);
        unsafe { RegCloseKey(mon_h); }

        for instance in &instances {
            let edid_path = format!(
                r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{monitor}\{instance}\Device Parameters"
            );
            let dp_h = match reg_open_key(HKEY_LOCAL_MACHINE, &edid_path) {
                Some(h) => h,
                None => continue,
            };

            let edid_data = reg_query_value(dp_h, "EDID");
            unsafe { RegCloseKey(dp_h); }

            if let Some(edid) = edid_data
                && let Some(sec) = parse_edid(&edid)
                && !sec.is_empty()
            {
                sections.push(sec);
            }
            break;
        }
    }

    crate::log_info!("monitors: {} EDID sections parsed", sections.len());
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manufacturer_id_decoding() {
        assert_eq!(manufacturer_id_from_bytes(0x10AC), "DEL");
    }

    #[test]
    fn parse_edid_rejects_short_buffer() {
        assert!(parse_edid(&[0u8; 64]).is_none());
    }

    #[test]
    fn parse_edid_rejects_bad_header() {
        let mut edid = [0u8; 128];
        edid[0] = 0x01;
        assert!(parse_edid(&edid).is_none());
    }

    #[test]
    fn parse_valid_edid_header() {
        let mut edid = [0u8; 128];
        edid[0..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
        edid[8] = 0x22;
        edid[9] = 0xF0;
        edid[18] = 1;
        edid[19] = 3;
        edid[21] = 53;
        edid[22] = 30;
        let sec = parse_edid(&edid);
        assert!(sec.is_some());
    }
}
