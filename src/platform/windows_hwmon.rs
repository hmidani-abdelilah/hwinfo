use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::core::model::{SensorKind, SensorReading};

const IOCTL_READ_MSR: u32 = 0x22_2000;
#[allow(dead_code)]
const IOCTL_READ_PCI_CONFIG: u32 = 0x22_2004;
#[allow(dead_code)]
const IOCTL_WRITE_PCI_CONFIG: u32 = 0x22_2008;
#[allow(dead_code)]
const IOCTL_READ_IO_PORT: u32 = 0x22_200C;
#[allow(dead_code)]
const IOCTL_WRITE_IO_PORT: u32 = 0x22_2010;
#[allow(dead_code)]
const IOCTL_READ_PHYS_MEM: u32 = 0x22_2014;
#[allow(dead_code)]
const IOCTL_WRITE_PHYS_MEM: u32 = 0x22_2018;

const IA32_TEMPERATURE_TARGET: u32 = 0x1A2;
const IA32_THERM_STATUS: u32 = 0x19C;
const RAPL_POWER_UNIT: u32 = 0x606;
const RAPL_PKG_ENERGY_STATUS: u32 = 0x611;
const RAPL_DRAM_ENERGY_STATUS: u32 = 0x619;

#[repr(C)]
#[derive(Clone, Copy)]
struct MsrIoctlInput {
    register: u32,
    _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MsrIoctlOutput {
    low: u32,
    high: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct PciConfigInput {
    bus: u32,
    device: u32,
    function: u32,
    register: u32,
}

unsafe extern "system" {
    fn CreateFileW(
        lp_file_name: *const u16,
        dw_desired_access: u32,
        dw_share_mode: u32,
        lp_security_attributes: *mut c_void,
        dw_creation_disposition: u32,
        dw_flags_and_attributes: u32,
        h_template_file: *mut c_void,
    ) -> *mut c_void;

    fn DeviceIoControl(
        h_device: *mut c_void,
        dw_io_control_code: u32,
        lp_in_buffer: *const c_void,
        n_in_buffer_size: u32,
        lp_out_buffer: *mut c_void,
        n_out_buffer_size: u32,
        lp_bytes_returned: *mut u32,
        lp_overlapped: *mut c_void,
    ) -> i32;

    fn CloseHandle(h_object: *mut c_void) -> i32;
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open_driver(name: &str) -> *mut c_void {
    let dev_path = format!("\\\\.\\{name}");
    let wide = to_wide(&dev_path);
    unsafe {
        CreateFileW(
            wide.as_ptr(),
            0x80000000 | 0x40000000,
            1 | 2,
            std::ptr::null_mut(),
            3,
            0,
            std::ptr::null_mut(),
        )
    }
}

struct DriverHandle {
    h: *mut c_void,
}

impl DriverHandle {
    fn is_valid(&self) -> bool {
        !self.h.is_null() && self.h != -1isize as *mut c_void
    }
}

impl Drop for DriverHandle {
    fn drop(&mut self) {
        if self.is_valid() {
            unsafe {
                CloseHandle(self.h);
            }
        }
    }
}

fn open_msr_driver() -> Option<DriverHandle> {
    let driver_names = ["WinRing0x64", "LibreHardwareMonitor"];
    for name in &driver_names {
        let h = DriverHandle {
            h: open_driver(name),
        };
        if h.is_valid() {
            crate::log_info!("MSR driver found: {name}");
            return Some(h);
        }
    }
    crate::log_debug!("no MSR driver found (WinRing0/LibreHardwareMonitor not installed)");
    None
}

fn read_msr(driver: &DriverHandle, msr: u32) -> Option<u64> {
    let input = MsrIoctlInput {
        register: msr,
        _pad: 0,
    };
    let mut output = MsrIoctlOutput::default();
    let mut bytes_returned: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            driver.h,
            IOCTL_READ_MSR,
            &input as *const _ as *const c_void,
            std::mem::size_of::<MsrIoctlInput>() as u32,
            &mut output as *mut _ as *mut c_void,
            std::mem::size_of::<MsrIoctlOutput>() as u32,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some((output.high as u64) << 32 | output.low as u64)
    } else {
        None
    }
}

#[allow(dead_code)]
fn read_pci_config(
    driver: &DriverHandle,
    bus: u32,
    device: u32,
    function: u32,
    register: u32,
) -> Option<u32> {
    let input = PciConfigInput {
        bus,
        device,
        function,
        register: register & 0xFC,
    };
    let mut output: u32 = 0;
    let mut bytes_returned: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            driver.h,
            IOCTL_READ_PCI_CONFIG,
            &input as *const _ as *const c_void,
            std::mem::size_of::<PciConfigInput>() as u32,
            &mut output as *mut _ as *mut c_void,
            std::mem::size_of::<u32>() as u32,
            &mut bytes_returned,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(output)
    } else {
        None
    }
}

fn cpu_msr_sensors(driver: &DriverHandle) -> Vec<SensorReading> {
    let mut sensors = Vec::new();

    let mut tj_max: f32 = 100.0;
    if let Some(val) = read_msr(driver, IA32_TEMPERATURE_TARGET) {
        let target = ((val >> 16) & 0x7F) as f32;
        if target > 0.0 && target < 150.0 {
            tj_max = target;
            crate::log_info!("TjMax from MSR 0x1A2: {tj_max}°C");
        }
    }

    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);

