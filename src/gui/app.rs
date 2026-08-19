use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use eframe::egui;

use crate::benchmark::bench::{self, BenchEvent, BenchResult};
use crate::core::collector::Collector;
use crate::core::logging;
use crate::core::model::{DeviceInfo, Sample, SensorKind, SensorTrack};
use crate::platform::DefaultCollector;

enum WorkerEvent {
    Tick(Sample),
}

struct SensorWorker {
    rx: Receiver<WorkerEvent>,
    _handle: std::thread::JoinHandle<()>,
}

impl SensorWorker {
    fn start(collector: DefaultCollector, interval: Duration) -> Self {
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("hwinfo-sensor".into())
            .spawn(move || {
                let mut collector = collector;
                loop {
                    std::thread::sleep(interval);
                    let sample = collector.refresh();
                    if tx.send(WorkerEvent::Tick(sample)).is_err() {
                        break;
                    }
                }
            })
            .expect("failed to spawn sensor worker thread");
        SensorWorker {
            rx,
            _handle: handle,
        }
    }

    fn try_recv(&self) -> Option<Sample> {
        let mut latest = None;
        while let Ok(WorkerEvent::Tick(sample)) = self.rx.try_recv() {
            latest = Some(sample);
        }
        latest
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Summary,
    Sensors,
    Bench,
    Log,
}

struct BenchState {
    rx: Option<Receiver<BenchEvent>>,
    result: Option<BenchResult>,
    progress: f32,
}

impl BenchState {
    fn idle() -> Self {
        BenchState {
            rx: None,
            result: None,
            progress: 0.0,
        }
    }

    fn start(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.result = None;
        self.progress = 0.0;
        std::thread::Builder::new()
            .name("hwinfo-bench".into())
            .spawn(move || {
                let result = bench::run_async(tx.clone(), 1000);
                let _ = tx.send(BenchEvent::Done(result));
            })
            .expect("failed to spawn bench thread");
    }

    fn drain(&mut self) {
        let mut done = false;
        if let Some(rx) = &self.rx {
            loop {
                match rx.recv_timeout(Duration::ZERO) {
                    Ok(BenchEvent::Progress(p)) => {
                        self.progress = p.fraction;
                        logging::info(format!("bench {}: {}", p.step, p.detail));
                    }
                    Ok(BenchEvent::Done(r)) => {
                        self.result = Some(r);
                        done = true;
                        logging::info("benchmarks finished");
                        break;
                    }
                    Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
                }
            }
        }
        if done {
            self.rx = None;
        }
    }
}

pub struct HwApp {
    summary: DeviceInfo,
    tracks: HashMap<String, SensorTrack>,
    tab: Tab,
    last_sample: Sample,
    bench: BenchState,
    alerts: Vec<crate::core::alerts::AlertEvent>,
    worker: SensorWorker,
}

impl HwApp {
    pub fn new(interval: Duration) -> Self {
        let mut collector = DefaultCollector::new();
        let summary = collector.summary().clone();
        let worker = SensorWorker::start(collector, interval);
        let sample = Sample {
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            sensors: Vec::new(),
        };
        let tracks = build_tracks(&sample);
        HwApp {
            summary,
            tracks,
            tab: Tab::Summary,
            last_sample: sample,
            bench: BenchState::idle(),
            alerts: Vec::new(),
            worker,
        }
    }

    fn tick(&mut self, sample: Sample) {
        for reading in &sample.sensors {
            let key = sensor_key(reading.kind, &reading.name);
            let track = self.tracks.entry(key).or_insert_with(|| {
                SensorTrack::new(reading.name.clone(), reading.kind, reading.unit.clone())
            });
            track.push(reading.value);
        }
        self.alerts = crate::core::alerts::evaluate(&crate::core::alerts::default_rules(), &sample);
        for alert in &self.alerts {
            crate::log_error!("{}", alert.message);
        }
        self.last_sample = sample;
    }

    fn export(&mut self, ext: &str) {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let path = format!("hwinfo_report_{stamp}.{ext}");
        let result = match ext {
            "json" => crate::export::report::to_json(&self.summary, &self.last_sample)
                .map_err(|e| e.to_string()),
            "html" => Ok(crate::export::report::to_html(&self.summary, &self.last_sample)),
            "csv" => Ok(crate::export::report::to_csv(&self.summary, &self.last_sample)),
            "xml" => Ok(crate::export::report::to_xml(&self.summary, &self.last_sample)),
            _ => Ok(crate::export::report::to_txt(&self.summary, &self.last_sample)),
        };
        match result.and_then(|content| std::fs::write(&path, content).map_err(|e| e.to_string())) {
            Ok(()) => logging::info(format!("report written to {path}")),
            Err(e) => logging::error(format!("export failed: {e}")),
        }
    }

