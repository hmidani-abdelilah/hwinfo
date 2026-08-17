use crate::core::model::{Category, Section};

#[cfg(target_arch = "x86_64")]
mod x86_impl {
    use std::arch::x86_64::{__cpuid, __cpuid_count, CpuidResult};

    fn cpuid(leaf: u32) -> CpuidResult {
        __cpuid(leaf)
    }

    fn cpuid_count(leaf: u32, sub: u32) -> CpuidResult {
        __cpuid_count(leaf, sub)
    }

    fn bit(value: u32, bit: u32) -> bool {
        (value >> bit) & 1 == 1
    }

    pub fn vendor_string() -> String {
        let r = cpuid(0);
        let mut buf = [0u8; 12];
        buf[0..4].copy_from_slice(&r.ebx.to_le_bytes());
        buf[4..8].copy_from_slice(&r.edx.to_le_bytes());
        buf[8..12].copy_from_slice(&r.ecx.to_le_bytes());
        String::from_utf8_lossy(&buf).to_string()
    }

    pub fn brand_string() -> String {
        let mut buf = [0u8; 48];
        for (i, leaf) in [0x80000002u32, 0x80000003, 0x80000004].iter().enumerate() {
            let r = cpuid(*leaf);
            let off = i * 16;
            buf[off..off + 4].copy_from_slice(&r.eax.to_le_bytes());
            buf[off + 4..off + 8].copy_from_slice(&r.ebx.to_le_bytes());
            buf[off + 8..off + 12].copy_from_slice(&r.ecx.to_le_bytes());
            buf[off + 12..off + 16].copy_from_slice(&r.edx.to_le_bytes());
        }
        let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(&buf[..end]).trim().to_string()
    }

    pub fn family_model_stepping() -> (u32, u32, u32) {
        let r = cpuid(1);
        let stepping = r.eax & 0xF;
        let mut model = (r.eax >> 4) & 0xF;
        let mut family = (r.eax >> 8) & 0xF;
        if family == 0xF {
            family += (r.eax >> 20) & 0xFF;
        }
        if family == 0x6 || family == 0xF {
            model += ((r.eax >> 16) & 0xF) << 4;
        }
        (family, model, stepping)
    }

    pub fn logical_cores() -> u32 {
        let r = cpuid(1);
        ((r.ebx >> 16) & 0xFF).max(1)
    }

    #[derive(Debug, Clone)]
    pub struct CacheInfo {
        pub level: u32,
        pub kind: String,
        pub size_kb: u32,
    }

    pub fn deterministic_cache_topology() -> Vec<CacheInfo> {
        let mut caches = Vec::new();
        let mut sub = 0u32;
        loop {
            let r = cpuid_count(4, sub);
            let cache_type = r.eax & 0x1F;
            if cache_type == 0 {
                break;
            }
            let level = (r.eax >> 5) & 0x7;
            let line_size = (r.ebx & 0xFFF) + 1;
            let partitions = ((r.ebx >> 12) & 0x3FF) + 1;
            let ways = ((r.ebx >> 22) & 0x3FF) + 1;
            let sets = r.ecx + 1;
            let size_bytes = ways * partitions * line_size * sets;
            let size_kb = size_bytes / 1024;
            let kind = match cache_type {
                1 => "Data",
                2 => "Instruction",
                3 => "Unified",
                _ => "Unknown",
            };
            caches.push(CacheInfo {
                level,
                kind: kind.to_string(),
                size_kb,
            });
            sub += 1;
        }
        caches
    }

    pub fn legacy_cache_info() -> Vec<CacheInfo> {
        let mut caches = Vec::new();
        let r6 = cpuid(0x80000006);
        let l2_kb = (r6.ecx >> 16) & 0xFFFF;
        if l2_kb > 0 {
            caches.push(CacheInfo {
                level: 2,
                kind: "Unified".into(),
                size_kb: l2_kb,
            });
        }
        let l3_kb = ((r6.edx >> 18) & 0x3FFF) * 512;
        if l3_kb > 0 {
            caches.push(CacheInfo {
                level: 3,
                kind: "Unified".into(),
                size_kb: l3_kb,
            });
        }
        let r5 = cpuid(0x80000005);
        let l1d = (r5.ecx >> 24) & 0xFF;
        if l1d > 0 {
            caches.push(CacheInfo {
                level: 1,
                kind: "Data".into(),
                size_kb: l1d,
            });
        }
        let l1i = (r5.edx >> 24) & 0xFF;
        if l1i > 0 {
            caches.push(CacheInfo {
                level: 1,
                kind: "Instruction".into(),
                size_kb: l1i,
            });
        }
        caches
    }

