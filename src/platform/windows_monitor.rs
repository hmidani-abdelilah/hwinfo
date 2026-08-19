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

    let input_type = edid[20];
    if input_type & 0x80 != 0 {
        let bits = (input_type >> 4) & 0x03;
        let depth = match bits {
            0 => "6 bits per primary color",
            1 => "8 bits per primary color",
            2 => "10 bits per primary color",
            3 => "12 bits per primary color",
            _ => "Unknown",
        };
        sec.push("Signal Type", "Digital".to_string());
        sec.push("Color Bit Depth", depth.to_string());

        let digital_config = input_type & 0x0F;
        let video_interface = match digital_config {
            0 => "Undefined",
            1 => "DVI",
            2 => "HDMI-a",
            3 => "HDMI-b",
            4 => "MDDI",
            5 => "DisplayPort",
            _ => "Other",
        };
        if digital_config != 0 {
            sec.push("Video Interface", video_interface.to_string());
        }
    } else {
        let video_std = input_type & 0x0F;
        let std_str = match video_std {
            0x00 => "Monochrome",
            0x01 => "RGB",
            0x02 => "Non-RGB",
            0x03 => "Undefined",
            _ => "Other",
        };
        sec.push("Signal Type", "Analog".to_string());
        sec.push("Video Standard", std_str.to_string());

        let level = (input_type >> 3) & 0x03;
        let level_str = match level {
            0 => "0.7/0.3 V",
            1 => "0.714/0.286 V",
            2 => "1.0/0.4 V",
            3 => "0.7/0.0 V",
            _ => "Unknown",
        };
        sec.push("Signal Level", level_str.to_string());
    }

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

    // EDID chromaticity: byte 25 = packed low 2 bits of Rx/Ry/Gx/Gy
    //                    byte 26 = packed low 2 bits of Bx/By/Wx/Wy
    //                    bytes 27-34 = 8 MSBs of Rx,Ry,Gx,Gy,Bx,By,Wx,Wy
    let rx_lo = (edid[25] >> 6) & 0x03;
    let ry_lo = (edid[25] >> 4) & 0x03;
    let gx_lo = (edid[25] >> 2) & 0x03;
    let gy_lo = edid[25] & 0x03;
    let bx_lo = (edid[26] >> 6) & 0x03;
    let by_lo = (edid[26] >> 4) & 0x03;
    let wx_lo = (edid[26] >> 2) & 0x03;
    let wy_lo = edid[26] & 0x03;

    let red_x = ((edid[27] as u32) << 2 | rx_lo as u32) as f64 / 1024.0;
    let red_y = ((edid[28] as u32) << 2 | ry_lo as u32) as f64 / 1024.0;
    let green_x = ((edid[29] as u32) << 2 | gx_lo as u32) as f64 / 1024.0;
    let green_y = ((edid[30] as u32) << 2 | gy_lo as u32) as f64 / 1024.0;
    let blue_x = ((edid[31] as u32) << 2 | bx_lo as u32) as f64 / 1024.0;
    let blue_y = ((edid[32] as u32) << 2 | by_lo as u32) as f64 / 1024.0;
    let white_x = ((edid[33] as u32) << 2 | wx_lo as u32) as f64 / 1024.0;
    let white_y = ((edid[34] as u32) << 2 | wy_lo as u32) as f64 / 1024.0;

    sec.push(
        "Chromaticity Coordinates",
        format!(
            "R({red_x:.4}, {red_y:.4}) G({green_x:.4}, {green_y:.4}) B({blue_x:.4}, {blue_y:.4}) W({white_x:.4}, {white_y:.4})"
        ),
    );

    // Color Gamut coverage from chromaticity coordinates
    fn triangle_area(x1: f64, y1: f64, x2: f64, y2: f64, x3: f64, y3: f64) -> f64 {
        ((x2 - x1) * (y3 - y1) - (x3 - x1) * (y2 - y1)).abs() * 0.5
    }

    // Standard gamut triangles in CIE xy chromaticity
    struct GamutRef {
        name: &'static str,
        rx: f64,
        ry: f64,
        gx: f64,
        gy: f64,
        bx: f64,
        by: f64,
    }
    let standards: &[GamutRef] = &[
        GamutRef { name: "sRGB", rx: 0.64, ry: 0.33, gx: 0.30, gy: 0.60, bx: 0.15, by: 0.06 },
        GamutRef { name: "AdobeRGB", rx: 0.7347, ry: 0.2653, gx: 0.1596, gy: 0.8404, bx: 0.0366, by: 0.0001 },
        GamutRef { name: "DCI-P3", rx: 0.7400, ry: 0.2700, gx: 0.2700, gy: 0.7100, bx: 0.1000, by: 0.0200 },
        GamutRef { name: "NTSC", rx: 0.6300, ry: 0.3400, gx: 0.3100, gy: 0.5950, bx: 0.1550, by: 0.0700 },
        GamutRef { name: "BT.2020", rx: 0.7080, ry: 0.2920, gx: 0.1700, gy: 0.7970, bx: 0.1310, by: 0.0460 },
    ];

    let monitor_area = triangle_area(red_x, red_y, green_x, green_y, blue_x, blue_y);
    if monitor_area > 0.001 {
        let mut gamut_parts = Vec::new();
        for std in standards {
            let std_area = triangle_area(std.rx, std.ry, std.gx, std.gy, std.bx, std.by);
            if std_area > 0.001 {
                let coverage = (monitor_area / std_area) * 100.0;
                gamut_parts.push(format!("{}: {:.1}%", std.name, coverage));
            }
        }
        if !gamut_parts.is_empty() {
            sec.push("Color Gamut Coverage", gamut_parts.join(", "));
        }
    }

    let mut resolutions: Vec<String> = Vec::new();

    let mut pixel_clock_max: u32 = 0;
    let mut h_active_max: u32 = 0;
    let mut v_active_max: u32 = 0;
    let mut refresh_min: f64 = f64::MAX;
    let mut refresh_max: f64 = 0.0;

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
                if refresh < refresh_min {
                    refresh_min = refresh;
                }
                if refresh > refresh_max {
                    refresh_max = refresh;
                }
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

    if refresh_min < f64::MAX && refresh_max > 0.0 && refresh_max > refresh_min {
        sec.push(
            "Refresh Rate Range",
            format!("{:.0} - {:.0} Hz", refresh_min, refresh_max),
        );
    } else if refresh_max > 0.0 {
        sec.push(
            "Max Refresh Rate",
            format!("{:.0} Hz", refresh_max),
        );
    }

    let features = edid[24];
    let mut dpms = Vec::new();
    if features & 0x80 != 0 {
        dpms.push("Standby");
    }
    if features & 0x40 != 0 {
        dpms.push("Suspend");
    }
    if features & 0x20 != 0 {
        dpms.push("Active-Off");
    }
    if !dpms.is_empty() {
        sec.push("DPMS Support", dpms.join(", "));
    }
    let dim_type = (features >> 3) & 0x03;
    let display_type_str = match dim_type {
        0x01 => "RGB/Color",
        0x02 => "Grayscale",
        0x03 => "Multicolor",
        _ => "Undefined",
    };
    sec.push("Display Type", display_type_str.to_string());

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
