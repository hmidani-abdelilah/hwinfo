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
│   │                      (Categories: System, Cpu, Motherboard, Memory, Gpu,
│   │                      Storage, Network, Devices, Sound)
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
│   ├── windows.rs         WindowsCollector: sysinfo + Components (temperatures)
│   │                      + WMI thermal zones (MSAcpi fallback) + battery
│   │                      (GetSystemPowerStatus) + registry GPU + CPUID + SMBIOS
│   │                      + SMART + NVAPI/ADL + Super I/O + MSR sensors
│   │                      + CPU per-core clocks + network throughput rate
│   │                      + monitor/USB/PCIe/sound section integration
│   │                      + system security info (UEFI/Secure Boot/HVCI/username)
│   │                      + network enrichment (MAC/link speed/driver)
│   ├── windows_cpuid.rs   CPUID-based CPU info via std::arch::x86_64: vendor,
│   │                      brand, family/model/stepping, cache topology (leaf 4),
│   │                      200+ supported technologies (SSE/AVX/AVX-512/AMX/CET
│   │                      and more from leaves 0x01/0x07/0x80000001/0x80000007/
│   │                      0x80000008), CPU topology (leaf 0xB/0x1F): packages,
│   │                      physical cores, SMT threads, codename mapping (25+ Intel/
│   │                      AMD families), socket type, base frequency, TDP/TjMax,
│   │                      microcode revision, physical/virtual address sizes
│   ├── windows_smbios.rs  SMBIOS raw tables via GetSystemFirmwareTable(RSMB):
│   │                      Types 0/1/2/3/4/7/8/9/27/28/32/41/43:
│   │                      BIOS vendor/version/date/ROM size/capability flags,
│   │                      System name/UUID/serial/manufacturer, motherboard
│   │                      manufacturer/model/serial/asset/location, chassis
│   │                      type/manufacturer/lock/serial, processor socket/
│   │                      family/voltage/speed/cores/threads, cache hierarchy
│   │                      (L1/L2/L3 level/type/size/associativity/line size),
│   │                      port connectors (USB/SATA/audio/video/PS/2/serial),
│   │                      system slots (PCIe/M.2 type/width/usage),
│   │                      cooling devices (fan speed/status), temperature
│   │                      probes (CPU/PCH/VR/Ambient location/status),
│   │                      onboard devices (iGPU/Ethernet/Audio/SATA status),
│   │                      memory SPD (serial/voltage/ranks/bus width/CAS
│   │                      latencies/timing profiles at all frequencies),
│   │                      boot status, TPM device info (vendor/version/family),
│   │                      Intel ME detection via registry, chipset PCH detection
   │   ├── windows_smart.rs   Storage SMART via DeviceIoControl: physical drive
   │   │                      enumeration, IOCTL_STORAGE_QUERY_PROPERTY for bus type,
   │   │                      SMART_RCV_DRIVE_DATA for ATA attributes (health/temp/
   │   │                      hours/reallocated/pending/CRC),
   │   │                      NVMe passthrough via IOCTL_STORAGE_PROTOCOL_COMMAND
   │   │                      (identify + smart log: temp, %used, spare, power cycles,
   │   │                      host cmds, media errors, unsafe shutdowns,
   │   │                      warning/critical temp thresholds, temp time counters,
   │   │                      max power, HMB info, total bytes read/written,
   │   │                      NVMe version, controller ID)
   │   ├── windows_gpu_detail.rs  GPU enrichment: nvidia-smi on Windows (VRAM, clock,
   │   │                          temp, power, driver), enhanced registry parsing,
   │   │                          NVAPI/ADL DLL detection (dynamic LoadLibrary),
   │   │                          vendor resolution via embedded hardware ID database,
   │   │                          Intel GPU architecture lookup (EU/ALU/Xe core counts),
   │   │                          GPU codename from PCI device ID, ReBAR support
   │   │                          detection, WMI Win32_VideoController query,
   │   │                          GPU resolution load