    pub fn supported_features() -> Vec<String> {
        let r1 = cpuid(1);
        let ecx1 = r1.ecx;
        let edx1 = r1.edx;

        let r7 = cpuid_count(7, 0);
        let ebx7 = r7.ebx;
        let ecx7 = r7.ecx;

        let r81 = cpuid(0x80000001);
        let ecx81 = r81.ecx;
        let edx81 = r81.edx;

        let mut features = Vec::new();

        if bit(ecx1, 0) {
            features.push("SSE3".into());
        }
        if bit(ecx1, 1) {
            features.push("PCLMULQDQ".into());
        }
        if bit(ecx1, 9) {
            features.push("SSSE3".into());
        }
        if bit(ecx1, 12) {
            features.push("FMA".into());
        }
        if bit(ecx1, 13) {
            features.push("CX16".into());
        }
        if bit(ecx1, 19) {
            features.push("SSE4.1".into());
        }
        if bit(ecx1, 20) {
            features.push("SSE4.2".into());
        }
        if bit(ecx1, 22) {
            features.push("MOVBE".into());
        }
        if bit(ecx1, 23) {
            features.push("POPCNT".into());
        }
        if bit(ecx1, 25) {
            features.push("AES-NI".into());
        }
        if bit(ecx1, 26) {
            features.push("XSAVE".into());
        }
        if bit(ecx1, 28) {
            features.push("AVX".into());
        }
        if bit(edx1, 25) {
            features.push("SSE".into());
        }
        if bit(edx1, 26) {
            features.push("SSE2".into());
        }
        if bit(edx1, 29) {
            features.push("TM".into());
        }
        if bit(edx1, 27) {
            features.push("MMX".into());
        }

        if bit(ebx7, 3) {
            features.push("BMI1".into());
        }
        if bit(ebx7, 5) {
            features.push("AVX2".into());
        }
        if bit(ebx7, 8) {
            features.push("BMI2".into());
        }
        if bit(ebx7, 16) {
            features.push("AVX-512F".into());
        }
        if bit(ebx7, 17) {
            features.push("AVX-512DQ".into());
        }
        if bit(ebx7, 21) {
            features.push("AVX-512BW".into());
        }
        if bit(ebx7, 26) {
            features.push("AVX-512VL".into());
        }
        if bit(ebx7, 28) {
            features.push("AVX-512VBMI".into());
        }
        if bit(ebx7, 29) {
            features.push("AVX-512VBMI2".into());
        }
        if bit(ecx7, 0) {
            features.push("AVX-512VNNI".into());
        }
        if bit(ecx7, 1) {
            features.push("AVX-512BITALG".into());
        }

        if bit(ecx81, 0) {
            features.push("LAHF/LAHF".into());
        }
        if bit(ecx81, 5) {
            features.push("LZCNT".into());
        }
        if bit(ecx81, 8) {
            features.push("ABM".into());
        }
        if bit(edx81, 11) {
            features.push("SYSCALL/SYSRET".into());
        }
        if bit(edx81, 20) {
            features.push("NX".into());
        }
        if bit(edx81, 29) {
            features.push("LM".into());
        }

        features
    }

    /// CPUID leaf 0xB / 0x1F topology result for one logical processor.
    #[derive(Debug, Clone, Copy, Default)]
    #[allow(dead_code)]
    pub struct TopoEntry {
        pub level: u32,
        pub level_type: u32,
        pub num_logical: u32,
        pub shift_right: u32,
        pub apic_id: u32,
    }

    /// Per-package topology: list of logical-processor descriptors.
    #[derive(Debug, Clone)]
    #[allow(dead_code)]
    pub struct CpuTopology {
        pub packages: u32,
        pub physical_cores: u32,
        pub smt_cores: u32,
        pub entries: Vec<TopoEntry>,
    }

    fn read_topo_leaf(leaf: u32) -> Vec<TopoEntry> {
        let mut entries = Vec::new();
        let mut sub = 0u32;
        loop {
            let r = cpuid_count(leaf, sub);
            let num_logical = r.ebx & 0xFFFF;
            if num_logical == 0 {
                break;
            }
            let level = r.ecx & 0xFFFF;
            let level_type = if leaf == 0x1F {
                (r.ecx >> 8) & 0xFF
            } else if level == 1 {
                1
            } else {
                2
            };
            let shift = r.eax & 0x1F;
            entries.push(TopoEntry {
                level,
                level_type,
                num_logical,
                shift_right: shift,
                apic_id: r.edx,
            });
            sub += 1;
        }
        entries
    }

