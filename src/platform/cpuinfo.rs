use std::collections::HashSet;
use std::path::Path;

/// CPU detail derived from `/proc/cpuinfo` (Linux).
#[derive(Debug, Default)]
pub struct CpuInfo {
    pub model_name: String,
    /// Number of physical packages/sockets.
    pub sockets: usize,
    /// Unique (socket, core) pairs — physical cores.
    pub cores: usize,
    /// Number of `processor` entries — logical threads.
    pub threads: usize,
    /// Raw feature flags (e.g. `avx2`, `sse4_2`).
    pub features: Vec<String>,
    /// Microcode revision.
    pub microcode: String,
    /// CPU stepping.
    pub stepping: String,
}

/// One CPU cache level from sysfs (`/sys/devices/system/cpu/cpu0/cache`).
#[derive(Debug, PartialEq, Eq)]
pub struct CacheLevel {
    pub level: u8,
    pub kind: String,
    pub size_kb: u64,
}

/// Parses `/proc/cpuinfo` text into an aggregated `CpuInfo`.
pub fn parse_cpuinfo(content: &str) -> CpuInfo {
    let mut info = CpuInfo::default();
    let mut phys: HashSet<String> = HashSet::new();
    let mut cores: HashSet<(String, String)> = HashSet::new();
    let mut flags: HashSet<String> = HashSet::new();
    let mut current_phys = String::new();

    for raw in content.lines() {
        let line = raw.trim();
        if line.starts_with("processor") {
            info.threads += 1;
        } else if let Some(rest) = line.strip_prefix("model name") {
            if info.model_name.is_empty() {
                info.model_name = value_of(rest);
            }
        } else if let Some(rest) = line.strip_prefix("physical id") {
            current_phys = value_of(rest);
            phys.insert(current_phys.clone());
        } else if let Some(rest) = line.strip_prefix("core id") {
            cores.insert((current_phys.clone(), value_of(rest)));
        } else if let Some(rest) = line.strip_prefix("flags") {
            for flag in value_of(rest).split_whitespace() {
                flags.insert(flag.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("microcode")
            && info.microcode.is_empty()
        {
            info.microcode = value_of(rest);
        } else if let Some(rest) = line.strip_prefix("stepping")
            && info.stepping.is_empty()
        {
            info.stepping = value_of(rest);
        }
    }

    info.sockets = phys.len();
    info.cores = cores.len().max(1);
    let mut features: Vec<String> = flags.into_iter().collect();
    features.sort();
    info.features = features;
    info
}

fn value_of(rest: &str) -> String {
    match rest.split_once(':') {
        Some((_, v)) => v.trim().to_string(),
        None => String::new(),
    }
}

/// Reads the sysfs cache layout for `cpu0` under the given device root.
pub fn cache_layout(root: &Path) -> Vec<CacheLevel> {
    let base = root.join("cpu0").join("cache");
    let Ok(entries) = std::fs::read_dir(&base) else {
        return Vec::new();
    };
    let mut dirs: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    dirs.sort();
    let mut caches = Vec::new();
    for dir in dirs {
        let level = std::fs::read_to_string(dir.join("level"))
            .ok()
            .and_then(|s| s.trim().parse::<u8>().ok());
        let kind = std::fs::read_to_string(dir.join("type"))
            .ok()
            .map(|s| s.trim().to_string());
        let size = std::fs::read_to_string(dir.join("size"))
            .ok()
            .and_then(|s| parse_size_kb(&s));
        if let (Some(level), Some(kind), Some(size_kb)) = (level, kind, size) {
            caches.push(CacheLevel {
                level,
                kind,
                size_kb,
            });
        }
    }
    caches
}

/// Parses sysfs cache sizes such as `32K`, `3M` or `512K` into KiB.
pub fn parse_size_kb(s: &str) -> Option<u64> {
    let s = s.trim();
    let (num, mult) = match s.chars().last() {
        Some('K' | 'k') => (&s[..s.len() - 1], 1u64),
        Some('M' | 'm') => (&s[..s.len() - 1], 1024),
        Some('G' | 'g') => (&s[..s.len() - 1], 1024 * 1024),
        _ => (s, 1),
    };
    num.trim().parse::<u64>().ok().map(|n| n * mult)
}

/// Maps raw CPU flags to short readable names; unknown flags are skipped.
pub fn feature_summary(features: &[String]) -> Vec<String> {
    const KNOWN: [(&str, &str); 18] = [
        ("avx512f", "AVX-512 (F)"),
        ("avx512vnni", "AVX-512 VNNI"),
        ("avx2", "AVX2"),
        ("avx", "AVX"),
        ("fma3", "FMA3"),
        ("sse4_2", "SSE4.2"),
        ("sse4_1", "SSE4.1"),
        ("sse2", "SSE2"),
        ("aes", "AES-NI"),
        ("sha_ni", "SHA-NI"),
        ("bmi2", "BMI2"),
        ("bmi1", "BMI1"),
        ("vmx", "VT-x"),
        ("svm", "AMD-V"),
        ("tsx", "TSX"),
        ("erms", "ERMS"),
        ("rdrand", "RDRAND"),
        ("gfni", "GFNI"),
    ];
    features
        .iter()
        .filter_map(|f| {
            KNOWN
                .iter()
                .find(|(k, _)| *k == f.as_str())
                .map(|(_, n)| n.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROC_CPUINFO: &str = "\
processor\t: 0
vendor_id\t: GenuineIntel
model name\t: Intel(R) Core(TM) i3-4005U CPU @ 1.70GHz
physical id\t: 0
core id\t\t: 0
microcode\t: 0x26
stepping\t: 7
flags\t\t: fpu vme avx2 sse4_2 aes vmx rdrand
processor\t: 1
model name\t: Intel(R) Core(TM) i3-4005U CPU @ 1.70GHz
physical id\t: 0
core id\t\t: 0
microcode\t: 0x26
stepping\t: 7
flags\t\t: fpu avx2 sse4_2 aes vmx rdrand
processor\t: 2
model name\t: Intel(R) Core(TM) i3-4005U CPU @ 1.70GHz
physical id\t: 0
core id\t\t: 1
microcode\t: 0x26
stepping\t: 7
flags\t\t: fpu avx2 sse4_2 aes vmx rdrand
processor\t: 3
model name\t: Intel(R) Core(TM) i3-4005U CPU @ 1.70GHz
physical id\t: 0
core id\t\t: 1
microcode\t: 0x26
stepping\t: 7
flags\t\t: fpu avx2 sse4_2 aes vmx rdrand
";

    #[test]
    fn cpuinfo_counts_cores_threads_and_sockets() {
        let info = parse_cpuinfo(PROC_CPUINFO);
        assert_eq!(info.threads, 4);
        assert_eq!(info.cores, 2);
        assert_eq!(info.sockets, 1);
        assert!(info.model_name.contains("i3-4005U"));
        assert_eq!(info.microcode, "0x26");
        assert_eq!(info.stepping, "7");
    }

    #[test]
    fn cpuinfo_aggregates_unique_flags() {
        let info = parse_cpuinfo(PROC_CPUINFO);
        assert!(info.features.contains(&"avx2".to_string()));
        assert!(info.features.contains(&"aes".to_string()));
    }

    #[test]
    fn parse_size_kb_handles_suffixes() {
        assert_eq!(parse_size_kb("32K"), Some(32));
        assert_eq!(parse_size_kb("3M"), Some(3072));
        assert_eq!(parse_size_kb(" 512K "), Some(512));
        assert_eq!(parse_size_kb("junk"), None);
    }

    #[test]
    fn feature_summary_maps_known_flags() {
        let features = vec![
            "avx2".to_string(),
            "sse4_2".to_string(),
            "weird".to_string(),
        ];
        let summary = feature_summary(&features);
        assert_eq!(summary, vec!["AVX2", "SSE4.2"]);
    }
}
