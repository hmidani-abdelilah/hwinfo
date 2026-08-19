use crate::core::model::{Category, Section};

const RSMB: u32 = 0x524D_4253;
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

    fn RegCloseKey(h_key: isize) -> i32;
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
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
        RegQueryValueExW(h, wide_name.as_ptr(), std::ptr::null_mut(), &mut type_, std::ptr::null_mut(), &mut size)
    };
    if rc != 0 || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let rc = unsafe {
        RegQueryValueExW(h, wide_name.as_ptr(), std::ptr::null_mut(), &mut type_, buf.as_mut_ptr(), &mut size)
    };
    if rc != 0 {
        return None;
    }
    if type_ == 1 || type_ == 2 {
        let s = String::from_utf8_lossy(&buf);
        Some(s.trim_end_matches('\0').to_string())
    } else if type_ == 4 {
        if buf.len() >= 4 {
            let val = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
            Some(format!("{val}"))
        } else {
            None
        }
    } else {
        None
    }
}

fn query_intel_me_info() -> Vec<(String, String)> {
    let mut entries = Vec::new();

    let me_paths = [
        r"SOFTWARE\Intel\ME",
        r"SOFTWARE\Intel\Intel(R) Management Engine Information",
    ];
    for path in &me_paths {
        if let Some(h) = reg_open_key(HKEY_LOCAL_MACHINE, path) {
            if let Some(ver) = reg_query_string(h, "Version")
                && !ver.is_empty() && ver != "0.0.0.0"
            {
                entries.push(("Intel ME Version".into(), ver));
            }
            if let Some(ver) = reg_query_string(h, "ProductVersion")
                && !ver.is_empty()
            {
                entries.push(("Intel ME Product Version".into(), ver));
            }
            if let Some(ver) = reg_query_string(h, "MEFWStatus")
                && !ver.is_empty()
            {
                entries.push(("Intel ME Firmware Status".into(), ver));
            }
            unsafe { RegCloseKey(h); }
            break;
        }
    }

    let pch_paths = [
        r"SOFTWARE\Intel\PCH",
        r"SOFTWARE\Intel\Intel(R) Chipset Device Information",
    ];
    for path in &pch_paths {
        if let Some(h) = reg_open_key(HKEY_LOCAL_MACHINE, path) {
            if let Some(name) = reg_query_string(h, "PCHDevice")
                && !name.is_empty()
            {
                entries.push(("Chipset".into(), name));
            }
            unsafe { RegCloseKey(h); }
            break;
        }
    }

    entries
}

#[repr(C, packed)]
#[allow(dead_code)]
struct RawSmbiosData {
    used_20_calling_method: u8,
    major_version: u8,
    minor_version: u8,
    dmi_revision: u8,
    total_length: u32,
}

#[derive(Debug, Default)]
pub struct MemoryModule {
    pub size: String,
    pub kind: String,
    pub speed: String,
    pub manufacturer: String,
    pub part_number: String,
    pub configured_speed: String,
    pub serial_number: String,
    pub voltage: String,
    pub ranks: String,
    pub bus_width: String,
    pub supported_cas_latencies: String,
    pub timing_profiles: Vec<(String, String)>,
}

unsafe extern "system" {
    fn GetSystemFirmwareTable(
        firmware_table_provider_signature: u32,
        firmware_table_id: u32,
        firmware_table_buffer: *mut u8,
        buffer_size: u32,
    ) -> u32;
}

pub fn get_raw_smbios() -> Option<Vec<u8>> {
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0) };
    if size == 0 {
        crate::log_warn!("GetSystemFirmwareTable returned 0 (no SMBIOS data)");
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr(), size) };
    if written == 0 || (written as usize) < size as usize {
        crate::log_warn!("GetSystemFirmwareTable partial read: {written}/{size}");
        return None;
    }
    Some(buf)
}

fn extract_string(table: &[u8], string_index: u8, data_offset: usize, struct_len: u8) -> String {
    if string_index == 0 || struct_len == 0 {
        return String::new();
    }
    let start = data_offset + struct_len as usize;
    if start >= table.len() {
        return String::new();
    }
    let mut current = 1u8;
    let mut pos = start;
    while pos < table.len() && current < string_index {
        if table[pos] == 0 {
            current += 1;
            if pos + 1 < table.len() && table[pos + 1] == 0 {
                return String::new();
            }
        }
        pos += 1;
    }
    if pos >= table.len() {
        return String::new();
    }
    let end = table[pos..]
        .iter()
        .position(|&b| b == 0)
        .map(|p| pos + p)
        .unwrap_or(table.len());
    String::from_utf8_lossy(&table[pos..end])
        .trim()
        .to_string()
}

fn parse_bios_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 18 {
        return entries;
    }
    let vendor = extract_string(table, table[offset + 4], offset, header_len);
    let version = extract_string(table, table[offset + 5], offset, header_len);
    let release_date = extract_string(table, table[offset + 8], offset, header_len);

    if !vendor.is_empty() {
        entries.push(("BIOS Vendor".into(), vendor));
    }
    if !version.is_empty() {
        entries.push(("BIOS Version".into(), version));
    }
    if !release_date.is_empty() {
        entries.push(("BIOS Date".into(), release_date));
    }
    let rom_size_raw = table[offset + 9] as u32;
    let rom_size_kb = (rom_size_raw + 1) * 64;
    if rom_size_kb > 64 {
        let rom_size_mb = rom_size_kb / 1024;
        entries.push(("BIOS ROM Size".into(), format!("{rom_size_mb} MB")));
    }
    if header_len >= 0x14 {
        let features = u64::from_le_bytes([
            table[offset + 0x0A],
            table[offset + 0x0B],
            table[offset + 0x0C],
            table[offset + 0x0D],
            table[offset + 0x0E],
            table[offset + 0x0F],
            table[offset + 0x10],
            table[offset + 0x11],
        ]);
        let mut caps = Vec::new();
        if features & 0x01 != 0 { caps.push("ISA"); }
        if features & 0x02 != 0 { caps.push("MCA"); }
        if features & 0x04 != 0 { caps.push("EISA"); }
        if features & 0x08 != 0 { caps.push("PCI"); }
        if features & 0x10 != 0 { caps.push("PCMCIA"); }
        if features & 0x20 != 0 { caps.push("PC Card"); }
        if features & 0x40 != 0 { caps.push("Plug and Play"); }
        if features & 0x80 != 0 { caps.push("APM"); }
        if features & 0x100 != 0 { caps.push("Flashable BIOS"); }
        if features & 0x200 != 0 { caps.push("BIOS Shadowing"); }
        if features & 0x400 != 0 { caps.push("VL-VESA"); }
        if features & 0x800 != 0 { caps.push("ESCD"); }
        if features & 0x1000 != 0 { caps.push("Boot from CD"); }
        if features & 0x2000 != 0 { caps.push("BIOS selectable"); }
        if features & 0x4000 != 0 { caps.push("ICM/DCM"); }
        if features & 0x8000 != 0 { caps.push("Boot from PCMCIA"); }
        if features & 0x10000 != 0 { caps.push("EDD"); }
        if features & 0x100000 != 0 { caps.push("Japanese floppy 1.2MB"); }
        if features & 0x200000 != 0 { caps.push("Japanese floppy 2.88MB"); }
        if features & 0x400000 != 0 { caps.push("Floppy 5.25/360KB"); }
        if features & 0x800000 != 0 { caps.push("Floppy 5.25/1.2MB"); }
        if features & 0x1000000 != 0 { caps.push("Floppy 3.5/720KB"); }
        if features & 0x2000000 != 0 { caps.push("Floppy 3.5/2.88MB"); }
        if features & 0x4000000 != 0 { caps.push("Print Screen"); }
        if features & 0x8000000 != 0 { caps.push("8042 Keyboard"); }
        if features & 0x10000000 != 0 { caps.push("CGA/Mono"); }
        if features & 0x20000000 != 0 { caps.push("NEC PC-98"); }
        if !caps.is_empty() {
            entries.push(("BIOS Features".into(), caps.join(", ")));
        }
    }
    entries
}

