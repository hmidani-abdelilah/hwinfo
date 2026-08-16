# hwinfo

A cross-platform hardware information and sensor monitoring tool (HWiNFO-like),
written in Rust. It inspects the machine once (CPU, memory, storage, network,
motherboard, GPU, BIOS...) and then lets you watch live sensors (temperatures,
fan speeds, voltages, loads, frequencies) over time. You can run CPU, memory
and disk benchmarks and export everything as a report.

Supported platforms: **Linux** and **Windows**.

Two front-ends share a single core library:

- **`hwinfo`** — command-line interface (information dump, live monitoring,
  report export, benchmarks).
- **`hwinfo-gui`** — native desktop application built on `eframe`/`egui`.

## Features

- Static hardware inventory: system, CPU, memory, storage, network,
  motherboard, GPU, BIOS, plus an extra Devices section (sound cards, USB,
  display refresh rates).
- CPU detail on Linux: architecture, socket count, sysfs cache layout and
  supported instruction-set technologies (AES-NI, AVX, VT-x, ...).
- Storage detail: per-device interface (SATA/NVMe/eMMC), model and SMART
  health when `smartctl` is installed; memory module detail (size/kind/speed)
  via `dmidecode` when root.
- GPU VRAM reporting when the kernel exposes it.
- Live sensor monitoring: CPU load/frequency, memory usage, hardware
  temperatures (hwmon on Linux, component temperatures on Windows), fan
  speeds, voltages and power where available, plus a CPU throttle indicator
  (`scaling_cur_freq / cpuinfo_max_freq`).
- Alert engine: built-in rules raise alerts when a temperature, voltage, load
  or frequency leaves its expected range. Alerts appear in the CLI monitor
  loop and as a red badge + log lines in the GUI.
- Min/max/history tracking per sensor (GUI sparklines).
- CPU (single + multi-thread), memory and disk benchmarks.
- Report export in TXT, HTML, JSON, CSV and XML formats.
- E-mail the report over SMTP (plain `std::net`, no extra dependencies).
- Ring-buffer logging to a file with configurable verbosity.
- No external runtime dependencies and no async runtime.

## Requirements