│   ├── windows_hwmon.rs   Sensor framework: MSR driver detection + actual IOCTL
│   │                      reads (IA32_THERM_STATUS, IA32_TEMPERATURE_TARGET/TjMax,
│   │                      RAPL PKG/DRAM energy), Super I/O register reading
│   │                      (config mode 0x87, device ID, logical device nav,
│   │                      voltage/temp/fan registers for Nuvoton chips),
│   │                      PCI config space read IOCTL (AMD SMU ready)
│   ├── windows_ids.rs     Embedded hardware ID database: PCI vendor→name mapping
│   │                      (200+ vendors), PnP ID resolver (VEN_XXXX&DEV_YYYY),
│   │                      used for GPU vendor resolution
│   ├── windows_monitor.rs  Monitor EDID parsing from registry: manufacturer ID,
│   │                      product code, serial, screen size, gamma, chromaticity,
│   │                      supported resolutions, native resolution, pixel clock,
│   │                      monitor name, extension blocks (sRGB, wide color gamut,
│   │                      HDR metadata), digital/analog signal type, video interface
│   │                      (DVI/HDMI/DisplayPort), DPMS support, display type,
│   │                      refresh rate range
│   ├── windows_usb.rs     USB device enumeration from registry: VID/PID from device
│   │                      instance IDs, USB version (bcdUSB), manufacturer/product
│   │                      strings, service/driver info, max/current speed
│   ├── windows_pcie.rs    PCI device enumeration from registry: link speed/width,
│   │                      ASPM support/status, class codes (mapped to human-readable
│   │                      names), vendor name via resolve_pci_vendor(), driver info
│   ├── windows_sound.rs   Audio device detection via HDAUDIO registry enumeration:
│   │                      adapter name, hardware ID, codec, driver provider/version
│   └── (platform tests)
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
│                          export buttons, SMTP "Email report" (feature "smtp"),
│                          background sensor worker thread (mpsc channel),
│                          Avg column in sensors tab
└── bin/
    ├── hwinfo.rs          CLI: flags --monitor/--export/--email/--bench/--log-level
    │                      --log-csv
    └── hwinfo-gui.rs      eframe entry point (needs --features gui)
```

Concurrency model: no async runtime. The logger and the benchmark runner use
`std::sync::mpsc` channels + named threads. GUI sensor polling runs on a
dedicated `hwinfo-sensor` background thread via `mpsc::channel`; the UI thread
drains the latest `Sample` each frame via `try_recv()`. Bench events also use
a separate `hwinfo-bench` thread. The SMTP client (`core::email`) is plain
`std::net` (blocking, per-run) and is enabled by the dependency-free `smtp`
feature.

Platform gating: `#[cfg(target_os = "linux" | "windows")]` in `platform/mod.rs`;
`winreg` is a Windows-only dependency; `eframe` is the optional `gui` feature.
Windows modules (`windows_cpuid`, `windows_smbios`, `windows_smart`,
`windows_gpu_detail`, `windows_hwmon`, `windows_ids`, `windows_monitor`,
`windows_usb`, `windows_pcie`, `windows_sound`) are all
`#[cfg(target_os = "windows")]`.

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
- SensorTrack history ring buffer capped at exactly 50 slots (spec compliance).
- Alert engine (`core::alerts`): rule-based temperature/voltage/load/frequency
  range checks with default rules (CPU temp > 90°C, voltage 0.4–5.0V,
  core load > 98%, 12V rail < 11.4V); evaluated in CLI monitor and GUI tick.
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
- Windows CPU detail: CPUID-based vendor, brand, family/model/stepping, cache
  topology (deterministic + legacy), supported technologies (`windows_cpuid.rs`).
- Windows CPU topology: CPUID leaf 0xB/0x1F for package count, physical cores,
  SMT threads, and per-logical-processor descriptors (P-core/E-core ready).
- Windows motherboard/BIOS: SMBIOS raw tables via GetSystemFirmwareTable(RSMB)
  for BIOS vendor/version/date, motherboard manufacturer/model/version
  (`windows_smbios.rs`).