fn format_smbios_uuid(raw: &[u8; 16]) -> String {
    let b = raw;
    format!(
        "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        b[3], b[2], b[1], b[0],
        b[5], b[4],
        b[7], b[6],
        b[8], b[9],
        b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

fn parse_system_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 8 {
        return entries;
    }
    let manufacturer = extract_string(table, table[offset + 4], offset, header_len);
    let product = extract_string(table, table[offset + 5], offset, header_len);
    if !manufacturer.is_empty() {
        entries.push(("Manufacturer".into(), manufacturer));
    }
    if !product.is_empty() {
        entries.push(("Product".into(), product));
    }
    if header_len >= 0x08 {
        let serial = extract_string(table, table[offset + 7], offset, header_len);
        if !serial.is_empty() {
            entries.push(("Serial Number".into(), serial));
        }
    }
    if header_len >= 0x19 {
        let mut uuid_raw = [0u8; 16];
        let uuid_start = offset + 0x08;
        if uuid_start + 16 <= table.len() {
            uuid_raw.copy_from_slice(&table[uuid_start..uuid_start + 16]);
            let uuid_str = format_smbios_uuid(&uuid_raw);
            if !uuid_str.starts_with("00000000-0000-0000-0000-000000000000") {
                entries.push(("UUID".into(), uuid_str));
            }
        }
    }
    entries
}

fn parse_baseboard_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 8 {
        return entries;
    }
    let manufacturer = extract_string(table, table[offset + 4], offset, header_len);
    let product = extract_string(table, table[offset + 5], offset, header_len);
    let version = extract_string(table, table[offset + 6], offset, header_len);
    if !manufacturer.is_empty() {
        entries.push(("Manufacturer".into(), manufacturer));
    }
    if !product.is_empty() {
        entries.push(("Model".into(), product));
    }
    if !version.is_empty() {
        entries.push(("Version".into(), version));
    }
    if header_len >= 0x08 {
        let serial = extract_string(table, table[offset + 7], offset, header_len);
        if !serial.is_empty() {
            entries.push(("Serial Number".into(), serial));
        }
    }
    if header_len >= 0x0A {
        let asset = extract_string(table, table[offset + 0x08], offset, header_len);
        if !asset.is_empty() {
            entries.push(("Asset Tag".into(), asset));
        }
    }
    if header_len >= 0x0C {
        let loc = extract_string(table, table[offset + 0x0A], offset, header_len);
        if !loc.is_empty() {
            entries.push(("Location".into(), loc));
        }
    }
    entries
}

fn parse_chassis_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 9 {
        return entries;
    }
    let manufacturer = extract_string(table, table[offset + 4], offset, header_len);
    if !manufacturer.is_empty() {
        entries.push(("Chassis Manufacturer".into(), manufacturer));
    }
    let type_raw = table[offset + 5];
    let chassis_type = match type_raw & 0x7F {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "Desktop",
        0x04 => "Low Profile Desktop",
        0x05 => "Pizza Box",
        0x06 => "Mini Tower",
        0x07 => "Tower",
        0x08 => "Portable",
        0x09 => "Laptop",
        0x0A => "Notebook",
        0x0B => "Hand Held",
        0x0C => "Docking Station",
        0x0D => "All in One",
        0x0E => "Sub Notebook",
        0x0F => "Space-saving",
        0x10 => "Lunch Box",
        0x11 => "Main Server Chassis",
        0x12 => "Expansion Chassis",
        0x13 => "SubChassis",
        0x14 => "Bus Expansion Chassis",
        0x15 => "Peripheral Chassis",
        0x16 => "RAID Chassis",
        0x17 => "Rack Mount Chassis",
        0x18 => "Sealed-case PC",
        _ => "Other",
    };
    entries.push(("Chassis Type".into(), chassis_type.to_string()));
    if type_raw & 0x80 != 0 {
        entries.push(("Chassis Lock".into(), "Present".to_string()));
    }
    let version = extract_string(table, table[offset + 6], offset, header_len);
    if !version.is_empty() {
        entries.push(("Chassis Version".into(), version));
    }
    let serial = extract_string(table, table[offset + 7], offset, header_len);
    if !serial.is_empty() {
        entries.push(("Chassis Serial".into(), serial));
    }
    let asset = extract_string(table, table[offset + 8], offset, header_len);
    if !asset.is_empty() {
        entries.push(("Chassis Asset Tag".into(), asset));
    }
    entries
}