    #[cfg(feature = "smtp")]
    fn email_report(&mut self) {
        match crate::core::email::SmtpConfig::from_env() {
            Ok(config) => {
                let body = crate::export::report::to_txt(&self.summary, &self.last_sample);
                let subject = format!(
                    "hwinfo report {}",
                    chrono::Local::now().format("%Y-%m-%d %H:%M")
                );
                match crate::core::email::send_report_email(&config, &subject, &body) {
                    Ok(()) => logging::info("report emailed"),
                    Err(e) => logging::error(format!("email failed: {e}")),
                }
            }
            Err(e) => logging::error(format!("email not configured: {e}")),
        }
    }
}

fn sensor_key(kind: crate::core::model::SensorKind, name: &str) -> String {
    format!("{:?}|{}", kind, name)
}

/// Returns a color for a sensor value based on kind and magnitude.
fn sensor_value_color(kind: SensorKind, value: f32) -> egui::Color32 {
    match kind {
        SensorKind::Temperature if value <= 60.0 => egui::Color32::from_rgb(46, 160, 67),
        SensorKind::Temperature if value <= 80.0 => egui::Color32::from_rgb(220, 150, 40),
        SensorKind::Temperature => egui::Color32::from_rgb(220, 60, 60),
        SensorKind::Voltage if (0.4..=5.0).contains(&value) => egui::Color32::from_rgb(46, 160, 67),
        SensorKind::Voltage => egui::Color32::from_rgb(220, 60, 60),
        SensorKind::Load if value <= 70.0 => egui::Color32::from_rgb(46, 160, 67),
        SensorKind::Load if value <= 90.0 => egui::Color32::from_rgb(220, 150, 40),
        SensorKind::Load => egui::Color32::from_rgb(220, 60, 60),
        _ => egui::Color32::from_rgb(200, 200, 200),
    }
}

/// Category-specific header colors.
fn category_color(cat: crate::core::model::Category) -> egui::Color32 {
    use crate::core::model::Category;
    match cat {
        Category::System => egui::Color32::from_rgb(180, 180, 180),
        Category::Cpu => egui::Color32::from_rgb(220, 150, 40),
        Category::Memory => egui::Color32::from_rgb(66, 133, 244),
        Category::Storage => egui::Color32::from_rgb(46, 160, 67),
        Category::Gpu => egui::Color32::from_rgb(160, 100, 220),
        Category::Network => egui::Color32::from_rgb(50, 180, 200),
        Category::Devices => egui::Color32::from_rgb(220, 200, 60),
        Category::Motherboard => egui::Color32::from_rgb(150, 150, 150),
        Category::Sound => egui::Color32::from_rgb(200, 120, 80),
    }
}

fn build_tracks(sample: &Sample) -> HashMap<String, SensorTrack> {
    let mut tracks = HashMap::new();
    for reading in &sample.sensors {
        let key = sensor_key(reading.kind, &reading.name);
        let track = tracks.entry(key).or_insert_with(|| {
            SensorTrack::new(reading.name.clone(), reading.kind, reading.unit.clone())
        });
        track.push(reading.value);
    }
    tracks
}

impl eframe::App for HwApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.bench.drain();
        if let Some(sample) = self.worker.try_recv() {
            self.tick(sample);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::Panel::top("top").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("hwinfo");
                    ui.separator();
                    ui.selectable_value(&mut self.tab, Tab::Summary, "Summary");
                    ui.selectable_value(&mut self.tab, Tab::Sensors, "Sensors");
                    ui.selectable_value(&mut self.tab, Tab::Bench, "Benchmarks");
                    ui.selectable_value(&mut self.tab, Tab::Log, "Log");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !self.alerts.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(220, 60, 60),
                                format!("{} ALERT", self.alerts.len()),
                            );
                            ui.separator();
                        }
                        if ui.button("Export XML").clicked() {
                            self.export("xml");
                        }
                        if ui.button("Export CSV").clicked() {
                            self.export("csv");
                        }
                        if ui.button("Export HTML").clicked() {
                            self.export("html");
                        }
                        if ui.button("Export JSON").clicked() {
                            self.export("json");
                        }
                        if ui.button("Export TXT").clicked() {
                            self.export("txt");
                        }
                        #[cfg(feature = "smtp")]
                        if ui.button("Email report").clicked() {
                            self.email_report();
                        }
                    });
                });
                draw_overview_bar(ui, &self.summary);
            });
            match self.tab {
                Tab::Summary => draw_summary(ui, &self.summary),
                Tab::Sensors => draw_sensors(ui, &self.tracks),
                Tab::Bench => draw_bench(ui, &mut self.bench),
                Tab::Log => draw_log(ui),
            }
        });
    }
}