    pub fn cpu_topology() -> CpuTopology {
        let mut entries = read_topo_leaf(0x1F);
        if entries.is_empty() {
            entries = read_topo_leaf(0x0B);
        }
        let smt_cores = entries
            .iter()
            .find(|e| e.level_type == 1)
            .map(|e| e.num_logical)
            .unwrap_or(1);
        let physical_cores = entries
            .iter()
            .find(|e| e.level_type == 2)
            .map(|e| e.num_logical)
            .unwrap_or_else(|| logical_cores() / smt_cores);
        let packages = entries
            .iter()
            .filter(|e| e.level_type == 2)
            .map(|e| {
                let max_id = entries
                    .iter()
                    .filter(|x| x.level == e.level)
                    .map(|x| x.apic_id)
                    .max()
                    .unwrap_or(0);
                1 + max_id
            })
            .max()
            .unwrap_or(1);
        CpuTopology {
            packages,
            physical_cores,
            smt_cores,
            entries,
        }
    }

    pub fn cpu_info_entries() -> Vec<crate::core::model::Entry> {
        let mut entries = Vec::new();

        let brand = brand_string();
        if !brand.is_empty() {
            entries.push(crate::core::model::Entry {
                label: "Name".into(),
                value: brand,
            });
        }

        let vendor = vendor_string();
        if !vendor.is_empty() {
            entries.push(crate::core::model::Entry {
                label: "Vendor".into(),
                value: vendor,
            });
        }

        entries.push(crate::core::model::Entry {
            label: "Architecture".into(),
            value: std::env::consts::ARCH.to_string(),
        });

        let (family, model, stepping) = family_model_stepping();
        entries.push(crate::core::model::Entry {
            label: "Family / Model / Stepping".into(),
            value: format!("{family:#X}h / {model:#X}h / {stepping}"),
        });

        entries.push(crate::core::model::Entry {
            label: "Logical cores".into(),
            value: logical_cores().to_string(),
        });

        let topo = cpu_topology();
        if topo.packages > 1 {
            entries.push(crate::core::model::Entry {
                label: "Packages (sockets)".into(),
                value: topo.packages.to_string(),
            });
        }
        if topo.physical_cores > 0 {
            entries.push(crate::core::model::Entry {
                label: "Physical cores".into(),
                value: format!("{} ({} threads/core)", topo.physical_cores, topo.smt_cores),
            });
        }

        let caches = deterministic_cache_topology();
        if caches.is_empty() {
            let legacy = legacy_cache_info();
            if !legacy.is_empty() {
                let layout = legacy
                    .iter()
                    .map(|c| {
                        format!(
                            "L{}{} {}K",
                            c.level,
                            c.kind.chars().next().unwrap_or('?'),
                            c.size_kb
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                entries.push(crate::core::model::Entry {
                    label: "Cache".into(),
                    value: layout,
                });
            }
        } else {
            let layout = caches
                .iter()
                .map(|c| {
                    let suffix = if c.size_kb >= 1024 {
                        format!("{:.0}M", c.size_kb as f64 / 1024.0)
                    } else {
                        format!("{}K", c.size_kb)
                    };
                    format!(
                        "L{}{} {}",
                        c.level,
                        c.kind.chars().next().unwrap_or('?'),
                        suffix
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            entries.push(crate::core::model::Entry {
                label: "Cache".into(),
                value: layout,
            });
        }

        let features = supported_features();
        if !features.is_empty() {
            entries.push(crate::core::model::Entry {
                label: "Supported technologies".into(),
                value: features.join(", "),
            });
        }

        entries
    }
}

#[cfg(not(target_arch = "x86_64"))]
mod x86_impl {
    use crate::core::model::Entry;

    pub fn cpu_info_entries() -> Vec<Entry> {
        vec![Entry {
            label: "Architecture".into(),
            value: std::env::consts::ARCH.to_string(),
        }]
    }
}

pub fn cpu_info_section() -> Section {
    let mut sec = Section::new(Category::Cpu);
    for entry in x86_impl::cpu_info_entries() {
        sec.push(entry.label, entry.value);
    }
    sec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_info_section_has_entries() {
        let sec = cpu_info_section();
        assert!(!sec.is_empty());
    }
}