fn parse_processor_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 0x20 {
        return entries;
    }
    let socket = extract_string(table, table[offset + 4], offset, header_len);
    if !socket.is_empty() {
        entries.push(("CPU Socket".into(), socket));
    }
    let proc_type = table[offset + 5];
    let pt = match proc_type {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "CPU",
        0x04 => "Math Processor",
        0x05 => "DSP Processor",
        0x06 => "Video Processor",
        _ => "Other",
    };
    entries.push(("Processor Type".into(), pt.to_string()));

    let family_raw = table[offset + 6] as u16
        | ((table[offset + 20] as u16 & 0x0F) << 8);
    let family = match family_raw {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "8086",
        0x04 => "80286",
        0x05 => "Intel386",
        0x06 => "Intel486",
        0x07 => "8087",
        0x08 => "80287",
        0x09 => "80387",
        0x0A => "80487",
        0x0B => "Intel Pentium",
        0x0C => "Pentium Pro",
        0x0D => "Pentium II",
        0x0E => "Pentium with MMX",
        0x0F => "Intel Celeron",
        0x10 => "Pentium II Xeon",
        0x11 => "Pentium III",
        0x12 => "M1 Family",
        0x13 => "M2 Family",
        0x14 => "Intel Celeron M",
        0x15 => "Intel Pentium 4 HT",
        0x18 => "AMD Duron",
        0x19 => "K5 Family",
        0x1A => "K6 Family",
        0x1B => "K6-2",
        0x1C => "K6-3",
        0x1D => "AMD Athlon",
        0x1E => "AMD29000",
        0x1F => "K6-2+",
        0x20 => "Power PC",
        0x21 => "Power PC 601",
        0x22 => "Power PC 603",
        0x23 => "Power PC 603+",
        0x24 => "Power PC 604",
        0x25 => "Power PC 620",
        0x26 => "Power PC x704",
        0x27 => "Power PC 750",
        0x28 => "Intel Core Duo",
        0x29 => "Intel Core Duo Mobile",
        0x2A => "Intel Core Solo Mobile",
        0x2B => "Intel Atom",
        0x2C => "Intel Core M",
        0x2D => "Intel Core m3",
        0x2E => "Intel Core m5",
        0x2F => "Intel Core m7",
        0x30 => "Alpha",
        0x31 => "Alpha 21064",
        0x32 => "Alpha 21066",
        0x33 => "Alpha 21164",
        0x34 => "Alpha 21164PC",
        0x35 => "Alpha 21164a",
        0x36 => "Alpha 21264",
        0x37 => "Alpha 21364",
        0x38 => "AMD Turion II Ultra Dual-Core Mobile",
        0x39 => "AMD Turion II Dual-Core Mobile",
        0x3A => "AMD Athlon II Dual-Core",
        0x3B => "AMD Opteron 6100",
        0x3C => "AMD Opteron 4100",
        0x3D => "AMD Opteron 6200",
        0x3E => "AMD Opteron 4200",
        0x3F => "AMD FX",
        0x40 => "MIPS",
        0x41 => "MIPS R4000",
        0x42 => "MIPS R4200",
        0x43 => "MIPS R4400",
        0x44 => "MIPS R4600",
        0x45 => "MIPS R10000",
        0x46 => "AMD C-Series",
        0x47 => "AMD E-Series",
        0x48 => "AMD A-Series",
        0x49 => "AMD G-Series",
        0x4A => "AMD Z-Series",
        0x4B => "AMD R-Series",
        0x4C => "AMD Opteron 4300",
        0x4D => "AMD Opteron 6300",
        0x4E => "AMD Opteron 3300",
        0x4F => "AMD FirePro",
        0x50 => "SPARC",
        0x51 => "SuperSPARC",
        0x52 => "microSPARC II",
        0x53 => "microSPARC IIep",
        0x54 => "UltraSPARC",
        0x55 => "UltraSPARC II",
        0x56 => "UltraSPARC IIi",
        0x57 => "UltraSPARC III",
        0x58 => "UltraSPARC IIIi",
        0x60 => "68040",
        0x61 => "68xxx",
        0x62 => "68000",
        0x63 => "68010",
        0x64 => "68020",
        0x65 => "68030",
        0x66 => "AMD Athlon X4 Quad-Core",
        0x67 => "AMD Opteron X1000",
        0x68 => "AMD Opteron X2000 APU",
        0x69 => "AMD Opteron A-Series",
        0x6A => "AMD Opteron X3000 APU",
        0x70 => "Hobbit",
        0x78 => "Crusoe TM5000",
        0x79 => "Crusoe TM3000",
        0x7A => "Efficeon TM8000",
        0x80 => "Weitek",
        0x82 => "Itanium",
        0x83 => "AMD Athlon 64",
        0x84 => "AMD Opteron",
        0x85 => "AMD Sempron",
        0x86 => "AMD Turion 64 Mobile",
        0x87 => "AMD Opteron Dual-Core",
        0x88 => "AMD Athlon 64 X2 Dual-Core",
        0x89 => "AMD Turion 64 X2 Mobile",
        0x8A => "AMD Opteron Quad-Core",
        0x8B => "AMD Opteron Third Generation",
        0x8C => "AMD Phenom FX Quad-Core",
        0x8D => "AMD Phenom X4 Quad-Core",
        0x8E => "AMD Phenom X2 Dual-Core",
        0x8F => "AMD Athlon X2 Dual-Core",
        0x90 => "PA-RISC",
        0x91 => "PA-RISC 8500",
        0x92 => "PA-RISC 8000",
        0x93 => "PA-RISC 7300LC",
        0x94 => "PA-RISC 7200",
        0x95 => "PA-RISC 7100LC",
        0x96 => "PA-RISC 7100",
        0xA0 => "V30",
        0xA1 => "Intel Xeon Quad-Core 3200",
        0xA2 => "Intel Xeon Dual-Core 3000",
        0xA3 => "Intel Xeon Quad-Core 5300",
        0xA4 => "Intel Xeon Dual-Core 5100",
        0xA5 => "Intel Xeon Dual-Core 5000",
        0xA6 => "Intel Xeon Dual-Core LV",
        0xA7 => "Intel Xeon Dual-Core ULV",
        0xA8 => "Intel Xeon Dual-Core 7100",
        0xA9 => "Intel Xeon Quad-Core 5400",
        0xAA => "Intel Xeon Quad-Core",
        0xAB => "Intel Xeon Dual-Core 5200",
        0xAC => "Intel Xeon Dual-Core 7200",
        0xAD => "Intel Xeon Quad-Core 7300",
        0xAE => "Intel Xeon Quad-Core 7400",
        0xAF => "Intel Xeon Multi-Core 7400",
        0xB0 => "Intel Pentium III Xeon",
        0xB1 => "Intel Pentium III SpeedStep",
        0xB2 => "Intel Pentium 4",
        0xB3 => "Intel Xeon",
        0xB4 => "AS400",
        0xB5 => "Intel Xeon MP",
        0xB6 => "AMD Athlon XP",
        0xB7 => "AMD Athlon MP",
        0xB8 => "Intel Itanium 2",
        0xB9 => "Intel Pentium M",
        0xBA => "Intel Celeron D",
        0xBB => "Intel Pentium D",
        0xBC => "Intel Pentium Extreme Edition",
        0xBD => "Intel Core Solo",
        0xBF => "Intel Core 2 Duo",
        0xC0 => "Intel Core 2 Solo",
        0xC1 => "Intel Core 2 Extreme",
        0xC2 => "Intel Core 2 Quad",
        0xC3 => "Intel Core 2 Extreme Mobile",
        0xC4 => "Intel Core 2 Duo Mobile",
        0xC5 => "Intel Core 2 Solo Mobile",
        0xC6 => "Intel Core i7",
        0xC7 => "Intel Core i5",
        0xC8 => "Intel Core i3",
        0xC9 => "AMD Turion II Ultra Dual-Core Mobile M",
        0xCA => "AMD Turion II Dual-Core Mobile M",
        0xCB => "AMD Athlon II Dual-Core M",
        0xCC => "AMD Opteron 6100",
        0xCD => "AMD Opteron 4100",
        0xCE => "AMD Opteron 6200",
        0xCF => "AMD Opteron 4200",
        0xD0 => "AMD FX Quad-Core",
        0xD2 => "AMD Phenom Triple-Core",
        0xD3 => "AMD Turion Ultra Dual-Core Mobile",
        0xD4 => "AMD Turion Dual-Core Mobile",
        0xD5 => "AMD Athlon Dual-Core",
        0xD6 => "AMD Sempron SI",
        0xD7 => "AMD Phenom II",
        0xD8 => "AMD Athlon II",
        0xD9 => "AMD Opteron Six-Core",
        0xDA => "AMD Sempron II",
        0xDB => "AMD Phenom II X4",
        0xDC => "AMD Phenom II X3",
        0xDD => "AMD Phenom X4",
        0xDE => "AMD Phenom X2",
        0xDF => "AMD Athlon X4",
        0xE0 => "AMD Athlon II X2",
        0xE1 => "AMD Turlon II X3",
        0xE2 => "AMD Turlon II X2",
        0xE3 => "AMD Athlon II X3",
        0xE4 => "AMD Athlon II X1",
        0xE5 => "AMD Opteron Six-Core",
        0xE6 => "AMD Sempron X2",
        0xE8 => "AMD Phenom II X4",
        0xE9 => "AMD Phenom II X2",
        0xEA => "AMD Phenom II X6",
        0xEB => "AMD Phenom X3",
        0xEC => "AMD Phenom X4",
        0xED => "AMD Phenom X2",
        0xEE => "AMD Phenom FX",
        0xEF => "AMD Phenom FX Dual-Core",
        0xF0 => "AMD K6-2+",
        0xFA => "AMD Opteron 3000",
        0xFB => "AMD Sempron II",
        0xFC => "AMD Embedded Opteron Quad-Core",
        0xFD => "AMD Phenom Triple-Core",
        0xFE => "AMD Turion Ultra Dual-Core",
        0xFF => "AMD Turion Dual-Core",
        _ => "Other",
    };
    if family != "Other" {
        entries.push(("Processor Family".into(), family.to_string()));
    }

    let manufacturer = extract_string(table, table[offset + 7], offset, header_len);
    if !manufacturer.is_empty() {
        entries.push(("CPU Manufacturer".into(), manufacturer));
    }

    let version = extract_string(table, table[offset + 0x10], offset, header_len);
    if !version.is_empty() {
        entries.push(("CPU Version".into(), version));
    }

    let max_speed = u16::from_le_bytes([table[offset + 0x14], table[offset + 0x15]]);
    if max_speed > 0 {
        entries.push(("CPU Max Speed".into(), format!("{max_speed} MHz")));
    }
    let cur_speed = u16::from_le_bytes([table[offset + 0x16], table[offset + 0x17]]);
    if cur_speed > 0 {
        entries.push(("CPU Current Speed".into(), format!("{cur_speed} MHz")));
    }
    let ext_clock = u16::from_le_bytes([table[offset + 0x12], table[offset + 0x13]]);
    if ext_clock > 0 {
        entries.push(("External Clock".into(), format!("{ext_clock} MHz")));
    }

    let status = table[offset + 0x18];
    let populated = (status & 0x40) != 0;
    let cpu_status = match status & 0x07 {
        0x01 => "Unknown",
        0x02 => "CPU Enabled",
        0x03 => "CPU Disabled by User",
        0x04 => "CPU Disabled by BIOS",
        0x05 => "CPU Idle, waiting to be enabled",
        0x06 => "CPU Present",
        0x07 => "CPU Unpaired",
        _ => "Unknown",
    };
    if populated {
        entries.push(("CPU Socket Populated".into(), "Yes".to_string()));
    }
    entries.push(("CPU Status".into(), cpu_status.to_string()));

    let voltage = table[offset + 0x19];
    if voltage & 0x80 != 0 {
        let v = ((voltage & 0x7F) as f64) / 10.0;
        entries.push(("CPU Voltage".into(), format!("{v:.1} V")));
    }

    let core_count = table[offset + 0x23] as u32;
    let core_enabled = table[offset + 0x24] as u32;
    let thread_count = table[offset + 0x25] as u32;
    if core_count > 0 {
        entries.push(("CPU Cores".into(), core_count.to_string()));
    }
    if core_enabled > 0 && core_enabled != core_count {
        entries.push(("CPU Cores Enabled".into(), core_enabled.to_string()));
    }
    if thread_count > 0 {
        entries.push(("CPU Threads".into(), thread_count.to_string()));
    }

    let serial = extract_string(table, table[offset + 0x20], offset, header_len);
    if !serial.is_empty() {
        entries.push(("CPU Serial".into(), serial));
    }
    let asset = extract_string(table, table[offset + 0x21], offset, header_len);
    if !asset.is_empty() {
        entries.push(("CPU Asset Tag".into(), asset));
    }
    let part_num = extract_string(table, table[offset + 0x22], offset, header_len);
    if !part_num.is_empty() {
        entries.push(("CPU Part Number".into(), part_num));
    }

    // Microcode revision (u32 at byte 0x20 in SMBIOS Type 4)
    if header_len >= 0x28 {
        let ucode_rev = u32::from_le_bytes([
            table[offset + 0x24],
            table[offset + 0x25],
            table[offset + 0x26],
            table[offset + 0x27],
        ]);
        if ucode_rev > 0 {
            entries.push(("Microcode Revision".into(), format!("0x{ucode_rev:08X}")));
        }
    }

    entries
}