- **Rust** stable 1.88 or newer (edition 2024). If you do not have it,
  install it via [rustup](https://rustup.rs) and then:
  `rustup toolchain install stable`.

Linux only:

- The GUI build links against system libraries. On Debian/Ubuntu install:
  ```bash
  sudo apt-get install build-essential libxkbcommon-dev libwayland-dev
  ```
- Live temperature readings come from the kernel hwmon interface
  (`/sys/class/hwmon`). Temperatures are only reported when your hardware and
  drivers expose sensors (e.g. the `sensors` kernel modules). Motherboard/BIOS
  details come from DMI.
- The GUI needs a running desktop session (X11 or Wayland).
- Best-effort detail is added when optional tools are present: memory module
  info via `dmidecode` (needs root), disk SMART health via `smartctl`, display
  refresh rates via `xrandr`. Without them those sections are simply omitted.

Windows:

- No additional system packages are required. The Windows collector reads GPU
  and CPU details from the registry via `winreg` and temperatures from the
  `sysinfo` component interface.

## Building

```bash
# Everything (GUI + CLI, default features include "gui")
cargo build

# CLI only, minimal dependencies
cargo build --no-default-features

# Optimized release binaries (hwinfo + hwinfo-gui)
cargo build --release
```

Binaries are written to `target/debug/` (or `target/release/`).

## Running

### Command-line interface

```bash
# Static hardware summary + latest sensor sample
cargo run --no-default-features --bin hwinfo

# Same, from a release build
./target/release/hwinfo
```

Options:

| Option                     | Description                                              |
| -------------------------- | -------------------------------------------------------- |
| `--monitor [count]`        | Stream sensor readings every interval (endless if no count). |
| `--interval-ms <n>`        | Sampling interval in ms (default `1000`).                |
| `--export <fmt> [path]`    | Write a report: `txt`, `json`, `html`, `csv` or `xml`. Default path `hwinfo_report.<fmt>`. |
| `--email`                  | Send the text report via SMTP (see "E-mail reports").    |
| `--bench`                  | Run CPU, memory and disk benchmarks.                     |
| `--log-level <lvl>`        | `debug`, `info`, `warn` or `error` (default `info`).     |
| `-h`, `--help`             | Show usage.                                              |

Examples:

```bash
# Watch sensors twice a second for 10 samples
cargo run --no-default-features --bin hwinfo -- --monitor 10 --interval-ms 500

# Save a JSON report to a specific file
cargo run --no-default-features --bin hwinfo -- --export json /tmp/my-report.json

# Save CSV and XML reports
cargo run --no-default-features --bin hwinfo -- --export csv
cargo run --no-default-features --bin hwinfo -- --export xml /tmp/hw.xml

# Run the benchmarks
cargo run --no-default-features --bin hwinfo -- --bench
```

While monitoring, alerts raised by the built-in rules are printed to stderr:

```bash
cargo run --no-default-features --bin hwinfo -- --monitor
```

### Graphical interface

```bash
cargo run --bin hwinfo-gui
# or
./target/release/hwinfo-gui
```

The GUI has four tabs:

- **Summary** — the static hardware inventory.
- **Sensors** — live readings with current/min/max values and sparklines.
- **Benchmarks** — press "Run Benchmarks" to start CPU/memory/disk tests.
- **Log** — recent application log lines.

The export buttons in the top bar write `hwinfo_report.<ext>` reports (TXT,
JSON, HTML, CSV, XML). A red `N ALERT` badge appears in the top bar whenever a
sensor is out of range (details are written to the Log tab).

With the `smtp` feature enabled, an "Email report" button sends the text
report to a configured address (see below).

## Reports

Exported reports are written to `hwinfo_report.<fmt>` (or the path you pass to
`--export`).

- **TXT** — plain-text, human-readable sections plus the sensor sample.
- **HTML** — styled standalone page, opens in any browser.
- **CSV** — flat rows `type,label,value` (values are quoted when they contain
  a comma, quote or newline).
- **XML** — structured document with `generated_at`, info sections and the
  latest sensor sample.
- **JSON** — machine-readable, with this shape:

  ```json
  {
    "app": "hwinfo",
    "generated_at": "2026-08-16T00:16:32+01:00",
    "info": {
      "sections": [
        { "category": "cpu", "entries": [ { "label": "Name", "value": "..." } ] }
      ],
      "captured_at": "2026-08-16T00:16:32+01:00"
    },
    "sample": {
      "timestamp_ms": 1786740000000,
      "sensors": [
        { "name": "CPU #0 Load", "kind": "load", "unit": "%", "value": 12.5 }
      ]
    }
  }
  ```

The application also writes a running log to `hwinfo.log` in the current
directory.

## E-mail reports

Build with the `smtp` feature and configure the recipient through environment
variables:

```bash
export HWINFO_SMTP_HOST="mail.example.com"      # SMTP server
export HWINFO_SMTP_PORT="587"                    # optional, default 25
export HWINFO_SMTP_USER="alice"                  # optional, enables AUTH LOGIN
export HWINFO_SMTP_PASS="secret"
export HWINFO_EMAIL_FROM="alice@example.com"
export HWINFO_EMAIL_TO="admin@example.com"

# CLI: send the text report by e-mail
cargo run --features smtp --bin hwinfo -- --email

# GUI: build with smtp enabled and press "Email report"
cargo run --features smtp --bin hwinfo-gui
```

> **Security note:** the built-in SMTP client speaks **plaintext** only (no
> TLS — no TLS library is available in the offline dependency set). Use it on
> a trusted network or with a local relay; do not send credentials over the
> public internet with it. TLS support (`lettre`) is planned once the
> dependency can be vendored.

## Testing and quality gates

All checks below must stay green:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --no-default-features -- -D warnings
cargo clippy --all-targets --features smtp -- -D warnings
cargo test
cargo test --no-default-features
cargo test --features smtp
```

CI (`.github/workflows/ci.yml`) runs these on both Linux and Windows and also
builds the release binaries.

## Project structure

The crate layout, architecture and contribution conventions are documented in
[`PROJECT_MAP.md`](PROJECT_MAP.md). In short:

```
src/
├── core/         model, collector trait, logging, alerts, e-mail (feature "smtp")
├── platform/     per-OS collectors (linux.rs / windows.rs) + cpuinfo / devices
├── export/       TXT / HTML / JSON / CSV / XML reports
├── benchmark/    CPU / memory / disk benchmarks
├── gui/          egui application (feature "gui")
└── bin/          hwinfo (CLI) and hwinfo-gui entry points
```

## Known limitations

- The Windows collector is written but has only been compile-checked on Linux;
  it has not yet been validated on real Windows hardware. The new detail
  sources (CPU technologies, storage interface/SMART, memory modules, Devices
  section) are Linux-only for now; Windows equivalents are a roadmap item.
- Sensor availability (especially temperatures) depends on the hardware,
  firmware and drivers of the machine being inspected.
- NVMe/PCIe link-rate reporting is not yet implemented (`sysinfo` exposes no
  NVMe disk kind).
- SMART health requires the `smartctl` binary, and memory module details
  require `dmidecode` with root privileges; both are best-effort.
- SMTP e-mail is plaintext-only (no TLS); see the security note above.
- The CLI monitor mode prints raw readings; a tabular view is a planned
  improvement.

## License

MIT — see `Cargo.toml`.