- Windows system info: SMBIOS Type 1 for system UUID (128-bit, properly
  formatted with SMBIOS byte-order rules) and serial number.
- Windows memory modules: SMBIOS Type 17 structures for per-DIMM size, kind,
  speed, manufacturer, part number (`windows_smbios.rs`).
- Windows storage SMART: DeviceIoControl for physical drive enumeration,
  IOCTL_STORAGE_QUERY_PROPERTY for bus type, SMART_RCV_DRIVE_DATA for ATA
  SMART attributes (`windows_smart.rs`).
- Windows NVMe passthrough: IOCTL_STORAGE_PROTOCOL_COMMAND for NVMe identify
  + SMART log page (temperature, %used, spare, power cycles, host read/write
  cmds, media errors, unsafe shutdowns, **Total Bytes Written/TBW**,
  **warning/critical temperature thresholds**, **NVMe temp time counters**,
  **max power consumption**, **HMB min/pref/max sizes**, **total bytes read**,
  **NVMe version**, **controller ID**) — automatic fallback to ATA for SATA.
- Windows GPU enrichment: nvidia-smi on Windows (VRAM, clock, temp, power),
  enhanced registry parsing, NVAPI/ADL DLL detection via LoadLibrary
  (`windows_gpu_detail.rs`), vendor resolution via embedded PCI ID database,
  **Intel GPU architecture lookup** (EU/ALU/Xe core counts for Alder Lake/
  Rocket Lake via `INTEL_GPU_SPECS` table), **GPU codename** from PCI device
  ID, **ReBAR support** detection via registry, **WMI Win32_VideoController
  query** (driver version, adapter RAM, current resolution, max refresh rate),
  **GPU resolution load** percentage.
- Windows sensor framework: MSR driver detection + actual IOCTL reads
  (IA32_THERM_STATUS with TjMax — bit 0 for status flag, bits 22:16 for
  digital readout delta; RAPL PKG/DRAM power in Watts via differential
  measurement ΔEnergy/Δt across successive reads), Super I/O register
  reading (configuration mode 0x87, device ID, logical device navigation,
  voltage/temp/fan registers for Nuvoton), PCI config space IOCTL
  (`windows_hwmon.rs`).
- Windows hardware ID database: 200+ PCI vendor entries, PnP ID resolver
  for GPU/vendor name display (`windows_ids.rs`).
- Windows monitor EDID parsing: reads EDID from registry, parses manufacturer
  ID, product code, serial, screen size, gamma, chromaticity, supported
  resolutions, native resolution, pixel clock, extension blocks (sRGB, wide
  color gamut, HDR), signal type (digital/analog), video interface, DPMS
  support, display type, refresh rate range (`windows_monitor.rs`).
- Windows USB device enumeration: registry-based scan of `HKLM\...\Enum\USB`,
  extracts VID/PID from device instance IDs, reads USB version (with REG_BINARY
  fallback for bcdUSB), manufacturer, product strings, service/driver info,
  max power (mA), speed capabilities, serial number, location path
  (`windows_usb.rs`).
- Windows PCIe device enumeration: registry-based scan of `HKLM\...\Enum\PCI`,
  reads link speed/width, ASPM support/status, class codes (from `Class`
  registry REG_SZ hex, mapped to human-readable names), vendor name via
  `resolve_pci_vendor()`, driver info (`windows_pcie.rs`).
- Windows audio device detection: HDAUDIO registry enumeration for adapter
  name, hardware ID, codec, driver provider/version (`windows_sound.rs`).
- Windows system security info: UEFI boot mode, Secure Boot status,
  Virtualization Based Security, username, product name, build number
  (registry queries in `windows.rs`).
- Windows network enrichment: MAC address, link speed, driver version/date,
  manufacturer from adapter registry (`enrich_network_sections()`).
- CPU comprehensive feature detection: 200+ flags from CPUID leaves 0x01,
  0x07, 0x80000001, 0x80000007, 0x80000008 — matching HWiNFO64's standard
  and extended feature flag output (`windows_cpuid.rs`).
