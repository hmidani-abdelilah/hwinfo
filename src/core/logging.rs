use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

const RING_CAPACITY: usize = 500;
const CHANNEL_CAPACITY: usize = 256;

struct Logger {
    tx: mpsc::SyncSender<String>,
    lines: Arc<Mutex<VecDeque<String>>>,
    level: AtomicU8,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

fn current_timestamp() -> String {
    use chrono::Local;
    Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}

/// Initializes the global logger. `file_path` is where lines are appended.
/// Returns `Err` if the file cannot be opened.
pub fn init(file_path: &Path) -> std::io::Result<()> {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(file_path)?;
    let (tx, rx) = mpsc::sync_channel::<String>(CHANNEL_CAPACITY);
    let lines: Arc<Mutex<VecDeque<String>>> =
        Arc::new(Mutex::new(VecDeque::with_capacity(RING_CAPACITY)));
    let lines_writer = Arc::clone(&lines);
    let mut writer = std::io::BufWriter::new(file);
    std::thread::Builder::new()
        .name("hwinfo-log".into())
        .spawn(move || {
            while let Ok(line) = rx.recv() {
                if let Err(err) = writeln!(writer, "{line}") {
                    eprintln!("hwinfo: log write failed: {err}");
                    continue;
                }
                let _ = writer.flush();
                let mut guard = lines_writer.lock().unwrap();
                if guard.len() >= RING_CAPACITY {
                    guard.pop_front();
                }
                guard.push_back(line);
            }
            let _ = writer.flush();
        })
        .expect("failed to spawn logger thread");

    LOGGER
        .set(Logger {
            tx,
            lines,
            level: AtomicU8::new(Level::Info as u8),
        })
        .map_err(|_| std::io::Error::other("logger already initialized"))
}

/// Replaces the global logger (e.g. to point at a fresh file in tests).
pub fn reset(file_path: &Path) -> std::io::Result<()> {
    let _ = LOGGER.get();
    let file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(file_path)?;
    let (tx, rx) = mpsc::sync_channel::<String>(CHANNEL_CAPACITY);
    let lines: Arc<Mutex<VecDeque<String>>> =
        Arc::new(Mutex::new(VecDeque::with_capacity(RING_CAPACITY)));
    let lines_writer = Arc::clone(&lines);
    let mut writer = std::io::BufWriter::new(file);
    std::thread::Builder::new()
        .name("hwinfo-log".into())
        .spawn(move || {
            while let Ok(line) = rx.recv() {
                if let Err(err) = writeln!(writer, "{line}") {
                    eprintln!("hwinfo: log write failed: {err}");
                    continue;
                }
                let _ = writer.flush();
                let mut guard = lines_writer.lock().unwrap();
                if guard.len() >= RING_CAPACITY {
                    guard.pop_front();
                }
                guard.push_back(line);
            }
            let _ = writer.flush();
        })
        .expect("failed to spawn logger thread");

    let _ = LOGGER.set(Logger {
        tx,
        lines,
        level: AtomicU8::new(Level::Info as u8),
    });
    Ok(())
}

/// Controls the minimum level that gets emitted. Lower than `Level::Debug`
/// (i.e. 0) disables everything except the default `Info` filter.
pub fn set_level(level: Level) {
    if let Some(logger) = LOGGER.get() {
        logger.level.store(level as u8, Ordering::Relaxed);
    }
}

pub(crate) fn emit(level: Level, args: std::fmt::Arguments<'_>) {
    let Some(logger) = LOGGER.get() else { return };
    if (level as u8) < logger.level.load(Ordering::Relaxed) {
        return;
    }
    let line = format!("[{}] [{}] {}", current_timestamp(), level.as_str(), args);
    let _ = logger.tx.try_send(line);
}

pub fn error(msg: impl AsRef<str>) {
    emit(Level::Error, format_args!("{}", msg.as_ref()));
}
pub fn warn(msg: impl AsRef<str>) {
    emit(Level::Warn, format_args!("{}", msg.as_ref()));
}
pub fn info(msg: impl AsRef<str>) {
    emit(Level::Info, format_args!("{}", msg.as_ref()));
}
pub fn debug(msg: impl AsRef<str>) {
    emit(Level::Debug, format_args!("{}", msg.as_ref()));
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => { $crate::core::logging::emit($crate::core::logging::Level::Error, format_args!($($arg)*)) };
}
#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => { $crate::core::logging::emit($crate::core::logging::Level::Warn, format_args!($($arg)*)) };
}
#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => { $crate::core::logging::emit($crate::core::logging::Level::Info, format_args!($($arg)*)) };
}
#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => { $crate::core::logging::emit($crate::core::logging::Level::Debug, format_args!($($arg)*)) };
}

/// Returns a copy of the most recent log lines (ring buffer).
pub fn recent_lines() -> Vec<String> {
    match LOGGER.get() {
        Some(logger) => logger.lines.lock().unwrap().iter().cloned().collect(),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_logs_ring_and_level_filtering() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.log");
        reset(&path).unwrap();
        set_level(Level::Debug);
        crate::log_info!("hello {}", 42);
        crate::log_error!("boom");
        std::thread::sleep(std::time::Duration::from_millis(100));
        let lines = recent_lines();
        assert!(
            lines.iter().any(|l| l.contains("hello 42")),
            "missing info line"
        );
        assert!(
            lines.iter().any(|l| l.contains("boom")),
            "missing error line"
        );
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("hello 42"));

        set_level(Level::Warn);
        crate::log_info!("should not appear");
        crate::log_error!("should appear");
        std::thread::sleep(std::time::Duration::from_millis(100));
        let lines = recent_lines();
        assert!(lines.iter().all(|l| !l.contains("should not appear")));
        assert!(lines.iter().any(|l| l.contains("should appear")));
    }
}