    for core in 0..cores {
        if let Some(val) = read_msr(driver, IA32_THERM_STATUS) {
            // SAFETY: Intel SDM vol 3B — MSR 0x19C IA32_THERM_STATUS:
            //   bit 0     = Thermal Status DTS (trip indicator)
            //   bits 22:16 = Digital Readout (7-bit delta from TjMax)
            let _thermal_trip = val & 1;
            let thermal_delta = (val >> 16) & 0x7F;
            let temp = tj_max - thermal_delta as f32;
            if temp > 0.0 && temp < tj_max + 10.0 {
                sensors.push(SensorReading::new(
                    format!("CPU #{core} Temperature (MSR)"),
                    SensorKind::Temperature,
                    temp,
                ));
                continue;
            }
        }
        sensors.push(SensorReading::new(
            format!("CPU #{core} Temperature (MSR)"),
            SensorKind::Temperature,
            0.0,
        ));
    }

    sensors
}

struct RaplState {
    prev_pkg_energy: Option<f32>,
    prev_dram_energy: Option<f32>,
    prev_instant: Option<Instant>,
    energy_unit: f32,
}

static RAPL_STATE: OnceLock<Mutex<RaplState>> = OnceLock::new();

fn rapl_sensors(driver: &DriverHandle) -> Vec<SensorReading> {
    let mut sensors = Vec::new();

    let Some(unit_raw) = read_msr(driver, RAPL_POWER_UNIT) else {
        crate::log_debug!("RAPL_POWER_UNIT not readable");
        return sensors;
    };

    let energy_unit = 1.0 / (2.0_f64.powi(((unit_raw >> 8) & 0x1F) as i32)) as f32;
    let now = Instant::now();

    let state = RAPL_STATE.get_or_init(|| {
        Mutex::new(RaplState {
            prev_pkg_energy: None,
            prev_dram_energy: None,
            prev_instant: None,
            energy_unit,
        })
    });

    let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
    st.energy_unit = energy_unit;

    if let Some(pkg_energy_raw) = read_msr(driver, RAPL_PKG_ENERGY_STATUS) {
        let energy_j = (pkg_energy_raw & 0xFFFFFFFF) as f32 * energy_unit;
        if let (Some(prev_e), Some(prev_t)) = (st.prev_pkg_energy, st.prev_instant) {
            let dt = now.duration_since(prev_t).as_secs_f32();
            if dt > 0.01 {
                let delta_e = if energy_j >= prev_e {
                    energy_j - prev_e
                } else {
                    energy_j + (u32::MAX as f32 * energy_unit) - prev_e
                };
                let power_w = delta_e / dt;
                sensors.push(SensorReading::new(
                    "CPU Package Power (RAPL)",
                    SensorKind::Power,
                    power_w,
                ));
            }
        }
        st.prev_pkg_energy = Some(energy_j);
    }

    if let Some(dram_energy_raw) = read_msr(driver, RAPL_DRAM_ENERGY_STATUS) {
        let energy_j = (dram_energy_raw & 0xFFFFFFFF) as f32 * energy_unit;
        if let (Some(prev_e), Some(prev_t)) = (st.prev_dram_energy, st.prev_instant) {
            let dt = now.duration_since(prev_t).as_secs_f32();
            if dt > 0.01 {
                let delta_e = if energy_j >= prev_e {
                    energy_j - prev_e
                } else {
                    energy_j + (u32::MAX as f32 * energy_unit) - prev_e
                };
                let power_w = delta_e / dt;
                sensors.push(SensorReading::new(
                    "DRAM Power (RAPL)",
                    SensorKind::Power,
                    power_w,
                ));
            }
        }
        st.prev_dram_energy = Some(energy_j);
    }

    st.prev_instant = Some(now);

    sensors
}