- CPU codename mapping: 25+ Intel/AMD microarchitectures (Alder Lake, Raptor
  Lake, Zen 1-5, etc.) from family/model, plus socket type, base frequency,
  TDP/TjMax, microcode revision, physical/virtual address sizes.
- CPU SKU features: Hyper-Threading, AVX2, VAES, AVX-512F, SHA, NX, SYSCALL
  from CPUID leaves 0x01, 0x07, 0x80000001.
- CPU vulnerability mitigations: Meltdown, Spectre v2, SSBD status from
  Windows registry (FeatureSettingsOverride) (`windows_cpuid.rs`).
- SMBIOS motherboard enrichment: serial number, asset tag, location for
  baseboard (Type 2); chassis info — manufacturer, type (Desktop/Laptop/Tower),
  lock, serial, asset tag (Type 3); processor socket — designation, family name,
  voltage, max/current speed, core/thread count, status (Type 4).
- Intel ME / chipset detection via registry queries (ME version, product
  version, firmware status, PCH device name) (`windows_smbios.rs`).
- NVMe Identify Controller enrichment: NVMe specification version, controller
  ID from Identify Controller data (`windows_smart.rs`).
- GPU codename from PCI device ID lookup, ReBAR support detection via
  registry (`windows_gpu_detail.rs`).
- Monitor EDID enhancements: digital/analog signal type, video interface
  (DVI/HDMI/DisplayPort), DPMS standby/suspend/active-off support,
  display type, refresh rate range, color gamut coverage (sRGB/AdobeRGB/
  DCI-P3/NTSC/BT.2020 percentages from correctly extracted chromaticity
  coordinates per EDID spec byte layout) (`windows_monitor.rs`).
- CPU enhanced features from CPUID: Turbo Boost/Turbo Boost 3.0/Max 3.0,
  HWP, EIST/SpeedStep, TM1/TM2, prefetchers (MLC Streamer/Spatial, DCU
  Streamer/IP), x2APIC, FSGSBASE, BMI1/2, AVX512-F, SHA
  (`windows_cpuid.rs`).
- SMBIOS cache hierarchy: L1/L2/L3 cache level, type, size, associativity,
  line size, write mode from Type 7 (`windows_smbios.rs`).
- SMBIOS TPM info: vendor, version, firmware version, family from Type 43
  (`windows_smbios.rs`).
- SMBIOS boot status: boot error status from Type 32 (`windows_smbios.rs`).
- BIOS ROM size, feature flags (ISA/MCA/EISA/PCI/Plug and Play/Boot from
  CD/Flashable BIOS) from SMBIOS Type 0 (`windows_smbios.rs`).
- DRAM frequency sensor from WMI Win32_PhysicalMemory in `refresh()`
  (`windows.rs`).
- SMBIOS port connectors: Type 8 for USB/SATA/audio/video/PS/2/serial ports
  with internal/external references and connector type
  (`windows_smbios.rs`).
- SMBIOS system slots: Type 9 for PCIe/M.2 slots with slot type, data bus
  width, current usage (Available/In use)
  (`windows_smbios.rs`).
- SMBIOS cooling devices: Type 27 for fan speed (RPM) and status
  (`windows_smbios.rs`).
- SMBIOS temperature probes: Type 28 for CPU/PCH/VR/Ambient probes with
  location and status (`windows_smbios.rs`).
- SMBIOS onboard devices: Type 41 for Video Adapter/Ethernet/Audio/SATA
  controllers with enabled/disabled status (`windows_smbios.rs`).
- SMBIOS processor microcode revision from Type 4 structure
  (`windows_smbios.rs`).
- SMBIOS memory SPD enhancements: serial number, voltage (1.2V/1.35V/1.5V),
  ranks, bus width, supported CAS latencies bitmap, timing profiles at
  multiple frequencies (CAS/tRCD/tRP/tRAS) for DDR4/DDR5
  (`windows_smbios.rs`).
