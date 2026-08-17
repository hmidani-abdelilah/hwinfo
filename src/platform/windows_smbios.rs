use crate::core::model::{Category, Section};

const RSMB: u32 = 0x524D_4253;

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
        entries.push(("BIOS vendor".into(), vendor));
    }
    if !version.is_empty() {
        entries.push(("BIOS version".into(), version));
    }
    if !release_date.is_empty() {
        entries.push(("BIOS date".into(), release_date));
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
    entries
}

fn parse_memory_device(table: &[u8], offset: usize, header_len: u8) -> Option<MemoryModule> {
    if header_len < 21 {
        return None;
    }
    let size_raw = u16::from_le_bytes([table[offset + 8], table[offset + 9]]);
    let kind_raw = table[offset + 12];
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

    let kind = match kind_raw {
        0x0F => "DDR",
        0x12 => "DDR",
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
    };

    if header_len >= 0x22 {
        let conf_speed = u16::from_le_bytes([table[offset + 0x20], table[offset + 0x21]]);
        if conf_speed > 0 {
            module.configured_speed = format!("{conf_speed} MT/s");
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