fn draw_overview_bar(ui: &mut egui::Ui, info: &DeviceInfo) {
    let mut hostname = String::new();
    let mut os = String::new();
    let mut uptime = String::new();
    for section in &info.sections {
        for entry in &section.entries {
            match entry.label.as_str() {
                "Hostname" => hostname = entry.value.clone(),
                "OS" => os = entry.value.clone(),
                "Uptime" => uptime = entry.value.clone(),
                _ => {}
            }
        }
    }
    if hostname.is_empty() && os.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        if !hostname.is_empty() {
            ui.label(
                egui::RichText::new(&hostname)
                    .strong()
                    .color(egui::Color32::from_rgb(200, 200, 200)),
            );
            ui.separator();
        }
        if !os.is_empty() {
            ui.label(egui::RichText::new(&os).color(egui::Color32::from_rgb(160, 160, 160)));
            ui.separator();
        }
        if !uptime.is_empty() {
            ui.label(
                egui::RichText::new(format!("Up {uptime}"))
                    .color(egui::Color32::from_rgb(160, 160, 160)),
            );
        }
    });
    ui.separator();
}

fn draw_summary(ui: &mut egui::Ui, info: &DeviceInfo) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for section in &info.sections {
                let color = category_color(section.category);
                let header = egui::RichText::new(section.category.as_str())
                    .strong()
                    .color(color);
                egui::CollapsingHeader::new(header)
                    .default_open(true)
                    .show(ui, |ui| {
                        egui::Grid::new(format!("{}_grid", section.category.as_str()))
                            .striped(true)
                            .show(ui, |ui| {
                                for entry in &section.entries {
                                    ui.label(&entry.label);
                                    ui.monospace(&entry.value);
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(4.0);
            }
        });
}

fn draw_sensors(ui: &mut egui::Ui, tracks: &HashMap<String, SensorTrack>) {
    let mut ordered: Vec<&SensorTrack> = tracks.values().collect();
    ordered.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.cmp(&b.name)));
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("sensors").striped(true).show(ui, |ui| {
                ui.strong("Sensor");
                ui.strong("Current");
                ui.strong("Min");
                ui.strong("Max");
                ui.strong("Average");
                ui.strong("Unit");
                ui.strong("History");
                ui.end_row();
                for track in ordered {
                    ui.label(&track.name);
                    let color = sensor_value_color(track.kind, track.last);
                    ui.colored_label(color, format!("{:.2}", track.last));
                    ui.monospace(if track.min == f32::MAX {
                        "-".into()
                    } else {
                        format!("{:.2}", track.min)
                    });
                    ui.monospace(if track.max == f32::MIN {
                        "-".into()
                    } else {
                        format!("{:.2}", track.max)
                    });
                    ui.monospace(if track.count == 0 {
                        "-".into()
                    } else {
                        format!("{:.2}", track.average())
                    });
                    ui.label(&track.unit);
                    sparkline(ui, track.kind, &track.history);
                    ui.end_row();
                }
            });
        });
}

fn sparkline(
    ui: &mut egui::Ui,
    kind: crate::core::model::SensorKind,
    history: &std::collections::VecDeque<f32>,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(90.0, 24.0), egui::Sense::hover());
    if history.len() < 2 {
        return;
    }
    let (lo, hi) = history
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let range = (hi - lo).max(1e-6);
    let painter = ui.painter();
    let n = history.len() as f32;
    let mut points: Vec<egui::Pos2> = Vec::with_capacity(history.len());
    for (i, &v) in history.iter().enumerate() {
        let x = rect.left() + rect.width() * (i as f32) / (n - 1.0);
        let y = rect.bottom() - rect.height() * ((v - lo) / range);
        points.push(egui::pos2(x, y));
    }
    let color = sensor_value_color(kind, hi);
    painter.add(egui::Shape::line(points, egui::Stroke::new(1.5, color)));
}

fn draw_bench(ui: &mut egui::Ui, state: &mut BenchState) {
    ui.add_space(8.0);
    if state.rx.is_some() {
        ui.add(egui::ProgressBar::new(state.progress).show_percentage());
        ui.label("Running benchmarks...");
    } else {
        if ui.button("Run Benchmarks").clicked() {
            state.start();
        }
        if let Some(result) = &state.result {
            ui.add_space(8.0);
            ui.heading("Results");
            egui::Grid::new("bench").striped(true).show(ui, |ui| {
                bench_row(ui, "CPU single-thread", result.cpu_single_mops, "MOps/s");
                bench_row(ui, "CPU multi-thread", result.cpu_multi_mops, "MOps/s");
                bench_row(ui, "Memory read", result.mem_read_mbs, "MiB/s");
                bench_row(ui, "Memory write", result.mem_write_mbs, "MiB/s");
                bench_row(ui, "Disk write", result.disk_write_mbs, "MiB/s");
                bench_row(ui, "Disk read", result.disk_read_mbs, "MiB/s");
            });
            ui.label(format!(
                "Completed in {:.1}s",
                result.elapsed_ms as f64 / 1000.0
            ));
        }
    }
}

fn bench_row(ui: &mut egui::Ui, label: &str, value: f64, unit: &str) {
    ui.label(label);
    ui.monospace(format!("{value:.1}"));
    ui.label(unit);
    ui.end_row();
}

fn draw_log(ui: &mut egui::Ui) {
    let lines = logging::recent_lines();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for line in lines {
                ui.monospace(line);
            }
        });
}