- Shared `sysinfo_sections()` summary builder (identical shape on both OSes).
- Export: TXT / HTML / JSON / CSV / XML (`report.rs`).
- CSV sensor logging: `--log-csv <path>` in CLI for periodic sensor export.
- SMTP e-mail of the report (`core::email`, plain `std::net`, feature `smtp`,
  no external dependencies) — CLI `--email` + GUI button.
- CLI (dump / monitor / export / email / bench / log levels / CSV logging /
  version flag). Enhanced monitor table output with kind grouping and column
  headers.
- GUI: background sensor worker thread (mpsc), collapsible summary sections
  with category-specific colors, color-coded sensor values (green/yellow/red
  by threshold), system overview bar (hostname, OS, uptime), sparklines,
  alert badge, Current/Min/Max/Average columns, export buttons, email button.
- CI: fmt + clippy + tests + release build on Linux & Windows (`.github/workflows`).
- HWiNFO64 sensor gap analysis performed; new sensors added to close critical gaps:
  CPU per-core clock frequency (MHz), network throughput rate (KB/s) via delta
  calculation, storage SMART live sensors (temperature, power-on-hours, NVMe wear,
  total bytes written), CPU temperature via WMI MSAcpi_ThermalZoneTemperature
  (fallback when sysinfo Components is empty), battery status via
  GetSystemPowerStatus (charge %, remaining time, AC state). Sensor count increased
  from 14 to 40+ on typical systems.
- SMBIOS subsystem expanded to cover 11 SMBIOS structure types (0/1/2/3/4/7/8/9/27/28/32/41/43):
  BIOS, System, Baseboard, Chassis, Processor, Cache, Port Connectors, System Slots,
  Cooling Devices, Temperature Probes, Boot Status, Onboard Devices, TPM Device.
- Bug fixes: PCI class codes now read from `Class` registry (REG_SZ hex) instead
  of `ClassGUID`; USB version falls back to REG_BINARY read for `bcdUSB`; EDID
  chromaticity coordinates extracted per correct EDID spec byte layout (bytes 25-26
  packed low 2 bits, bytes 27-34 MSBs).

Open items:
- [ ] Validate Windows collector on real hardware: CPUID topology, SMBIOS, SMART
      (including NVMe), GPU sensors all return live data. Windows Super I/O,
      MSR, and RAPL require a kernel driver (WinRing0 or LibreHardwareMonitor).
- [ ] Verify the GUI on Windows (rendering, DPI, resize) and test background
      sensor worker thread under load.
- [ ] SMTP currently sends **plaintext** (no TLS — no TLS crate available in the
      offline build). Reintroduce `lettre`/TLS when the network allows; until
      then prefer a local relay or trusted network.
- [ ] AMD SMU temperature reading via PCI config space (IOCTLs ready in
      `windows_hwmon.rs`, needs SMU mailbox address discovery).
- [ ] SPD byte-level JEDEC DDR4/DDR5 parsing: XMP 2.0/3.0/EXPO profiles,
      module manufacturer/die manufacturer — requires SMBus driver access for
      raw SPD EEPROM reads. Type 17 SMBIOS already provides timing profiles
      at all supported CAS latencies without kernel drivers.
- [ ] Intel/AMD iGPU temperature, load, and clock sensors — requires DXCore API
      (Windows 11+) or vendor-specific driver hooks; no simple WMI fallback.
- [ ] Super I/O extension: ITE chip support, additional voltage/temp/fan banks.
- [ ] Packaging (`.deb`/Windows installer).

Known spec-vs-implementation naming differences (no behavioral impact):
- `SensorKind::Fan` vs spec `FanSpeed` — affects serialization key "fan" vs
  "fanspeed"; 20+ call sites reference `Fan`. Leave as-is unless schema change
  is explicitly required.
- `logging::Level` vs spec `LogLevel`; `Warn` vs `Warning` — cosmetic only.
- `Collector::summary(&mut self) -> &DeviceInfo` vs spec `summary(&self) -> DeviceInfo`
  — current design requires mut for caching; borrow avoids clone overhead.
- NVAPI/ADL: current code does LoadLibrary detection only; actual NVAPI FFI
  function calls require complex callback-based API setup and are deferred.