fn parse_memory_device(table: &[u8], offset: usize, header_len: u8) -> Option<MemoryModule> {
    if header_len < 21 {
        return None;
    }
    let size_raw = u16::from_le_bytes([table[offset + 8], table[offset + 9]]);
    let form_factor = table[offset + 13];
    let speed_raw = u16::from_le_bytes([table[offset + 16], table[offset + 17]]);

    let size = if size_raw == 0x7FFF {
        let ext = u32::from_le_bytes([
            table[offset + 0x1C],
            table[offset + 0x1D],
            table[offset + 0x1E],
            table[offset + 0x1F],
        ]);
        format!("{ext} MB")
    } else if size_raw == 0 {
        return None;
    } else if size_raw & 0x8000 != 0 {
        format!("{} KB", size_raw & 0x7FFF)
    } else {
        format!("{size_raw} MB")
    };

    let kind_raw = if header_len >= 0x14 {
        u16::from_le_bytes([table[offset + 0x12], table[offset + 0x13]])
    } else {
        table[offset + 0x12] as u16
    };
    let kind = match kind_raw {
        0x0F | 0x12 => "DDR",
        0x13 => "DDR2",
        0x14 => "DDR2 FB-DIMM",
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x20 => "HBM",
        0x21 => "HBM2",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        _ => "Unknown",
    };

    let ff = match form_factor {
        0x09 => "DIMM",
        0x0D => "SODIMM",
        0x0F => "FB-DIMM",
        _ => "",
    };

    let speed = if speed_raw > 0 {
        format!("{speed_raw} MT/s")
    } else {
        String::new()
    };

    let manufacturer = extract_string(table, table[offset + 0x17], offset, header_len);
    let part_number = extract_string(table, table[offset + 0x1A], offset, header_len);

    let manufacturer = if manufacturer == "Unknown" || manufacturer.is_empty() {
        String::new()
    } else {
        manufacturer
    };

    let kind_str = if ff.is_empty() {
        kind.to_string()
    } else {
        format!("{kind} ({ff})")
    };

    let mut module = MemoryModule {
        size,
        kind: kind_str,
        speed,
        manufacturer,
        part_number,
        configured_speed: String::new(),
        serial_number: String::new(),
        voltage: String::new(),
        ranks: String::new(),
        bus_width: String::new(),
        supported_cas_latencies: String::new(),
        timing_profiles: Vec::new(),
    };

    if header_len >= 0x22 {
        let conf_speed = u16::from_le_bytes([table[offset + 0x20], table[offset + 0x21]]);
        if conf_speed > 0 {
            module.configured_speed = format!("{conf_speed} MT/s");
        }
    }

    // Serial number (string index 0x18)
    if header_len >= 0x19 {
        let serial = extract_string(table, table[offset + 0x18], offset, header_len);
        if !serial.is_empty() && serial != "Not Specified" {
            module.serial_number = serial;
        }
    }

    // Voltage (byte 0x22): 0x01=1.5V, 0x02=1.35V, 0x03=1.2V, 0x04=1.25V, 0x05=1.3V
    if header_len >= 0x23 {
        module.voltage = match table[offset + 0x22] {
            0x01 => "1.5 V".to_string(),
            0x02 => "1.35 V".to_string(),
            0x03 => "1.2 V".to_string(),
            0x04 => "1.25 V".to_string(),
            0x05 => "1.3 V".to_string(),
            _ => "Unknown".to_string(),
        };
    }

    // Ranks (byte 0x12 low 5 bits in some implementations, or Type Detail bits 13-15)
    if header_len >= 0x15 {
        let ranks_byte = (table[offset + 0x12] >> 5) & 0x07;
        module.ranks = match ranks_byte {
            0 => "Unknown".to_string(),
            1 => "1".to_string(),
            2 => "2".to_string(),
            3 => "2 or 4".to_string(),
            _ => "Unknown".to_string(),
        };
    }

    // Bus width (byte 0x08 low 7 bits of some implementations)
    // Actually bus width is at byte 0x08 in the type detail, but that's size.
    // We'll compute it from the known module type:
    if header_len >= 0x22 {
        module.bus_width = match kind_raw {
            0x1A => "64-bit".to_string(),  // DDR4
            0x22 => "64-bit".to_string(),  // DDR5
            0x18 => "64-bit".to_string(),  // DDR3
            _ => "Unknown".to_string(),
        };
    }

    // Supported CAS latencies (byte 0x2F bitmap)
    if header_len >= 0x30 {
        let cas_bits = table[offset + 0x2F];
        let mut cas_list = Vec::new();
        for bit in 0..8 {
            if cas_bits & (1 << bit) != 0 {
                cas_list.push(format!("{}", bit + 10));
            }
        }
        if !cas_list.is_empty() {
            module.supported_cas_latencies = cas_list.join(", ");
        }
    }

    // Timing profiles from SPD data bytes at various offsets
    // These are available when header_len >= 0x50 (SPD data for DDR4)
    // Byte 0x30: tCKAVGmin (ns * 10) for minimum CAS latency
    // Byte 0x32: tRCDmin (ns * 10)
    // Byte 0x34: tRPmin (ns * 10)
    // Byte 0x36: tRASmin (upper 4 bits) + tRCmin
    // Bytes 0x38-0x3D: timing profiles at different CAS latencies
    // Each profile: 2 bytes: CAS latency (u16), 2 bytes: tCK (u16)
    if header_len >= 0x40 {
        // Minimum CAS latency time (tAAmin) in ns*10 at byte 0x30
        let taa_min_ns10 = u16::from_le_bytes([table[offset + 0x30], table[offset + 0x31]]);
        let taa_min_ns = taa_min_ns10 as f32 / 10.0;

        // Minimum tRCD in ns*10 at byte 0x32
        let trcd_min_ns10 = u16::from_le_bytes([table[offset + 0x32], table[offset + 0x33]]);
        let trcd_min_ns = trcd_min_ns10 as f32 / 10.0;

        // Minimum tRP in ns*10 at byte 0x34
        let trp_min_ns10 = u16::from_le_bytes([table[offset + 0x34], table[offset + 0x35]]);
        let trp_min_ns = trp_min_ns10 as f32 / 10.0;

        // Minimum tRAS in ns*10 at byte 0x36
        let tras_min_ns10 = u16::from_le_bytes([table[offset + 0x36], table[offset + 0x37]]);
        let tras_min_ns = tras_min_ns10 as f32 / 10.0;

        // Minimum tRC in ns*10 at byte 0x38
        let _trc_min_ns10 = u16::from_le_bytes([table[offset + 0x38], table[offset + 0x39]]);

        // Timing profiles at different CAS latencies (bytes 0x3A onwards)
        // Format: 4 bytes per profile: CAS (u16), tCK * 10 ps (u16)
        if header_len >= 0x40 {
            let mut profile_offset = 0x3A;
            while profile_offset + 4 <= header_len as usize {
                let cas_raw = u16::from_le_bytes([
                    table[offset + profile_offset],
                    table[offset + profile_offset + 1],
                ]);
                let tck_raw = u16::from_le_bytes([
                    table[offset + profile_offset + 2],
                    table[offset + profile_offset + 3],
                ]);

                if cas_raw == 0 || tck_raw == 0 {
                    break;
                }

                let cas_latency = cas_raw & 0x01FF;
                let tck_ps = (tck_raw & 0x0FFF) as f32; // in 1/10 ns (ps)
                let tck_ns = tck_ps / 100.0;
                let freq_mhz = if tck_ns > 0.0 { 1000.0 / tck_ns } else { 0.0 };

                // Convert nanoseconds to clock cycles: tAA / tCK
                let _taa_cycles = if tck_ns > 0.0 {
                    (taa_min_ns / tck_ns).ceil() as u16
                } else {
                    0
                };
                let trcd_cycles = if tck_ns > 0.0 {
                    (trcd_min_ns / tck_ns).ceil() as u16
                } else {
                    0
                };
                let trp_cycles = if tck_ns > 0.0 {
                    (trp_min_ns / tck_ns).ceil() as u16
                } else {
                    0
                };
                let tras_cycles = if tck_ns > 0.0 {
                    (tras_min_ns / tck_ns).ceil() as u16
                } else {
                    0
                };

                if cas_latency > 0 && freq_mhz > 0.0 {
                    let freq_str = format!("{:.1} MHz", freq_mhz);
                    let timing_str = format!(
                        "CL{}-tRCD{}-tRP{}-tRAS{}",
                        cas_latency, trcd_cycles, trp_cycles, tras_cycles
                    );
                    module.timing_profiles.push((freq_str, timing_str));
                }

                profile_offset += 4;
            }
        }
    }

    Some(module)
}

