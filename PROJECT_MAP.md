# hwinfo — Project Map

Cross-platform hardware information & sensor monitoring tool (HWiNFO-like) for
Linux and Windows, written in Rust. Two front-ends share one core library:

- `hwinfo` — CLI (information dump, live sensor monitoring, export, benchmarks).
- `hwinfo-gui` — native desktop app built on `eframe`/`egui` (feature `gui`).

**Keep this file in sync with every feature change.** User-facing build/run
instructions live in [`README.md`](README.md); this file is the internal
architecture map for contributors.

## 1. Overview / Purpose

Inspect the machine once (CPU, memory, storage, network, motherboard, GPU,
BIOS…) and then watch live sensors (temperatures, fan speeds, voltages, loads,
frequencies) over time. Optionally run CPU/memory/disk benchmarks, export the
full report as TXT, HTML, JSON, CSV or XML, get alert notifications when a
sensor leaves its expected range, and send the report by e-mail over SMTP.

Data flows: `platform::*Collector` (per-OS) → `core::model::{DeviceInfo, Sample}`
→ CLI printer or GUI tracks / export. Sensors are additionally evaluated by
`core::alerts` against a rule set; alerts surface in the CLI monitor loop and
the GUI top bar / log.

## 2. Architecture

```
README.md                user-facing documentation (build, run, features)
src/
├── lib.rs               crate root; modules gated behind features
├── core/
│   ├── mod.rs
│   ├── collector.rs       trait Collector { summary(); refresh(); }
│   ├── logging.rs         async writer thread + 500-line ring buffer, levels
│   ├── model.rs           Category/Section/DeviceInfo, SensorKind/Reading/Sample,
│   │                      SensorTrack (min/max/avg/history), format_bytes
│   └── alerts.rs          AlertRule/AlertEvent, evaluate(), default_rules()
│                          (temperature/voltage/load/frequency range checks)
├── platform/
│   ├── mod.rs             cfg(target_os) → DefaultCollector; sysinfo_sections()
│   │                      (shared summary building), format_uptime/captured_at
│   ├── linux.rs           LinuxCollector: sysinfo + hwmon (HWMON_ROOT) + DMI
│   │                      (sys_vendor/product_name/bios_*) + GPU via DRM + PCI bus
│   │                      + pci.ids + CPU detail (cpuinfo/cache/features/microcode/
│   │                      stepping) + memory modules (dmidecode: size/kind/speed/
│   │                      manufacturer/part_number) + storage interface/SMART +
│   │                      network (MAC/speed/driver) + Devices (sound/USB/display) +
│   │                      throttle + RAPL power + nvidia-smi GPU sensors
│   ├── cpuinfo.rs         parse /proc/cpuinfo (model/cores/threads/features/
│   │                      microcode/stepping) and sysfs cache layout
│   ├── devices.rs         sound cards, USB, block interface/model, structured
│   │                      SMART data (SmartInfo: health/temp/hours/reallocated/
│   │                      pending/CRC + drive info), GPU VRAM, dmidecode memory
│   │                      modules (size/kind/speed/manufacturer/part_number),
│   │                      nvidia-smi parser (NvidiaGpuInfo: VRAM/driver/freq/
│   │                      temp/power), RAPL energy reader, xrandr refresh,
│   │                      throttle ratio
│   └── windows.rs         WindowsCollector: sysinfo + Components (temperatures)
│                          + GPU/CPU from registry (winreg)
├── export/
│   └── report.rs          to_txt / to_html / to_json / to_csv / to_xml
│                          (+ HTML/XML escaping, CSV quoting)
├── benchmark/
│   └── bench.rs           run(duration_ms, progress_cb) → BenchResult;
│                          cpu single/multi (rayon), mem read/write, disk read/write
├── gui/                   (feature "gui")
│   └── app.rs             HwApp: tabs (Summary/Sensors/Benchmarks/Log), collapsible
│                          summary sections with category colors, color-coded sensor
│                          values, system overview bar, sparklines, alert badge,
│                          export buttons, SMTP "Email report" button (feature "smtp"),
│                          Avg column in sensors tab
└── bin/
    ├── hwinfo.rs          CLI: flags --monitor/--export/--email/--bench/--log-level
    │                      --log-csv
    └── hwinfo-gui.rs      eframe entry point (needs --features gui)
```

Concurrency model: no async runtime. The logger and the benchmark runner use
`std::sync::mpsc` channels + named threads. GUI drains bench events each frame.
The SMTP client (`core::email`) is plain `std::net` (blocking, per-run) and is
enabled by the dependency-free `smtp` feature.

Platform gating: `#[cfg(target_os = "linux" | "windows")]` in `platform/mod.rs`;
`winreg` is a Windows-only dependency; `eframe` is the optional `gui` feature.

## 3. Build & Test Commands