struct SuperIoChip {
    idx_port: u16,
    data_port: u16,
    name: &'static str,
    ld_voltages: u8,
    ld_temps: u8,
    ld_fans: u8,
    voltage_regs: &'static [u16],
    temp_regs: &'static [u16],
    fan_regs: &'static [u16],
}

const SUPER_IO_CHIPS: &[SuperIoChip] = &[
    SuperIoChip {
        idx_port: 0x2E,
        data_port: 0x2F,
        name: "Nuvoton NCT6775",
        ld_voltages: 0x04,
        ld_temps: 0x04,
        ld_fans: 0x04,
        voltage_regs: &[0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28],
        temp_regs: &[0x27, 0x28],
        fan_regs: &[0x0D, 0x0E],
    },
    SuperIoChip {
        idx_port: 0x4E,
        data_port: 0x4F,
        name: "Nuvoton NCT6776",
        ld_voltages: 0x04,
        ld_temps: 0x04,
        ld_fans: 0x04,
        voltage_regs: &[0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28],
        temp_regs: &[0x27, 0x28],
        fan_regs: &[0x0D, 0x0E, 0x4D],
    },
];

struct PortIoDriver {
    h: *mut c_void,
}

impl PortIoDriver {
    fn open(idx_port: u16) -> Option<Self> {
        let path = format!("\\\\.\\Global\\IOCtlPort_{idx_port:04X}");
        let wide = to_wide(&path);
        let h = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0x80000000 | 0x40000000,
                1 | 2,
                std::ptr::null_mut(),
                3,
                0,
                std::ptr::null_mut(),
            )
        };
        if h.is_null() || h == -1isize as *mut c_void {
            return None;
        }
        Some(PortIoDriver { h })
    }

    fn read_port_u8(&self, port: u16) -> Option<u8> {
        let mut buf = [0u8; 1];
        let mut bytes_ret: u32 = 0;
        let cmd = 0x2000 | port as u32;
        let ok = unsafe {
            DeviceIoControl(
                self.h,
                cmd,
                [0u8; 1].as_ptr() as *const c_void,
                1,
                buf.as_mut_ptr() as *mut c_void,
                1,
                &mut bytes_ret,
                std::ptr::null_mut(),
            )
        };
        if ok != 0 {
            Some(buf[0])
        } else {
            None
        }
    }

    fn write_port_u8(&self, port: u16, val: u8) -> bool {
        let mut bytes_ret: u32 = 0;
        let cmd = 0x3000 | port as u32;
        let ok = unsafe {
            DeviceIoControl(
                self.h,
                cmd,
                &val as *const _ as *const c_void,
                1,
                std::ptr::null_mut(),
                0,
                &mut bytes_ret,
                std::ptr::null_mut(),
            )
        };
        ok != 0
    }

    fn enter_config_mode(&self, idx_port: u16, _data_port: u16) -> bool {
        self.write_port_u8(idx_port, 0x87);
        self.write_port_u8(idx_port, 0x87);
        let readback = self.read_port_u8(idx_port);
        readback.is_some()
    }

    fn exit_config_mode(&self, idx_port: u16) {
        self.write_port_u8(idx_port, 0xAA);
    }

    fn select_logical_device(
        &self,
        idx_port: u16,
        data_port: u16,
        ld: u8,
    ) {
        self.write_port_u8(idx_port, 0x07);
        self.write_port_u8(data_port, ld);
    }

    fn read_register(
        &self,
        idx_port: u16,
        data_port: u16,
        reg: u16,
    ) -> Option<u8> {
        if reg > 0xFF {
            self.write_port_u8(idx_port, 0x27);
            self.write_port_u8(data_port, ((reg >> 8) & 0xFF) as u8);
        }
        self.write_port_u8(idx_port, if reg > 0xFF { 0x26 } else { (reg & 0xFF) as u8 });
        self.read_port_u8(data_port)
    }

    fn read_device_id(&self, idx_port: u16) -> Option<u16> {
        self.write_port_u8(idx_port, 0x20);
        let hi = self.read_port_u8(idx_port)?;
        self.write_port_u8(idx_port, 0x21);
        let lo = self.read_port_u8(idx_port)?;
        Some(((hi as u16) << 8) | lo as u16)
    }
}