fn advance_past_strings(table: &[u8], pos: usize, struct_len: u8) -> usize {
    let mut end = pos + struct_len as usize;
    while end < table.len() {
        if table[end] == 0 && end + 1 < table.len() && table[end + 1] == 0 {
            return end + 2;
        }
        end += 1;
    }
    end
}

fn parse_cache_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 0x13 {
        return entries;
    }
    let level = table[offset + 2] & 0x07;
    let cache_type = table[offset + 2] & 0x07;
    let mode = (table[offset + 2] >> 5) & 0x03;
    let mode_str = match mode {
        0 => "Write Through",
        1 => "Write Back",
        2 => "Varies with Memory Address",
        3 => "Write Back",
        _ => "Unknown",
    };
    let type_str = match cache_type {
        1 => "Data",
        2 => "Instruction",
        3 => "Unified",
        _ => "Unknown",
    };
    let level_str = match level {
        1 => "L1",
        2 => "L2",
        3 => "L3",
        4 => "L4",
        _ => "Other",
    };

    let line_size = u16::from_le_bytes([table[offset + 0x10], table[offset + 0x11]]);
    let associativity = table[offset + 0x12];
    let assoc_str = match associativity {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "Direct Mapped",
        0x04 => "2-way Set-Associative",
        0x05 => "4-way Set-Associative",
        0x06 => "Fully Associative",
        0x07 => "8-way Set-Associative",
        0x08 => "16-way Set-Associative",
        0x09 => "12-way Set-Associative",
        0x0A => "24-way Set-Associative",
        0x0B => "32-way Set-Associative",
        0x0C => "48-way Set-Associative",
        0x0D => "64-way Set-Associative",
        0x0E => "20-way Set-Associative",
        _ => "Other",
    };

    let max_size_raw = u16::from_le_bytes([table[offset + 8], table[offset + 9]]);
    let max_size_unit = (max_size_raw >> 15) & 1;
    let max_size_val = (max_size_raw & 0x7FFF) as u32;
    let max_size = if max_size_unit == 1 {
        format!("{} KB", max_size_val * 64)
    } else {
        format!("{} KB", max_size_val)
    };

    let installed_raw = u16::from_le_bytes([table[offset + 0x18], table[offset + 0x19]]);
    let installed_unit = (installed_raw >> 15) & 1;
    let installed_val = (installed_raw & 0x7FFF) as u32;
    let installed = if installed_unit == 1 {
        format!("{} KB", installed_val * 64)
    } else {
        format!("{} KB", installed_val)
    };

    entries.push(("Cache Level".into(), level_str.to_string()));
    entries.push(("Cache Type".into(), type_str.to_string()));
    entries.push(("Write Mode".into(), mode_str.to_string()));
    entries.push(("Line Size".into(), format!("{} B", line_size)));
    entries.push(("Associativity".into(), assoc_str.to_string()));
    if installed != "0 KB" {
        entries.push(("Installed Size".into(), installed));
    }
    if max_size != "0 KB" {
        entries.push(("Max Size".into(), max_size));
    }
    entries
}