```bash
# Build everything (default features include gui)
cargo build

# CLI only, minimal dependencies
cargo build --no-default-features

# Run the CLI
cargo run --no-default-features --bin hwinfo
cargo run --no-default-features --bin hwinfo -- --monitor --interval-ms 2000 --export json
cargo run --no-default-features --bin hwinfo -- --export csv
cargo run --features smtp --bin hwinfo -- --email   # plaintext SMTP, see README

# Run the GUI (needs a display)
cargo run --bin hwinfo-gui

# Quality gates (must stay green)
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --no-default-features -- -D warnings
cargo clippy --all-targets --features smtp -- -D warnings
cargo test
cargo test --no-default-features
cargo test --features smtp
```

Linux system packages required by eframe/winit (GUI build):
`libxkbcommon-dev libwayland-dev`. Runtime hwmon requires the `sensors`
kernel modules (paths under `/sys/class/hwmon`).

## 4. Project Rules & Conventions

- **Edition 2024**; `RUSTFLAGS=-Dwarnings` in CI; clippy must be warning-free.
- **Platform code** goes behind `#[cfg(target_os)]`; shared logic lives in
  `platform/mod.rs` / `core/`. New per-OS collectors must implement `Collector`.
- **No async runtime** — use `std::thread` + `mpsc` channels for background work.
- **Sensor units**: `SensorReading::new()` derives the unit from `SensorKind`,
  but every reading may override it (e.g. "Memory Used (GiB)" ≠ "A").
- **Tests**: pure-logic functions (parsing, formatting, tracks, reports) get
  unit tests; no hardware dependence inside `#[cfg(test)]`. Don't run tests that
  race on globals in parallel (see `core::logging` single-test rule).
- **Bench temp files** must be unique (`unique_temp_path()`) to survive
  parallel test runs.
- Report bugs / ideas at the repo's issues page.

## 5. Status & Roadmap

Done:
- Core model, collector trait, ring-buffer logging, `format_bytes`.
- Alert engine (`core::alerts`): rule-based temperature/voltage/load/frequency
  range checks with default rules; evaluated in CLI monitor and GUI tick.
- Linux collector: sysinfo inventory + hwmon chips + DMI + GPU via DRM and
  PCI bus scan (hybrid GPU support: detects GPUs without DRM entries).
- CPU detail on Linux: model, sockets, cores/threads, microcode, stepping,
  sysfs cache layout and supported instruction-set technologies (`cpuinfo.rs`).
- Memory module detail (size/kind/speed/manufacturer/part_number) via
  `dmidecode` — best-effort, needs root.
- Storage detail: per-device interface (SATA/NVMe/eMMC) + model + structured
  SMART data via `smartctl` (`SmartInfo`: health, temperature, power-on hours,
  reallocated sectors, pending sectors, CRC errors, drive info); throttle sensor.
- Network enrichment: MAC address, link speed, driver name from sysfs.
- GPU enrichment: nvidia-smi for NVIDIA (VRAM, driver version, GPU/memory clock,
  temperature, power draw) — best-effort when driver is loaded.
- CPU power: Intel RAPL energy/TDP from sysfs (best-effort).
- Devices section: sound cards, USB devices, display refresh rates (xrandr).
- Windows collector: sysinfo inventory + component temperatures + registry GPU.
- Shared `sysinfo_sections()` summary builder (identical shape on both OSes).
- Export: TXT / HTML / JSON / CSV / XML (`report.rs`).
- CSV sensor logging: `--log-csv <path>` in CLI for periodic sensor export.
- SMTP e-mail of the report (`core::email`, plain `std::net`, feature `smtp`,
  no external dependencies) — CLI `--email` + GUI button.
- CLI (dump / monitor / export / email / bench / log levels / CSV logging).
- GUI: collapsible summary sections with category-specific colors, color-coded
  sensor values (green/yellow/red by threshold), system overview bar (hostname,
  OS, uptime), sparklines, alert badge, Current/Min/Max/Average columns,
  export buttons, email button.
- CI: fmt + clippy + tests + release build on Linux & Windows (`.github/workflows`).

Open items:
- [ ] Run & validate the Windows collector on real Windows hardware (only
      compile-checked here). Extended detail (cpuinfo/devices/storage) is
      Linux-only; Windows equivalents (SMART via Win32 IOCTLs, memory via SMBIOS)
      still to be implemented.
- [ ] Verify the GUI on Windows (rendering, DPI, resize).
- [ ] SMTP currently sends **plaintext** (no TLS — no TLS crate available in the
      offline build). Reintroduce `lettre`/TLS when the network allows; until
      then prefer a local relay or trusted network.
- [ ] Consider NVMe/PCIe link-rate reporting (sysinfo exposes no NVMe kind yet).
- [ ] Packaging (`.deb`/Windows installer) and `--version` output.
- [ ] `hwinfo --monitor` table output (currently prints raw readings).
- [ ] GPU hotspot temperature (requires driver-specific APIs).
- [ ] XMP/EXPO profile detection needs further parsing from dmidecode SPD data.
