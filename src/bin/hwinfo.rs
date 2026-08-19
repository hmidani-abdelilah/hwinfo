use std::env;
use std::path::PathBuf;
use std::time::Duration;

use hwinfo::core::collector::Collector;
use hwinfo::core::logging::{self, Level};
use hwinfo::core::model::DeviceInfo;
use hwinfo::platform::DefaultCollector;

fn print_summary(info: &DeviceInfo) {
    for section in &info.sections {
        println!("[{}]", section.category.as_str());
        for entry in &section.entries {
            println!("  {:28} {}", entry.label, entry.value);
        }
        println!();
    }
}

fn print_sensors(sample: &hwinfo::core::model::Sample) {
    use hwinfo::core::model::SensorKind;

    let mut rows: Vec<_> = sample.sensors.iter().collect();
    rows.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.cmp(&b.name)));

    let header = format!("{:<4} {:<34} {:>12} {:>8}", "Kind", "Sensor", "Value", "Unit");
    println!("\x1b[1m{header}\x1b[0m");
    println!("{}", "-".repeat(header.len()));

    let mut last_kind: Option<SensorKind> = None;
    for sensor in &rows {
        if last_kind.as_ref() != Some(&sensor.kind) {
            if last_kind.is_some() {
                println!();
            }
            last_kind = Some(sensor.kind);
        }
        let kind_tag = match sensor.kind {
            SensorKind::Temperature => "TEMP",
            SensorKind::Fan => "FAN ",
            SensorKind::Voltage => "VOLT",
            SensorKind::Load => "LOAD",
            SensorKind::Frequency => "FREQ",
            SensorKind::Power => "POWR",
            SensorKind::Current => "CURR",
        };
        println!(
            "{kind_tag} {:<34} {:>12.2} {:>8}",
            sensor.name, sensor.value, sensor.unit
        );
    }
    println!();
}

fn append_csv_sample(path: &str, sample: &hwinfo::core::model::Sample) {
    use std::io::Write;
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    else {
        return;
    };
    for sensor in &sample.sensors {
        let _ = writeln!(
            file,
            "{},{},{},{:.2},{}",
            sample.timestamp_ms,
            sensor.name,
            sensor.kind.as_str(),
            sensor.value,
            sensor.unit
        );
    }
}

fn print_bench(result: &hwinfo::benchmark::bench::BenchResult) {
    println!("[Benchmarks]  ({:.1}s)", result.elapsed_ms as f64 / 1000.0);
    println!(
        "  {:<28} {:>12.2} MOps/s",
        "CPU single-thread", result.cpu_single_mops
    );
    println!(
        "  {:<28} {:>12.2} MOps/s",
        "CPU multi-thread", result.cpu_multi_mops
    );
    println!(
        "  {:<28} {:>12.2} MiB/s",
        "Memory read", result.mem_read_mbs
    );
    println!(
        "  {:<28} {:>12.2} MiB/s",
        "Memory write", result.mem_write_mbs
    );
    println!(
        "  {:<28} {:>12.2} MiB/s",
        "Disk write", result.disk_write_mbs
    );
    println!("  {:<28} {:>12.2} MiB/s", "Disk read", result.disk_read_mbs);
}

fn usage(program: &str) -> String {
    format!(
        "hwinfo - cross-platform hardware information and monitoring\n\n\
         Usage: {program} [options]\n\n\
         Options:\n\
         \x20 -V, --version         show version\n\
         \x20 --monitor [count]     stream sensor readings every interval\n\
         \x20 --interval-ms <n>     sampling interval in ms (default 1000)\n\
         \x20 --export <fmt> [path] write a report: txt | json | html | csv | xml (default path hwinfo_report.<fmt>)\n\
         \x20 --log-csv <path>     append sensor readings to a CSV file during monitoring\n\
         \x20 --email               send the text report via SMTP (see README; needs --features smtp)\n\
         \x20 --bench               run CPU/memory/disk benchmarks\n\
         \x20 --log-level <lvl>     debug | info | warn | error (default info)\n\
         \x20 -h, --help            show this help\n\n\
         Without options a static hardware summary plus the latest sensor sample is printed."
    )
}

fn parse_log_level(s: &str) -> Result<Level, String> {
    match s {
        "debug" => Ok(Level::Debug),
        "info" => Ok(Level::Info),
        "warn" => Ok(Level::Warn),
        "error" => Ok(Level::Error),
        other => Err(format!("unknown log level '{other}'")),
    }
}

#[cfg(feature = "smtp")]
fn send_email_report(content: &str) -> Result<(), String> {
    let config = hwinfo::core::email::SmtpConfig::from_env()?;
    let subject = format!(
        "hwinfo report {}",
        chrono::Local::now().format("%Y-%m-%d %H:%M")
    );
    hwinfo::core::email::send_report_email(&config, &subject, content)
}