fn parse_tpm_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 0x1F {
        return entries;
    }
    let vendor = extract_string(table, table[offset + 4], offset, header_len);
    if !vendor.is_empty() {
        entries.push(("TPM Vendor".into(), vendor));
    }
    let major = table[offset + 0x14];
    let minor = table[offset + 0x15];
    let version_str = format!("{}.{}", major, minor);
    if major > 0 || minor > 0 {
        entries.push(("TPM Version".into(), format!("v{}", version_str)));
    }
    let firmware_major = u16::from_le_bytes([table[offset + 0x18], table[offset + 0x19]]);
    let firmware_minor = u16::from_le_bytes([table[offset + 0x1A], table[offset + 0x1B]]);
    if firmware_major > 0 || firmware_minor > 0 {
        entries.push(
            ("TPM Firmware Version".into(), format!("{:#06X}.{:#06X}", firmware_major, firmware_minor)),
        );
    }
    let family = u16::from_le_bytes([table[offset + 0x1E], table[offset + 0x1F]]);
    if family > 0 {
        let family_str = match family {
            0x0001 => "1.2",
            0x0002 => "2.0",
            _ => "Unknown",
        };
        entries.push(("TPM Family".into(), family_str.to_string()));
    }
    entries
}

fn parse_boot_info(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 0x03 {
        return entries;
    }
    let status = table[offset + 4];
    let status_str = match status {
        0x00 => "No errors",
        0x01 => "No bootable media",
        0x02 => "Normal boot failed",
        0x03 => "Image execution failed",
        0x04 => "No bootable PnP devices available",
        0x05 => "No bootable option in PNP dev list",
        0x06 => "Incorrect diskette",
        0x7F => "Bootable diskette not present",
        _ => "Other",
    };
    entries.push(("Boot Status".into(), status_str.to_string()));
    let reserved = table[offset + 5];
    if reserved & 0x01 == 0 {
        entries.push(("CD/DVD Boot".into(), "Not supported".to_string()));
    }
    entries
}

fn smb_connector_type_name(connector: u8) -> &'static str {
    match connector {
        0x00 => "None",
        0x01 => "Centronics",
        0x02 => "Mini Centronics",
        0x03 => "Proprietary",
        0x04 => "DB-25 pin male",
        0x05 => "DB-25 pin female",
        0x06 => "DB-15 pin male",
        0x07 => "DB-15 pin female",
        0x08 => "DB-9 pin male",
        0x09 => "DB-9 pin female",
        0x0A => "RJ-45",
        0x0B => "RJ-11",
        0x0C => "50-pin Dual Row",
        0x0D => "34-pin Dual Row",
        0x0E => "40-pin Dual Row",
        0x0F => "50-pin Centronics",
        0x10 => "36-pin Centronics",
        0x11 => "25-pin D-shell",
        0x12 => "15-pin D-shell",
        0x13 => "9-pin D-shell",
        0x14 => "25-pin D-shell female",
        0x15 => "15-pin D-shell female",
        0x16 => "50-pin SC",
        0x17 => "68-pin SC",
        0x18 => "9-pin Target",
        0x19 => "8-pin SCSI II differential",
        0x1A => "40-pin Single Ended SCSI",
        0x1B => "50-pin Single Ended SCSI",
        0x1C => "68-pin Wide SCSI",
        0x1D => "40-pin Wide SCSI",
        0x1E => "Mini SCSI",
        0x1F => "50-pin Diff SCSI",
        0x20 => "34-pin Diff SCSI",
        0x21 => "80-pin SCC",
        0x22 => "SAS (Serial Attached SCSI)",
        0x23 => "Micro DB-60",
        0x24 => "Micro DB-68",
        0x25 => "PS/2",
        0x26 => "Interlock",
        0x27 => "N/A",
        0x28 => "3.5\" Floppy",
        0x29 => "3.5\" Mini",
        0x2A => "5.25\" Full Height",
        0x2B => "3.5\" Full Height",
        0x2C => "5.25\" Mini",
        0x2D => "8\" Single",
        0x2E => "8\" Dual",
        0xA0 => "34-pin Male",
        0xA1 => "34-pin Female",
        0xA2 => "50-pin Male",
        0xA3 => "50-pin Female",
        0xA4 => "68-pin Male",
        0xA5 => "68-pin Female",
        0xA6 => "On Board IDE",
        0xA7 => "On Board Floppy",
        0xC1 => "9-pin Serial Header 1",
        0xC2 => "9-pin Serial Header 2",
        0xC3 => "25-pin Parallel Header",
        0xC4 => "Game Port Header",
        0xC5 => "Mouse Header",
        0xC6 => "Keyboard Header",
        0xC7 => "USB Header",
        0xC8 => "Audio Header",
        0xC9 => "Front Panel Header",
        0xCA => "External Ingress",
        0xCB => "Internal Ingress",
        0xFF => "Other",
        _ => "Other",
    }
}

