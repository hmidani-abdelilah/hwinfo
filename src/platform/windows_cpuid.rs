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
        let edx7 = r7.edx;

        let r81 = cpuid(0x80000001);
        let ecx81 = r81.ecx;
        let edx81 = r81.edx;

        let r87 = cpuid(0x80000007);
        let edx87 = r87.edx;

        let r88 = cpuid(0x80000008);
        let ebx88 = r88.ebx;

        let mut features = Vec::new();

        // Leaf 0x01 ECX — standard feature flags
        let ecx1_flags: &[(u32, &str)] = &[
            (0, "SSE3"),
            (1, "PCLMULQDQ"),
            (2, "DTES64"),
            (3, "MONITOR"),
            (4, "DS-CPL"),
            (5, "VMX"),
            (6, "SMX"),
            (7, "EIST"),
            (8, "TM2"),
            (9, "SSSE3"),
            (10, "CNXT-ID"),
            (11, "SDBG"),
            (12, "FMA"),
            (13, "CX16"),
            (14, "XTPR"),
            (15, "PDCM"),
            (17, "PCID"),
            (18, "DCA"),
            (19, "SSE4.1"),
            (20, "SSE4.2"),
            (21, "X2APIC"),
            (22, "MOVBE"),
            (23, "POPCNT"),
            (24, "TSC-DEADLINE-TIMER"),
            (25, "AES-NI"),
            (26, "XSAVE"),
            (27, "OSXSAVE"),
            (28, "AVX"),
            (29, "F16C"),
            (30, "RDRAND"),
            (31, "HYPERVISOR"),
        ];
        for &(bit_pos, name) in ecx1_flags {
            if bit(ecx1, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x01 EDX — standard feature flags
        let edx1_flags: &[(u32, &str)] = &[
            (0, "FPU"),
            (1, "VME"),
            (2, "DE"),
            (3, "PSE"),
            (4, "TSC"),
            (5, "MSR"),
            (6, "PAE"),
            (7, "MCE"),
            (8, "CX8"),
            (9, "APIC"),
            (11, "SEP"),
            (12, "MTRR"),
            (13, "PGE"),
            (14, "MCA"),
            (15, "CMOV"),
            (16, "PAT"),
            (17, "PSE-36"),
            (18, "PSN"),
            (19, "CLFSH"),
            (21, "DS"),
            (22, "ACPI"),
            (23, "MMX"),
            (24, "FXSR"),
            (25, "SSE"),
            (26, "SSE2"),
            (27, "SS"),
            (28, "HTT"),
            (29, "TM"),
            (30, "IA64"),
            (31, "PBE"),
        ];
        for &(bit_pos, name) in edx1_flags {
            if bit(edx1, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x07 sub=0 EBX — extended feature flags
        let ebx7_flags: &[(u32, &str)] = &[
            (0, "FSGSBASE"),
            (1, "TSC-ADJUST"),
            (2, "SGX"),
            (3, "BMI1"),
            (4, "HLE"),
            (5, "AVX2"),
            (6, "FDP-EXCPTN-ONLY"),
            (7, "SMEP"),
            (8, "BMI2"),
            (9, "ERMS"),
            (10, "INVPCID"),
            (11, "RTM"),
            (12, "FPCSDS"),
            (13, "MPX"),
            (14, "RDT-A"),
            (15, "AVX512F"),
            (16, "AVX512DQ"),
            (17, "RDSEED"),
            (18, "ADX"),
            (19, "SMAP"),
            (20, "AVX512_IFMA"),
            (21, "AVX512BW"),
            (22, "CLFLUSHOPT"),
            (23, "CLWB"),
            (24, "Intel PT"),
            (25, "AVX512CD"),
            (26, "AVX512VL"),
            (27, "SHA"),
            (28, "AVX512VBMI"),
            (29, "AVX512VBMI2"),
            (30, "GFNI"),
            (31, "VAES"),
        ];
        for &(bit_pos, name) in ebx7_flags {
            if bit(ebx7, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x07 sub=0 ECX — extended feature flags
        let ecx7_flags: &[(u32, &str)] = &[
            (0, "AVX512VNNI"),
            (1, "AVX512BITALG"),
            (2, "TME"),
            (3, "AVX512_VPOPCNTDQ"),
            (4, "VA57"),
            (5, "MAWAU"),
            (8, "PKU"),
            (9, "OSPKE"),
            (10, "AVX512_VAES"),
            (11, "AVX512_Vpclmulqdq"),
            (12, "AVX512_VNNI_INT8"),
            (13, "AVX512_BF16"),
            (14, "LASS"),
            (17, "RTM_ALWAYS_ABORT"),
            (18, "AVX512_FP16"),
            (19, "AVX512_DL"),
            (20, "AVX512_IFMA"),
            (22, "PCONFIG"),
            (26, "CET_SSS"),
            (27, "AVX512_GFNI"),
            (28, "VAES"),
            (29, "AVX512_VAES"),
            (30, "AVX512_VCLMULQDQ"),
            (31, "AVX512_VNNI_INT16"),
        ];
        for &(bit_pos, name) in ecx7_flags {
            if bit(ecx7, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x07 sub=0 EDX — extended feature flags
        let edx7_flags: &[(u32, &str)] = &[
            (2, "AVX512_4VNNIW"),
            (3, "AVX512_4FMAPS"),
            (4, "FSRM"),
            (5, "INVLPGB"),
            (6, "RTM_ALWAYS_ABORT2"),
            (8, "RTM"),
            (10, "MD_CLEAR"),
            (11, "RTM_ALWAYS_ABORT3"),
            (14, "RTM"),
            (18, "RTM"),
            (19, "AVX512_VBMI1"),
            (20, "AVX512_VBMI2"),
            (21, "AVX512_4FMAPS"),
            (23, "AVX512_VPCLMULQDQ"),
            (24, "AVX512_VNNI"),
            (25, "AVX512_BITALG"),
            (26, "AVX512_VPOPCNTDQ"),
            (28, "AVX512_4FMAPS"),
            (29, "AVX512_VBMI1"),
            (30, "AVX512_VBMI2"),
            (31, "AVX512_VNNI_INT16"),
        ];
        for &(bit_pos, name) in edx7_flags {
            if bit(edx7, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x80000001 ECX — extended AMD/Intel feature flags
        let ecx81_flags: &[(u32, &str)] = &[
            (0, "LAHF/SAHF"),
            (1, "CMP_LEGACY"),
            (2, "SVM"),
            (3, "EXTAPIC"),
            (4, "CR8_LEGACY"),
            (5, "LZCNT"),
            (6, "SSE4A"),
            (7, "MISALIGNED-SSE"),
            (8, "ABM"),
            (9, "SSE5"),
            (10, "TBM"),
            (11, "MONITORX"),
            (12, "NODEID_MSR"),
            (15, "CDIB_L1"),
            (16, "MMXEXT"),
            (21, "IBS"),
            (22, "XOP"),
            (23, "SKINIT"),
            (24, "WDT"),
            (25, "LWP"),
            (27, "FMA4"),
            (28, "TCE"),
            (30, "NODEID_MSR"),
            (31, "TBM2"),
        ];
        for &(bit_pos, name) in ecx81_flags {
            if bit(ecx81, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x80000001 EDX — extended AMD/Intel feature flags
        let edx81_flags: &[(u32, &str)] = &[
            (0, "FPU"),
            (1, "VME"),
            (2, "DE"),
            (3, "PSE"),
            (4, "TSC"),
            (5, "MSR"),
            (6, "PAE"),
            (7, "MCE"),
            (8, "CX8"),
            (9, "APIC"),
            (11, "SEP"),
            (12, "MTRR"),
            (13, "PGE"),
            (14, "MCA"),
            (15, "CMOV"),
            (16, "PAT"),
            (17, "PSE36"),
            (20, "NX"),
            (23, "MMX"),
            (24, "MMXEXT"),
            (25, "FXSR"),
            (26, "FXSR_OPT"),
            (27, "GBPAGES"),
            (29, "LM"),
            (30, "RDTSCP"),
            (31, "LM-32"),
        ];
        for &(bit_pos, name) in edx81_flags {
            if bit(edx81, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x80000007 EDX — advanced power management
        let edx87_flags: &[(u32, &str)] = &[
            (0, "TS"),
            (1, "FID"),
            (2, "TTP"),
            (3, "TM"),
            (5, "STC"),
            (6, "100MHz-steps"),
            (7, "HWP"),
            (8, "TSC-CONST"),
            (9, "PB"),
            (10, "IOCB"),
            (11, "PROC-CTL-FAM"),
            (13, "INVTSC"),
            (14, "CPPC"),
            (16, "EPB"),
            (17, "IA32-ENERGY-PERF-BIAS"),
            (18, "PROC-CTL-FAM"),
        ];
        for &(bit_pos, name) in edx87_flags {
            if bit(edx87, bit_pos) {
                features.push(name.into());
            }
        }

        // Leaf 0x80000008 EBX — extended virtual address
        let ebx88_flags: &[(u32, &str)] = &[
            (0, "CLZERO"),
            (1, "IRPERF"),
            (2, "RDT-A"),
            (3, "RDPRU"),
            (4, "MCOMMIT"),
            (5, "WBNOINVD"),
            (6, "IBPB"),
            (7, "INT_WBINVD"),
            (8, "IBRS"),
            (9, "STIBP"),
            (10, "IBRS-ALWAYS"),
            (11, "SSBD"),
            (12, "SSBD-VIA-VMM"),
            (13, "FSRS"),
            (14, "FSRC"),
            (15, "CFB-CTL"),
            (16, "FCSR"),
            (17, "FCE"),
            (18, "LFENCE-RDTSC"),
            (27, "NO-SMM-CTL-MSR"),
            (29, "RDPRU-EXT"),
            (31, "BP_CACHE"),
        ];
        for &(bit_pos, name) in ebx88_flags {
            if bit(ebx88, bit_pos) {
                features.push(name.into());
            }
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

    pub fn codename_from_family_model(family: u32, model: u32) -> &'static str {
        match (family, model) {
            (6, 0x97) | (6, 0x9A) => "Alder Lake",
            (6, 0xB7) | (6, 0xBA) | (6, 0xBF) => "Raptor Lake",
            (6, 0xC6) | (6, 0xCA) => "Raptor Lake-S",
            (6, 0xAD) | (6, 0xAE) | (6, 0xAF) => "Sapphire Rapids",
            (6, 0xCF) => "Emerald Rapids",
            (6, 0x8C) => "Tiger Lake",
            (6, 0x8D) => "Tiger Lake",
            (6, 0x8E) | (6, 0x9E) => "Tiger Lake",
            (6, 0xA5) | (6, 0xA6) => "Comet Lake",
            (6, 0x7D) | (6, 0x7E) => "Ice Lake",
            (6, 0x7A) => "Ice Lake",
            (6, 0x6E) | (6, 0x6F) => "Skylake",
            (6, 0x5E) | (6, 0x5F) | (6, 0x4E) => "Skylake",
            (6, 0x3E) | (6, 0x3F) => "Haswell",
            (6, 0x45) | (6, 0x46) => "Haswell",
            (6, 0x47) => "Broadwell",
            (6, 0x3D) => "Broadwell",
            (6, 0x37) | (6, 0x4A) | (6, 0x4D) => "Silvermont",
            (6, 0x55) => "Skylake-X",
            (25, 0x00..=0x1F) => "Zen",
            (25, 0x20..=0x3F) => "Zen 2",
            (25, 0x40..=0x5F) => "Zen 3",
            (25, 0x60..=0x7F) => "Zen 4",
            (25, 0x80..=0xAF) => "Zen 4",
            (25, 0xB0..=0xEF) => "Zen 5",
            _ => "Unknown",
        }
    }

    pub fn socket_type_string(family: u32, model: u32) -> &'static str {
        match (family, model) {
            (6, 0x97) | (6, 0x9A) | (6, 0xB7) | (6, 0xBA) | (6, 0xBF) | (6, 0xC6)
            | (6, 0xCA) => "Socket V (LGA1700)",
            (6, 0x55) => "Socket LGA2066",
            (6, 0x6E) | (6, 0x6F) | (6, 0x5E) | (6, 0x5F) | (6, 0x4E) => {
                "Socket LGA1151"
            }
            (6, 0x3E) | (6, 0x3F) => "Socket LGA2011",
            (6, 0x3D) | (6, 0x47) => "Socket LGA1150",
            (25, 0x00..=0x0F) | (25, 0x20..=0x2F) => "Socket AM4",
            (25, 0x40..=0x5F) => "Socket AM4/AM5",
            (25, 0x60..=0x7F) => "Socket AM5",
            _ => "Unknown",
        }
    }

    pub fn cpu_base_freq_mhz() -> u32 {
        let r = cpuid(0x16);
        r.eax & 0xFFFF
    }

    pub fn cpu_tdp_tjmax() -> (Option<f32>, Option<u32>) {
        let r6 = cpuid(0x06);

        let has_tdp = bit(r6.ecx, 0);
        let tdp = if has_tdp {
            Some((r6.eax & 0x7FFF) as f32 * 0.001 * 1000.0 / 8.0)
        } else {
            None
        };

        let tj_max = {
            let therm_sensor = cpuid(6);
            if bit(therm_sensor.edx, 0) {
                Some(((therm_sensor.eax >> 16) & 0xFF) + 1)
            } else {
                None
            }
        };

        (tdp, tj_max)
    }

    pub fn microcode_revision() -> u32 {
        let r = cpuid(0x8B);
        if r.eax != 0 {
            return r.eax >> 16;
        }
        let r1 = cpuid(1);
        r1.ebx >> 8
    }

    pub fn extended_addr_sizes() -> (u32, u32) {
        let r = cpuid(0x80000008);
        let physical = r.eax & 0xFF;
        let virtual_bits = (r.eax >> 8) & 0xFF;
        (physical, virtual_bits)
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

        let codename = codename_from_family_model(family, model);
        entries.push(crate::core::model::Entry {
            label: "Codename".into(),
            value: codename.into(),
        });

        let socket = socket_type_string(family, model);
        entries.push(crate::core::model::Entry {
            label: "Socket".into(),
            value: socket.into(),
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

        let base_freq = cpu_base_freq_mhz();
        if base_freq > 0 {
            entries.push(crate::core::model::Entry {
                label: "Base Frequency".into(),
                value: format!("{} MHz", base_freq),
            });
        }

        let (tdp, tj_max) = cpu_tdp_tjmax();
        if let Some(tdp_val) = tdp {
            entries.push(crate::core::model::Entry {
                label: "TDP".into(),
                value: format!("{:.1} W", tdp_val),
            });
        }
        if let Some(tj) = tj_max {
            entries.push(crate::core::model::Entry {
                label: "Tj Max".into(),
                value: format!("{} °C", tj),
            });
        }

        let microcode = microcode_revision();
        if microcode > 0 {
            entries.push(crate::core::model::Entry {
                label: "Microcode Revision".into(),
                value: format!("{:#X}", microcode),
            });
        }

        let (phys_bits, virt_bits) = extended_addr_sizes();
        if phys_bits > 0 {
            entries.push(crate::core::model::Entry {
                label: "Physical Address Size".into(),
                value: format!("{} bits", phys_bits),
            });
        }
        if virt_bits > 0 {
            entries.push(crate::core::model::Entry {
                label: "Virtual Address Size".into(),
                value: format!("{} bits", virt_bits),
            });
        }

        let features = supported_features();
        if !features.is_empty() {
            entries.push(crate::core::model::Entry {
                label: "Supported technologies".into(),
                value: features.join(", "),
            });
        }

        let r6 = cpuid(0x06);
        let mut enhanced: Vec<&str> = Vec::new();
        if bit(r6.ecx, 0) {
            enhanced.push("Turbo Boost");
        }
        if bit(r6.ecx, 3) {
            enhanced.push("Turbo Boost 3.0");
        }
        if bit(r6.ecx, 7) {
            enhanced.push("HWP");
        }
        if bit(r6.ecx, 14) {
            enhanced.push("EIST");
        }
        if bit(r6.edx, 8) {
            enhanced.push("Turbo Boost Max 3.0");
        }
        if bit(r6.edx, 9) {
            enhanced.push("Hardware Controlled P-states");
        }
        let r1 = cpuid(1);
        if bit(r1.edx, 22) {
            enhanced.push("TM1");
        }
        if bit(r1.edx, 23) {
            enhanced.push("TM2");
        }
        if bit(r1.ecx, 20) {
            enhanced.push("x2APIC");
        }

        let ebx7 = cpuid_count(7, 0).ebx;
        if bit(ebx7, 0) {
            enhanced.push("FSGSBASE");
        }
        if bit(ebx7, 1) {
            enhanced.push("BMI1");
        }
        if bit(ebx7, 3) {
            enhanced.push("BMI2");
        }
        if bit(ebx7, 5) {
            enhanced.push("AVX2");
        }
        if bit(ebx7, 16) {
            enhanced.push("AVX512-F");
        }
        if bit(ebx7, 29) {
            enhanced.push("SHA");
        }

        let edx2 = cpuid(0x80000002).edx;
        if bit(edx2, 0) {
            enhanced.push("MLC Streamer Prefetcher");
        }
        if bit(edx2, 1) {
            enhanced.push("MLC Spatial Prefetcher");
        }
        if bit(edx2, 2) {
            enhanced.push("DCU Streamer Prefetcher");
        }
        if bit(edx2, 3) {
            enhanced.push("DCU IP Prefetcher");
        }

        if !enhanced.is_empty() {
            entries.push(crate::core::model::Entry {
                label: "Enhanced Features".into(),
                value: enhanced.join(", "),
            });
        }

        // CPU SKU features
        let mut sku = Vec::new();
        let edx1 = cpuid(0x01).edx;
        let ebx7 = cpuid_count(0x07, 0).ebx;
        let ecx7 = cpuid_count(0x07, 0).ecx;
        let edx7 = cpuid_count(0x07, 0).edx;
        let edx_ext = cpuid(0x80000001).edx;

        if bit(edx1, 28) {
            sku.push("Hyper-Threading (SMT)");
        }
        if bit(ebx7, 3) {
            sku.push("AVX2");
        }
        if bit(ecx7, 5) {
            sku.push("VAES");
        }
        if bit(edx7, 5) {
            sku.push("AVX-512F");
        }
        if bit(edx7, 29) {
            sku.push("SHA Extensions");
        }
        if bit(edx_ext, 20) {
            sku.push("NX (No-Execute)");
        }
        if bit(edx_ext, 11) {
            sku.push("SYSCALL/SYSRET");
        }

        if !sku.is_empty() {
            entries.push(crate::core::model::Entry {
                label: "CPU SKU Features".into(),
                value: sku.join(", "),
            });
        }

        // Vulnerability mitigations
        let mut mitigations = Vec::new();

        // Check Windows registry for mitigation settings
        #[cfg(target_os = "windows")]
        {
            use winreg::enums::*;
            use winreg::RegKey;

            let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
            let mem_path =
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";

            if let Ok(mem_key) = hklm.open_subkey_with_flags(mem_path, KEY_READ) {
                if let Ok(val) = mem_key.get_value::<u32, _>("FeatureSettingsOverride") {
                    if val & 1 == 0 {
                        mitigations.push("Meltdown: Protected".to_string());
                    } else {
                        mitigations.push("Meltdown: Disabled".to_string());
                    }
                    if val & 2 == 0 {
                        mitigations.push("Spectre v2: Protected".to_string());
                    } else {
                        mitigations.push("Spectre v2: Disabled".to_string());
                    }
                    if val & 4 == 0 {
                        mitigations.push("Spectre v2 SSBD: Protected".to_string());
                    } else {
                        mitigations.push("Spectre v2 SSBD: Disabled".to_string());
                    }
                } else {
                    mitigations.push("Meltdown: Default (Protected)".to_string());
                    mitigations.push("Spectre v2: Default (Protected)".to_string());
                    mitigations.push("Spectre v2 SSBD: Default (Protected)".to_string());
                }
            }
        }

        if !mitigations.is_empty() {
            entries.push(crate::core::model::Entry {
                label: "Vulnerability Mitigations".into(),
                value: mitigations.join(", "),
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

    pub fn vendor_string() -> String {
        String::new()
    }

    pub fn codename_from_family_model(_f: u32, _m: u32) -> &'static str {
        "Unknown"
    }

    pub fn socket_type_string(_f: u32, _m: u32) -> &'static str {
        "Unknown"
    }

    pub fn cpu_base_freq_mhz() -> u32 {
        0
    }

    pub fn cpu_tdp_tjmax() -> (Option<f32>, Option<u32>) {
        (None, None)
    }

    pub fn microcode_revision() -> u32 {
        0
    }

    pub fn extended_addr_sizes() -> (u32, u32) {
        (0, 0)
    }
}

pub fn cpu_info_section() -> Section {
    let mut sec = Section::new(Category::Cpu);
    for entry in x86_impl::cpu_info_entries() {
        sec.push(entry.label, entry.value);
    }
    sec
}

#[allow(dead_code)]
pub fn vendor_string() -> String {
    x86_impl::vendor_string()
}

#[allow(dead_code)]
pub fn codename_from_family_model(family: u32, model: u32) -> &'static str {
    x86_impl::codename_from_family_model(family, model)
}

#[allow(dead_code)]
pub fn cpu_tdp_tjmax() -> (Option<f32>, Option<u32>) {
    x86_impl::cpu_tdp_tjmax()
}

#[allow(dead_code)]
pub fn microcode_revision() -> u32 {
    x86_impl::microcode_revision()
}

#[allow(dead_code)]
pub fn extended_addr_sizes() -> (u32, u32) {
    x86_impl::extended_addr_sizes()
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