#[cfg(not(feature = "smtp"))]
fn send_email_report(_content: &str) -> Result<(), String> {
    Err("email support not compiled in; rebuild with --features smtp".into())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let program = args.first().map(|s| s.as_str()).unwrap_or("hwinfo");
    let mut monitor: Option<Option<u64>> = None;
    let mut interval_ms: u64 = 1000;
    let mut export: Option<(String, Option<String>)> = None;
    let mut bench = false;
    let mut email = false;
    let mut log_level = Level::Info;
    let mut log_csv: Option<String> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{}", usage(program));
                return Ok(());
            }
            "-V" | "--version" => {
                println!("hwinfo {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--monitor" => {
                monitor = Some(
                    if i + 1 < args.len() && args[i + 1].parse::<u64>().is_ok() {
                        i += 1;
                        args[i].parse().ok()
                    } else {
                        None
                    },
                );
            }
            "--interval-ms" => {
                i += 1;
                interval_ms = args
                    .get(i)
                    .ok_or("--interval-ms requires a value")?
                    .parse()
                    .map_err(|_| "invalid interval-ms value")?;
                if interval_ms == 0 {
                    interval_ms = 1000;
                }
            }
            "--export" => {
                i += 1;
                let fmt = args
                    .get(i)
                    .ok_or("--export requires a format: txt | json | html")?
                    .clone();
                if !matches!(fmt.as_str(), "txt" | "json" | "html" | "csv" | "xml") {
                    return Err(format!("unknown export format '{fmt}'"));
                }
                let path = if i + 1 < args.len() && !args[i + 1].starts_with('-') {
                    i += 1;
                    Some(args[i].clone())
                } else {
                    None
                };
                export = Some((fmt, path));
            }
            "--bench" => bench = true,
            "--email" => email = true,
            "--log-csv" => {
                i += 1;
                log_csv = Some(args.get(i).ok_or("--log-csv requires a file path")?.clone());
            }
            "--log-level" => {
                i += 1;
                log_level = parse_log_level(args.get(i).ok_or("--log-level requires a value")?)?;
            }
            other => return Err(format!("unknown argument '{other}'\n\n{}", usage(program))),
        }
        i += 1;
    }

    if let Err(e) = logging::init(&PathBuf::from("hwinfo.log")) {
        eprintln!("warning: could not open log file: {e}");
    }
    logging::set_level(log_level);

    let mut collector = DefaultCollector::new();
    let mut sample = collector.refresh();

    if let Some((fmt, path)) = export {
        let default_path = format!("hwinfo_report.{fmt}");
        let path = path.unwrap_or(default_path);
        let content = match fmt.as_str() {
            "json" => hwinfo::export::report::to_json(collector.summary(), &sample)
                .map_err(|e| e.to_string())?,
            "html" => hwinfo::export::report::to_html(collector.summary(), &sample),
            "csv" => hwinfo::export::report::to_csv(collector.summary(), &sample),
            "xml" => hwinfo::export::report::to_xml(collector.summary(), &sample),
            _ => hwinfo::export::report::to_txt(collector.summary(), &sample),
        };
        std::fs::write(&path, content).map_err(|e| format!("cannot write {path}: {e}"))?;
        println!("report written to {path}");
        if email {
            let content = hwinfo::export::report::to_txt(collector.summary(), &sample);
            send_email_report(&content)?;
            println!("report emailed");
        }
        return Ok(());
    }

    if email {
        let content = hwinfo::export::report::to_txt(collector.summary(), &sample);
        send_email_report(&content)?;
        println!("report emailed");
        return Ok(());
    }

    if bench {
        print_bench(&hwinfo::benchmark::bench::run(1000, |p| {
            logging::info(format!("bench {}: {}", p.step, p.detail));
        }));
        return Ok(());
    }

    print_summary(collector.summary());
    print_sensors(&sample);

    if let Some(count) = monitor {
        let count = count.unwrap_or(u64::MAX);
        let interval = Duration::from_millis(interval_ms);
        let mut emitted = 0u64;
        let mut csv_writer_started = false;
        while emitted < count {
            std::thread::sleep(interval);
            sample = collector.refresh();
            print_sensors(&sample);
            if let Some(ref csv_path) = log_csv {
                if !csv_writer_started {
                    let header = "timestamp_ms,sensor,kind,value,unit\n";
                    let _ = std::fs::write(csv_path, header);
                    csv_writer_started = true;
                }
                append_csv_sample(csv_path, &sample);
            }
            for alert in
                hwinfo::core::alerts::evaluate(&hwinfo::core::alerts::default_rules(), &sample)
            {
                eprintln!("ALERT: {}", alert.message);
            }
            emitted += 1;
        }
    } else if let Some(ref csv_path) = log_csv {
        let header = "timestamp_ms,sensor,kind,value,unit\n";
        let _ = std::fs::write(csv_path, header);
        append_csv_sample(csv_path, &sample);
        println!("sensor data written to {csv_path}");
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