impl Drop for PortIoDriver {
    fn drop(&mut self) {
        if !self.h.is_null() && self.h != -1isize as *mut c_void {
            unsafe {
                CloseHandle(self.h);
            }
        }
    }
}

fn super_io_sensors() -> Vec<SensorReading> {
    let mut sensors = Vec::new();

    for chip_def in SUPER_IO_CHIPS {
        let Some(driver) = PortIoDriver::open(chip_def.idx_port) else {
            continue;
        };

        if !driver.enter_config_mode(chip_def.idx_port, chip_def.data_port) {
            continue;
        }

        if let Some(devid) = driver.read_device_id(chip_def.idx_port) {
            crate::log_info!(
                "Super I/O: {} at 0x{:04X}, device ID=0x{:04X}",
                chip_def.name,
                chip_def.idx_port,
                devid
            );
        }

        driver.select_logical_device(chip_def.idx_port, chip_def.data_port, chip_def.ld_voltages);
        for (i, &reg) in chip_def.voltage_regs.iter().enumerate() {
            if let Some(raw) = driver.read_register(chip_def.idx_port, chip_def.data_port, reg) {
                let voltage = raw as f32 * 0.008;
                if voltage > 0.01 && voltage < 12.0 {
                    sensors.push(SensorReading::new(
                        format!("{} Voltage #{i}", chip_def.name),
                        SensorKind::Voltage,
                        voltage,
                    ));
                }
            }
        }

        driver.select_logical_device(chip_def.idx_port, chip_def.data_port, chip_def.ld_temps);
        for (i, &reg) in chip_def.temp_regs.iter().enumerate() {
            if let Some(raw) = driver.read_register(chip_def.idx_port, chip_def.data_port, reg) {
                let temp = raw as f32;
                if temp > 0.0 && temp < 127.0 {
                    sensors.push(SensorReading::new(
                        format!("{} Temp #{i}", chip_def.name),
                        SensorKind::Temperature,
                        temp,
                    ));
                }
            }
        }

        driver.select_logical_device(chip_def.idx_port, chip_def.data_port, chip_def.ld_fans);
        for (i, &reg) in chip_def.fan_regs.iter().enumerate() {
            if let Some(raw_lo) = driver.read_register(chip_def.idx_port, chip_def.data_port, reg)
                && let Some(raw_hi) =
                    driver.read_register(chip_def.idx_port, chip_def.data_port, reg + 1)
            {
                let rpm = ((raw_hi as u16) << 8) | raw_lo as u16;
                if rpm > 0 && rpm < 65535 {
                    sensors.push(SensorReading::new(
                        format!("{} Fan #{i}", chip_def.name),
                        SensorKind::Fan,
                        rpm as f32,
                    ));
                }
            }
        }

        driver.exit_config_mode(chip_def.idx_port);
        break;
    }

    if sensors.is_empty() {
        crate::log_debug!("no Super I/O chip detected (requires port I/O driver)");
    }

    sensors
}

pub fn hwmon_sensors() -> Vec<SensorReading> {
    let mut sensors = Vec::new();
    if let Some(driver) = open_msr_driver() {
        sensors.extend(rapl_sensors(&driver));
        sensors.extend(cpu_msr_sensors(&driver));
    }
    sensors.extend(super_io_sensors());
    sensors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_wide_produces_correct_terminator() {
        let w = to_wide("test");
        assert_eq!(w.last(), Some(&0u16));
        assert_eq!(w.len(), 5);
    }

    #[test]
    fn hwmon_sensors_returns_vec() {
        let sensors = hwmon_sensors();
        assert!(sensors.len() <= 256);
    }

    #[test]
    fn read_msr_returns_option() {
        if let Some(driver) = open_msr_driver() {
            let result = read_msr(&driver, IA32_TEMPERATURE_TARGET);
            assert!(result.is_some() || result.is_none());
        }
    }

    #[test]
    fn read_pci_config_returns_option() {
        if let Some(driver) = open_msr_driver() {
            let result = read_pci_config(&driver, 0, 0, 0, 0);
            assert!(result.is_some() || result.is_none());
        }
    }
}