fn smb_slot_type_name(slot: u8) -> &'static str {
    match slot {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "ISA",
        0x04 => "MCA",
        0x05 => "EISA",
        0x06 => "PCI",
        0x07 => "PC Card (PCMCIA)",
        0x08 => "VL-VESA",
        0x09 => "Proprietary",
        0x0A => "Processor Card Slot",
        0x0B => "Proprietary Memory",
        0x0C => "I/O Card Riser",
        0x0D => "NuBus",
        0x0E => "PCI-66",
        0x0F => "AGP",
        0x10 => "PCI-X",
        0x11 => "AGP 2x",
        0x12 => "AGP 4x",
        0x13 => "AGP 8x",
        0x14 => "PCI Express",
        0x15 => "PCI Express x1",
        0x16 => "PCI Express x2",
        0x17 => "PCI Express x4",
        0x18 => "PCI Express x8",
        0x19 => "PCI Express x16",
        0x1A => "PCI Express Gen 2",
        0x1B => "PCI Express Gen 2 x1",
        0x1C => "PCI Express Gen 2 x2",
        0x1D => "PCI Express Gen 2 x4",
        0x1E => "PCI Express Gen 2 x8",
        0x1F => "PCI Express Gen 2 x16",
        0x20 => "PCI Express Gen 3",
        0x21 => "PCI Express Gen 3 x1",
        0x22 => "PCI Express Gen 3 x2",
        0x23 => "PCI Express Gen 3 x4",
        0x24 => "PCI Express Gen 3 x8",
        0x25 => "PCI Express Gen 3 x16",
        0x26 => "PCI Express Gen 4",
        0x27 => "PCI Express Gen 4 x1",
        0x28 => "PCI Express Gen 4 x2",
        0x29 => "PCI Express Gen 4 x4",
        0x2A => "PCI Express Gen 4 x8",
        0x2B => "PCI Express Gen 4 x16",
        0x30 => "M.2 Socket 1-SD (Key E)",
        0x31 => "M.2 Socket 2 (Key B)",
        0x32 => "M.2 Socket 3 (Key M)",
        0xA0 => "PCI Express Gen 5",
        0xA1 => "PCI Express Gen 5 x1",
        0xA2 => "PCI Express Gen 5 x2",
        0xA3 => "PCI Express Gen 5 x4",
        0xA4 => "PCI Express Gen 5 x8",
        0xA5 => "PCI Express Gen 5 x16",
        _ => "Other",
    }
}

fn parse_port_connectors(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 9 {
        return entries;
    }
    let port_type = table[offset + 4];
    let internal_ref = extract_string(table, table[offset + 5], offset, header_len);
    let internal_connector = table[offset + 6];
    let external_ref = extract_string(table, table[offset + 7], offset, header_len);
    let external_connector = table[offset + 8];

    let port_name = match port_type {
        0x01 => "Serial Port 16550A",
        0x02 => "Serial Port 16450",
        0x03 => "Serial Port 8250",
        0x04 => "Parallel Port ECP",
        0x05 => "Parallel Port EPP",
        0x06 => "Parallel Port ECP/EPP",
        0x07 => "Parallel Port PS/2",
        0x08 => "Parallel Port Compatible",
        0x09 => "Keyboard Port (PS/2)",
        0x0A => "PS/2 Mouse Port",
        0x0B => "Video Port",
        0x0C => "Audio Port (Line-in)",
        0x0D => "Audio Port (Line-out)",
        0x0E => "Audio Port (Microphone)",
        0x0F => "Audio Port (Headphones)",
        0x10 => "USB",
        0x11 => "FireWire (IEEE 1394)",
        0x12 => "Network Port (RJ-45)",
        0x13 => "Network Port (BNC)",
        0x14 => "eSATA",
        0x15 => "DisplayPort",
        0x16 => "HDMI",
        0x17 => "DVI",
        0x18 => "SATA",
        _ => "Port",
    };

    let mut name = port_name.to_string();
    if !external_ref.is_empty() {
        name = format!("{} ({})", port_name, external_ref);
    } else if !internal_ref.is_empty() {
        name = format!("{} ({})", port_name, internal_ref);
    }

    let mut details = Vec::new();
    if !internal_ref.is_empty() && internal_ref != "None" {
        details.push(format!("Internal: {internal_ref}"));
    }
    if !external_ref.is_empty() && external_ref != "None" {
        details.push(format!("External: {external_ref}"));
    }
    if internal_connector != 0x00 && internal_connector != 0xFF {
        details.push(format!("Ext Type: {}", smb_connector_type_name(external_connector)));
    }

    if !details.is_empty() {
        entries.push((name, details.join(", ")));
    }
    entries
}

fn parse_system_slot(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 0x14 {
        return entries;
    }
    let designation = extract_string(table, table[offset + 4], offset, header_len);
    let slot_type = table[offset + 5];
    let data_bus_width = table[offset + 7];
    let current_usage = table[offset + 9];

    let slot_name = if !designation.is_empty() {
        designation
    } else {
        smb_slot_type_name(slot_type).to_string()
    };

    let usage = match current_usage {
        0x01 => "Other",
        0x02 => "Available",
        0x03 => "In use",
        0x04 => "Unknown",
        _ => "Unknown",
    };

    let width = match data_bus_width {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "8-bit",
        0x04 => "16-bit",
        0x05 => "32-bit",
        0x06 => "64-bit",
        0x07 => "128-bit",
        0x08 => "1x / x1",
        0x09 => "2x / x2",
        0x0A => "4x / x4",
        0x0B => "8x / x8",
        0x0C => "12x / x12",
        0x0D => "16x / x16",
        0x0E => "32x / x32",
        _ => "Unknown",
    };

    let mut detail = format!("{} - {}", smb_slot_type_name(slot_type), width);
    detail.push_str(&format!(", {usage}"));

    entries.push((format!("Slot: {slot_name}"), detail));
    entries
}

fn parse_cooling_device(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 0x0C {
        return entries;
    }
    let speed_raw = u16::from_le_bytes([table[offset + 8], table[offset + 9]]);
    let description = extract_string(table, table[offset + 4], offset, header_len);
    let status = table[offset + 7];

    let status_str = match status & 0x0F {
        0x00 => "Other",
        0x01 => "Unknown",
        0x02 => "OK",
        0x03 => "Non-critical",
        0x04 => "Critical",
        0x05 => "Non-recoverable",
        _ => "Unknown",
    };

    let mut name = if !description.is_empty() {
        description.clone()
    } else {
        "Cooling Device".to_string()
    };

    if speed_raw != 0xFFFF {
        name.push_str(&format!(" ({speed_raw} RPM)"));
    } else {
        name.push_str(" (Speed Unknown)");
    }

    entries.push(("Cooling".into(), format!("{name} - Status: {status_str}")));
    entries
}

fn parse_temperature_probe(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 0x14 {
        return entries;
    }
    let description = extract_string(table, table[offset + 4], offset, header_len);
    let location = table[offset + 5];
    let status = table[offset + 6];

    let location_str = match location {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "Processor",
        0x04 => "Disk",
        0x05 => "Chassis",
        0x06 => "Power Supply",
        0x07 => "Fan",
        0x08 => "Power Unit",
        0x09 => "Ambient",
        0x0A => "Motherboard",
        _ => "Other",
    };
    let status_str = match status & 0x0F {
        0x00 => "Other",
        0x01 => "Unknown",
        0x02 => "OK",
        0x03 => "Non-critical",
        0x04 => "Critical",
        0x05 => "Non-recoverable",
        _ => "Unknown",
    };

    let mut name = if !description.is_empty() {
        description.clone()
    } else {
        format!("Temperature Probe ({location_str})")
    };

    name.push_str(&format!(" [{status_str}]"));

    entries.push((name, location_str.to_string()));
    entries
}

