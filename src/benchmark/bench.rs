use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use rayon::prelude::*;

#[derive(Debug, Clone, Default)]
pub struct BenchResult {
    pub cpu_single_mops: f64,
    pub cpu_multi_mops: f64,
    pub mem_read_mbs: f64,
    pub mem_write_mbs: f64,
    pub disk_write_mbs: f64,
    pub disk_read_mbs: f64,
    pub elapsed_ms: u128,
}

/// Progress message sent over the channel while a benchmark runs.
#[derive(Debug, Clone)]
pub struct BenchProgress {
    pub step: &'static str,
    pub detail: String,
    pub fraction: f32,
}

/// Events emitted on the async channel: progress updates, then a final result.
#[derive(Debug, Clone)]
pub enum BenchEvent {
    Progress(BenchProgress),
    Done(BenchResult),
}

const MEM_BUFFER_MB: usize = 128;

fn cpu_work() -> u64 {
    let mut x: f64 = 1.0;
    let mut count = 0u64;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(700) {
        for _ in 0..2048 {
            x = (x * 1.0001 + 0.5).sqrt().sin() * 0.999;
        }
        count += 2048;
    }
    std::hint::black_box(x);
    count
}

fn mem_read(buf: &[u8]) -> u64 {
    let start = Instant::now();
    let mut passes = 0u64;
    while start.elapsed() < Duration::from_millis(700) {
        let sum: u64 = buf.iter().map(|&b| b as u64).sum();
        std::hint::black_box(sum);
        passes += 1;
    }
    passes * buf.len() as u64
}

fn mem_write(buf: &mut [u8]) -> u64 {
    let start = Instant::now();
    let mut passes = 0u64;
    while start.elapsed() < Duration::from_millis(700) {
        for b in buf.iter_mut() {
            *b = b.wrapping_add(1);
        }
        passes += 1;
    }
    passes * buf.len() as u64
}

/// Runs all benchmarks. `progress` is invoked with step info; results are
/// computed with wall-clock timing. `duration_ms` controls the per-phase
/// sampling window (kept tiny in tests).
pub fn run<F: FnMut(BenchProgress)>(duration_ms: u64, mut progress: F) -> BenchResult {
    let overall = Instant::now();

    progress(BenchProgress {
        step: "cpu-single",
        detail: "single-thread math".into(),
        fraction: 0.1,
    });
    let start = Instant::now();
    let ops = cpu_work();
    let single_mops = ops as f64 / start.elapsed().as_secs_f64() / 1e6;

    progress(BenchProgress {
        step: "cpu-multi",
        detail: "multi-thread math".into(),
        fraction: 0.3,
    });
    let start = Instant::now();
    let total_ops = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(8);
    let ops_multi = (0..total_ops)
        .into_par_iter()
        .map(|_| cpu_work())
        .sum::<u64>();
    let multi_mops = ops_multi as f64 / start.elapsed().as_secs_f64() / 1e6;

    progress(BenchProgress {
        step: "mem-read",
        detail: "read bandwidth".into(),
        fraction: 0.5,
    });
    let buffer = vec![0u8; MEM_BUFFER_MB * 1024 * 1024];
    let start = Instant::now();
    let bytes = mem_read(&buffer);
    let mem_read_mbs = bytes as f64 / 1024.0 / 1024.0 / start.elapsed().as_secs_f64();

    progress(BenchProgress {
        step: "mem-write",
        detail: "write bandwidth".into(),
        fraction: 0.6,
    });
    let mut buffer = buffer;
    let start = Instant::now();
    let bytes = mem_write(&mut buffer);
    let mem_write_mbs = bytes as f64 / 1024.0 / 1024.0 / start.elapsed().as_secs_f64();

    progress(BenchProgress {
        step: "disk-write",
        detail: "sequential write".into(),
        fraction: 0.8,
    });
    let tmp = unique_temp_path();
    let chunk = vec![0xABu8; 1024 * 1024];
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)
        .expect("failed to create bench temp file");
    let start = Instant::now();
    let mut written = 0u64;
    while start.elapsed() < Duration::from_millis(duration_ms.max(300)) {
        file.write_all(&chunk).expect("bench write failed");
        written += chunk.len() as u64;
    }
    file.flush().ok();
    let disk_write_mbs = written as f64 / 1024.0 / 1024.0 / start.elapsed().as_secs_f64();

    progress(BenchProgress {
        step: "disk-read",
        detail: "sequential read".into(),
        fraction: 0.9,
    });
    file.seek(SeekFrom::Start(0)).expect("seek failed");
    let start = Instant::now();
    let mut read = 0u64;
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf).expect("bench read failed");
        if n == 0 {
            break;
        }
        read += n as u64;
    }
    let disk_read_mbs = read as f64 / 1024.0 / 1024.0 / start.elapsed().as_secs_f64();
    let _ = std::fs::remove_file(&tmp);

    progress(BenchProgress {
        step: "done",
        detail: String::new(),
        fraction: 1.0,
    });

    BenchResult {
        cpu_single_mops: single_mops,
        cpu_multi_mops: multi_mops,
        mem_read_mbs,
        mem_write_mbs,
        disk_write_mbs,
        disk_read_mbs,
        elapsed_ms: overall.elapsed().as_millis(),
    }
}

pub fn run_async(tx: Sender<BenchEvent>, duration_ms: u64) -> BenchResult {
    run(duration_ms, |p| {
        let _ = tx.send(BenchEvent::Progress(p));
    })
}

fn unique_temp_path() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!(
        "hwinfo_bench_{}_{}_{}.tmp",
        std::process::id(),
        nanos,
        n
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_completes_with_positive_values() {
        let result = run(30, |_| {});
        assert!(result.cpu_single_mops > 0.0);
        assert!(result.cpu_multi_mops > 0.0);
        assert!(result.mem_read_mbs > 0.0);
        assert!(result.mem_write_mbs > 0.0);
        assert!(result.disk_write_mbs > 0.0);
        assert!(result.disk_read_mbs > 0.0);
        assert!(result.elapsed_ms > 0);
    }

    #[test]
    fn bench_reports_all_progress_steps() {
        let steps = std::sync::Mutex::new(Vec::new());
        run(10, |p| steps.lock().unwrap().push(p.step));
        let steps = steps.lock().unwrap();
        assert!(steps.contains(&"cpu-single"));
        assert!(steps.contains(&"disk-read"));
        assert!(steps.contains(&"done"));
    }
}