fn parse_onboard_device(table: &[u8], offset: usize, header_len: u8) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    if header_len < 5 {
        return entries;
    }
    let device_type = table[offset + 4] & 0x7F;
    let status = table[offset + 4] & 0x80;
    let designation = extract_string(table, table[offset + 5], offset, header_len);

    let type_name = match device_type {
        0x01 => "Other",
        0x02 => "Unknown",
        0x03 => "Video Adapter",
        0x04 => "SCSI Controller",
        0x05 => "Ethernet Adapter",
        0x06 => "Token Ring Adapter",
        0x07 => "Sound Device",
        0x08 => "PATA Controller",
        0x09 => "SATA Controller",
        0x0A => "SAS Controller",
        0x0B => "Wireless Adapter",
        0x0C => "Bluetooth Adapter",
        0x0D => "WWAN Adapter",
        0x0E => "NVMe Controller",
        _ => "Other",
    };

    let status_str = if status != 0 { "Enabled" } else { "Disabled" };
    let mut name = type_name.to_string();
    if !designation.is_empty() {
        name = format!("{type_name} ({designation})");
    }

    entries.push((name, status_str.to_string()));
    entries
}

pub fn smbios_sections() -> Vec<Section> {
    let mut sections = Vec::new();
    let Some(raw) = get_raw_smbios() else {
        return sections;
    };
    if raw.len() < std::mem::size_of::<RawSmbiosData>() {
        crate::log_warn!("SMBIOS data too small");
        return sections;
    }

    let header_size = std::mem::size_of::<RawSmbiosData>();
    let mut system_entries = Vec::new();
    let mut mobo_entries = Vec::new();
    let mut bios_entries = Vec::new();
    let mut chassis_entries = Vec::new();
    let mut proc_entries = Vec::new();
    let mut cache_entries: std::collections::HashMap<u8, Vec<(String, String)>> = std::collections::HashMap::new();
    let mut tpm_entries = Vec::new();
    let mut boot_entries = Vec::new();
    let mut connector_entries = Vec::new();
    let mut slot_entries = Vec::new();
    let mut cooling_entries = Vec::new();
    let mut temp_probe_entries = Vec::new();
    let mut onboard_entries = Vec::new();

    let mut pos = header_size;
    while pos + 4 <= raw.len() {
        let kind = raw[pos];
        let length = raw[pos + 1];
        if length < 4 || pos + length as usize > raw.len() {
            break;
        }

        match kind {
            0 => bios_entries.extend(parse_bios_info(&raw, pos, length)),
            1 => system_entries.extend(parse_system_info(&raw, pos, length)),
            2 => mobo_entries.extend(parse_baseboard_info(&raw, pos, length)),
            3 => chassis_entries.extend(parse_chassis_info(&raw, pos, length)),
            4 => proc_entries.extend(parse_processor_info(&raw, pos, length)),
            7 => {
                let level = raw[pos + 2] & 0x07;
                let c = parse_cache_info(&raw, pos, length);
                if !c.is_empty() {
                    cache_entries.insert(level, c);
                }
            }
            8 => connector_entries.extend(parse_port_connectors(&raw, pos, length)),
            9 => slot_entries.extend(parse_system_slot(&raw, pos, length)),
            27 => cooling_entries.extend(parse_cooling_device(&raw, pos, length)),
            28 => temp_probe_entries.extend(parse_temperature_probe(&raw, pos, length)),
            32 => boot_entries.extend(parse_boot_info(&raw, pos, length)),
            41 => onboard_entries.extend(parse_onboard_device(&raw, pos, length)),
            43 => tpm_entries.extend(parse_tpm_info(&raw, pos, length)),
            _ => {}
        }

        pos = advance_past_strings(&raw, pos, length);
    }

    if !system_entries.is_empty() {
        let mut sec = Section::new(Category::System);
        for (label, value) in &system_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !mobo_entries.is_empty() {
        let mut sec = Section::new(Category::Motherboard);
        for (label, value) in &mobo_entries {
            sec.push(label.clone(), value.clone());
        }
        for (label, value) in &chassis_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !proc_entries.is_empty() {
        let mut sec = Section::new(Category::Cpu);
        for (label, value) in &proc_entries {
            sec.push(label.clone(), value.clone());
        }
        for level in [3u8, 2, 1] {
            if let Some(entries) = cache_entries.get(&level) {
                for (label, value) in entries {
                    sec.push(label.clone(), value.clone());
                }
            }
        }
        sections.push(sec);
    }

    if !tpm_entries.is_empty() {
        let mut sec = Section::new(Category::Motherboard);
        for (label, value) in &tpm_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !boot_entries.is_empty() {
        let mut sec = Section::new(Category::System);
        for (label, value) in &boot_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !slot_entries.is_empty() {
        for (label, value) in &slot_entries {
            let mut sec = Section::new(Category::Motherboard);
            sec.push(label.clone(), value.clone());
            sections.push(sec);
        }
    }

    if !connector_entries.is_empty() {
        let mut sec = Section::new(Category::Motherboard);
        for (label, value) in &connector_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !cooling_entries.is_empty() {
        let mut sec = Section::new(Category::System);
        for (label, value) in &cooling_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !temp_probe_entries.is_empty() {
        let mut sec = Section::new(Category::System);
        for (label, value) in &temp_probe_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !onboard_entries.is_empty() {
        let mut sec = Section::new(Category::Motherboard);
        for (label, value) in &onboard_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    if !bios_entries.is_empty() {
        let mut sec = Section::new(Category::System);
        for (label, value) in &bios_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    crate::log_info!(
        "SMBIOS: {} sections ({} sys, {} mobo, {} bios)",
        sections.len(),
        system_entries.len(),
        mobo_entries.len(),
        bios_entries.len()
    );

    let me_entries = query_intel_me_info();
    if !me_entries.is_empty() {
        let mut sec = Section::new(Category::Motherboard);
        for (label, value) in &me_entries {
            sec.push(label.clone(), value.clone());
        }
        sections.push(sec);
    }

    sections
}

pub fn smbios_memory_modules() -> Vec<MemoryModule> {
    let Some(raw) = get_raw_smbios() else {
        return Vec::new();
    };
    if raw.len() < std::mem::size_of::<RawSmbiosData>() {
        return Vec::new();
    }

    let header_size = std::mem::size_of::<RawSmbiosData>();
    let mut modules = Vec::new();
    let mut pos = header_size;

    while pos + 4 <= raw.len() {
        let kind = raw[pos];
        let length = raw[pos + 1];
        if length < 4 || pos + length as usize > raw.len() {
            break;
        }

        if kind == 17
            && let Some(module) = parse_memory_device(&raw, pos, length)
        {
            modules.push(module);
        }

        pos = advance_past_strings(&raw, pos, length);
    }

    modules.retain(|m| !m.size.is_empty());
    modules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_string_returns_empty_for_zero_index() {
        let table = [0u8; 32];
        assert!(extract_string(&table, 0, 0, 4).is_empty());
    }

    #[test]
    fn extract_string_reads_first_string() {
        let mut table = [0u8; 32];
        let data = b"Hello\0";
        // strings start at data_offset + struct_len = 8 + 4 = 12
        table[12..12 + data.len()].copy_from_slice(data);
        assert_eq!(extract_string(&table, 1, 8, 4), "Hello");
    }

    #[test]
    fn format_smbios_uuid_is_correct() {
        let raw = [
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D,
            0x0E, 0x0F, 0x10,
        ];
        let uuid = format_smbios_uuid(&raw);
        assert_eq!(uuid, "04030201-0605-0807-090A-0B0C0D0E0F10");
    }
}
